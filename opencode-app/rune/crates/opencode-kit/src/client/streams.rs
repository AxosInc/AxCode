
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use rune::Waker;
use rune::time::Instant;

use super::{Incoming, Server, http};
use crate::wire_error::{WireError, transport};

const CHECK: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Track {
    Silent { epoch: u64 },
    Active { epoch: u64, last_heard: Instant },
}

enum TrackEvent {
    LineRead { at: Instant },
    VerifyChecked { started_at: Instant },
}

enum TrackEffect {
    Keep,
    Replace { epoch: u64 },
}

impl Track {
    fn epoch(self) -> u64 {
        match self {
            Self::Silent { epoch } | Self::Active { epoch, .. } => epoch,
        }
    }

    fn step(&mut self, event: TrackEvent) -> TrackEffect {
        match (*self, event) {
            (Self::Silent { epoch } | Self::Active { epoch, .. }, TrackEvent::LineRead { at }) => {
                *self = Self::Active { epoch, last_heard: at };
                TrackEffect::Keep
            }
            (Self::Active { last_heard, .. }, TrackEvent::VerifyChecked { started_at }) if last_heard > started_at => {
                TrackEffect::Keep
            }
            (Self::Silent { epoch }, TrackEvent::VerifyChecked { .. }) => {
                let next = epoch + 1;
                *self = Self::Silent { epoch: next };
                TrackEffect::Replace { epoch: next }
            }
            (Self::Active { epoch, last_heard }, TrackEvent::VerifyChecked { .. }) => {
                let next = epoch + 1;
                *self = Self::Active { epoch: next, last_heard };
                TrackEffect::Replace { epoch: next }
            }
        }
    }
}

pub(super) struct Stream {
    pub server: Server,
    pub idle: Duration,
    pub inbox: Sender<Incoming>,
    pub wake: Waker,
    track: Mutex<Track>,
}

static STREAMS: Mutex<Vec<Weak<Stream>>> = Mutex::new(Vec::new());

impl Stream {
    pub fn new(server: Server, idle: Duration, inbox: Sender<Incoming>, wake: Waker) -> Arc<Stream> {
        let s = Arc::new(Stream { server, idle, inbox, wake, track: Mutex::new(Track::Silent { epoch: 0 }) });
        let mut all = STREAMS.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|w| w.strong_count() > 0);
        all.push(Arc::downgrade(&s));
        s
    }

    pub fn epoch(&self) -> u64 {
        self.track.lock().unwrap_or_else(|e| e.into_inner()).epoch()
    }

    pub fn live(&self, epoch: u64) -> bool {
        self.epoch() == epoch
    }

    pub fn heard(&self) {
        self.track.lock().unwrap_or_else(|e| e.into_inner()).step(TrackEvent::LineRead { at: Instant::now() });
    }
}

pub fn verify() {
    let at = Instant::now();
    let all: Vec<Arc<Stream>> = STREAMS.lock().unwrap_or_else(|e| e.into_inner()).iter().filter_map(Weak::upgrade).collect();
    for s in all {
        std::thread::Builder::new().name("opencode-verify".into()).spawn(move || check(&s, at)).ok();
    }
}

fn check(s: &Arc<Stream>, at: Instant) {
    let answer = answers(&s.server);
    let TrackEffect::Replace { epoch } = s.track.lock().unwrap_or_else(|e| e.into_inner()).step(TrackEvent::VerifyChecked { started_at: at }) else {
        return;
    };
    if let Err(e) = answer {
        if s.inbox.send(Incoming::Unanswered(e)).is_err() {
            return;
        }
        (s.wake)();
    }
    spawn_replacement(s, epoch);
}

fn answers(server: &Server) -> Result<(), WireError> {
    let config = net_trust::agent_config_for(&server.base).timeout_global(Some(CHECK)).http_status_as_error(false).max_redirects(0).max_idle_connections(0);
    let agent: ureq::Agent = if http::loopback(&server.base) { config.proxy(None) } else { config }.build().into();
    let mut req = agent.get(format!("{}/api/info", server.base));
    if let Some(a) = &server.auth {
        req = req.header("Authorization", a);
    }
    req.call().map(drop).map_err(|e| WireError::new("GET", "/api/info", transport(e)))
}

fn spawn_replacement(s: &Arc<Stream>, epoch: u64) {
    let s = s.clone();
    std::thread::Builder::new().name("opencode-events".into()).spawn(move || super::worker::run_stream(&s, epoch, true)).ok();
}