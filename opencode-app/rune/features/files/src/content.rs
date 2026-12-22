
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use opencode_code_view::prepared::{Prepared, Prior};
use opencode_kit::client::Server;
use rune::Waker;
use rune::time::Instant;

use super::data::{FilePayload, fetch_live_file_payload};
use super::{delimited, html};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Read {
    Reading { attempt: u64, then: Then },
    Stale,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Then {
    Done,
    Again,
    Outdated,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum ReadEvent {
    Asked { force: bool, loaded: bool },
    Outdated,
    Landed { attempt: u64 },
    Cleared,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadEffect {
    Nothing,
    Start { attempt: u64 },
    Show,
    ShowThenStart { attempt: u64 },
    Drop,
}

pub(crate) fn step(state: Option<Read>, event: ReadEvent, next: u64) -> (Option<Read>, ReadEffect) {
    match (state, event) {
        (Some(Read::Reading { attempt, then }), ReadEvent::Asked { force, .. }) => {
            let then = if force { Then::Again } else { then };
            (Some(Read::Reading { attempt, then }), ReadEffect::Nothing)
        }
        (None, ReadEvent::Asked { force: false, loaded: true }) => (None, ReadEffect::Nothing),
        (Some(Read::Stale) | None, ReadEvent::Asked { .. }) => (Some(Read::Reading { attempt: next, then: Then::Done }), ReadEffect::Start { attempt: next }),
        (Some(Read::Reading { attempt, then: Then::Done }), ReadEvent::Outdated) => (Some(Read::Reading { attempt, then: Then::Outdated }), ReadEffect::Nothing),
        (Some(Read::Reading { .. }), ReadEvent::Outdated) => (state, ReadEffect::Nothing),
        (Some(Read::Stale) | None, ReadEvent::Outdated) => (Some(Read::Stale), ReadEffect::Nothing),
        (Some(Read::Reading { attempt, then }), ReadEvent::Landed { attempt: landed }) if attempt == landed => match then {
            Then::Again => (Some(Read::Reading { attempt: next, then: Then::Done }), ReadEffect::ShowThenStart { attempt: next }),
            Then::Outdated => (Some(Read::Stale), ReadEffect::Show),
            Then::Done => (None, ReadEffect::Show),
        },
        (state, ReadEvent::Landed { .. }) => (state, ReadEffect::Drop),
        (Some(Read::Reading { .. } | Read::Stale), ReadEvent::Cleared) => (None, ReadEffect::Nothing),
        (state, ReadEvent::Cleared) => (state, ReadEffect::Nothing),
    }
}

pub(crate) enum Body {
    Text(Prepared),
    Svg(Prepared, Vec<u8>),
    Html(Prepared, Arc<html::Page>),
    Table(Prepared, Arc<delimited::Table>),
    Binary(usize),
    Image(Vec<u8>),
    Missing,
    Failed(opencode_kit::wire_error::WireError),
}

impl Body {
    fn prepare(path: &str, payload: FilePayload, find: Option<String>, prior: Prior) -> Body {
        match payload {
            FilePayload::Text(text) if super::image::is_svg(path) => {
                let bytes = text.as_bytes().to_vec();
                Body::Svg(Prepared::new(text, find, prior), bytes)
            }
            FilePayload::Text(text) => Body::Text(Prepared::new(text, find, prior)),
            FilePayload::Html { source, document } => Body::Html(Prepared::new(source, find, prior), document),
            FilePayload::Table { source, document } => Body::Table(Prepared::new(source, find, prior), document),
            FilePayload::Binary(size) => Body::Binary(size),
            FilePayload::Image(bytes) => Body::Image(bytes),
            FilePayload::Missing => Body::Missing,
            FilePayload::Failed(e) => Body::Failed(e),
        }
    }

    pub(crate) fn content(&self) -> bool {
        !matches!(self, Body::Missing | Body::Failed(_))
    }
}

pub(crate) struct Landed {
    pub sid: String,
    pub path: String,
    pub attempt: u64,
    pub body: Body,
    pub times: [Instant; 3],
}

pub struct Reads {
    states: HashMap<(String, String), Read>,
    next: u64,
    sender: Sender<Landed>,
    landed: Receiver<Landed>,
    waker: Option<Waker>,
}

impl Default for Reads {
    fn default() -> Self {
        let (sender, landed) = channel();
        Self { states: HashMap::new(), next: 0, sender, landed, waker: None }
    }
}

impl Reads {
    pub(crate) fn set_waker(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    fn step(&mut self, sid: &str, path: &str, event: ReadEvent) -> ReadEffect {
        let key = (sid.to_owned(), path.to_owned());
        let (state, effect) = step(self.states.get(&key).copied(), event, self.next + 1);
        if matches!(effect, ReadEffect::Start { .. } | ReadEffect::ShowThenStart { .. }) {
            self.next += 1;
        }
        match state {
            Some(s) => self.states.insert(key, s),
            None => self.states.remove(&key),
        };
        effect
    }

    pub(crate) fn ask(&mut self, sid: &str, path: &str, force: bool, loaded: bool) -> Option<u64> {
        match self.step(sid, path, ReadEvent::Asked { force, loaded }) {
            ReadEffect::Start { attempt } => Some(attempt),
            _ => None,
        }
    }

    pub(crate) fn land(&mut self, landed: &Landed) -> ReadEffect {
        self.step(&landed.sid, &landed.path, ReadEvent::Landed { attempt: landed.attempt })
    }

    pub(crate) fn outdate(&mut self, sid: &str, path: &str) {
        self.step(sid, path, ReadEvent::Outdated);
    }

    pub fn clear(&mut self, sid: &str, path: &str) {
        self.step(sid, path, ReadEvent::Cleared);
    }

    pub(crate) fn stale_in(&self, sid: &str) -> Vec<String> {
        self.states
            .iter()
            .filter(|((s, _), r)| s == sid && **r == Read::Stale)
            .map(|((_, p), _)| p.clone())
            .collect()
    }

    pub(crate) fn abandon(&mut self, sid: &str, path: &str) {
        self.states.insert((sid.to_owned(), path.to_owned()), Read::Stale);
    }

    pub fn running(&self, sid: &str, path: &str) -> bool {
        matches!(self.states.get(&(sid.to_owned(), path.to_owned())), Some(Read::Reading { .. }))
    }

    pub fn stale(&self, sid: &str, path: &str) -> bool {
        self.states.get(&(sid.to_owned(), path.to_owned())) == Some(&Read::Stale)
    }

    pub fn forget_session(&mut self, sid: &str) {
        self.states.retain(|(s, _), _| s != sid);
    }

    pub(crate) fn take(&self) -> Option<Landed> {
        self.landed.try_recv().ok()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn start(
        &mut self,
        server: &Server,
        directory: &str,
        sid: &str,
        path: &str,
        attempt: u64,
        find: Option<String>,
        prior: Prior,
    ) {
        let key = (sid.to_owned(), path.to_owned());
        let (server, directory, sid, path) = (server.clone(), directory.to_owned(), sid.to_owned(), path.to_owned());
        let (sender, waker) = (self.sender.clone(), self.waker.clone());
        let spawned = rune::task::spawn("file-read", move || {
            let started = Instant::now();
            let payload = fetch_live_file_payload(&server, &directory, &path);
            let fetched = Instant::now();
            let body = Body::prepare(&path, payload, find, prior);
            let times = [started, fetched, Instant::now()];
            if sender.send(Landed { sid, path, attempt, body, times }).is_ok()
                && let Some(w) = waker
            {
                w();
            }
        });
        if let Err(e) = spawned {
            eprintln!("file read didn't start: {e}");
            self.states.remove(&key);
        }
    }
}