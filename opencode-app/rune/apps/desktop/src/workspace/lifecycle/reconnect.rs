
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use opencode_kit::client::Request;
use opencode_kit::model::{self, Message, Part, ToolStatus};
use opencode_kit::servers::link::{Event, Link};
use rune::Tx;

use crate::{App, Route, Source};

pub const QUIET: f64 = opencode_kit::servers::link::QUIET;
pub const STREAM_IDLE: Duration = Duration::from_secs(45);
const ACTIVE_RETRY_MIN: f64 = 0.25;
const ACTIVE_RETRY_MAX: f64 = 4.0;

#[derive(Default)]
pub struct ActiveSync {
    synced: bool,
    in_flight: Option<HashMap<String, bool>>,
    retry_at: Option<f64>,
    attempts: u32,
}

impl ActiveSync {
    pub fn synced(&self) -> bool {
        self.synced
    }

    pub fn mark_boot_synced(&mut self) {
        self.synced = true;
        self.retry_at = None;
        self.attempts = 0;
    }

    pub fn absorb(&mut self, from: ActiveSync) {
        if !self.synced && from.synced {
            self.synced = true;
        }
    }

    fn start(&mut self, reset_synced: bool) {
        if reset_synced {
            self.synced = false;
            self.attempts = 0;
        }
        self.in_flight = Some(HashMap::new());
        self.retry_at = None;
    }

    pub fn note_execution(&mut self, sid: &str, started: bool) {
        if let Some(updates) = &mut self.in_flight {
            updates.insert(sid.to_owned(), started);
        }
    }

    pub fn landed(&mut self) -> HashMap<String, bool> {
        self.synced = true;
        self.retry_at = None;
        self.attempts = 0;
        self.in_flight.take().unwrap_or_default()
    }

    fn failed(&mut self, now: f64) -> f64 {
        self.in_flight = None;
        let delay = (ACTIVE_RETRY_MIN * f64::from(1u32 << self.attempts.min(4))).min(ACTIVE_RETRY_MAX);
        self.attempts = self.attempts.saturating_add(1);
        self.retry_at = Some(now + delay);
        delay
    }

    fn is_due(&self, now: f64) -> bool {
        self.retry_at.is_some_and(|due| due <= now + 1e-9)
    }

    fn take_due(&mut self, now: f64) -> bool {
        if self.is_due(now) {
            self.retry_at = None;
            true
        } else {
            false
        }
    }
}

pub fn request_active(s: &mut App, reset_synced: bool) {
    if let Source::Live { requests: Some(r), .. } = &*s.source {
        s.stops.active_sync.start(reset_synced);
        r.send(Request::Active).ok();
    } else if reset_synced {
        s.stops.active_sync.start(true);
    }
}

pub fn active_failed(s: &mut App, e: &opencode_kit::wire_error::WireError, tx: &mut Tx) {
    call_failed(s, e, tx);
    let delay = s.stops.active_sync.failed(*s.clock);
    tx.wake_after(Duration::from_secs_f64(delay));
}

pub type ServerId = String;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CatchUp {
    #[default]
    Idle,
    AwaitingActive,
}

#[derive(Default)]
pub struct Links {
    states: HashMap<ServerId, Link>,
    heard: HashMap<ServerId, Probe>,
    catch_up: HashMap<ServerId, CatchUp>,
    refreshing: HashMap<ServerId, HashSet<String>>,
}

impl Links {
    pub fn state(&self, server: &str) -> Link {
        self.states.get(server).cloned().unwrap_or(Link::Online)
    }

    pub fn forget(&mut self, server: &str) {
        self.states.remove(server);
        self.heard.remove(server);
        self.catch_up.remove(server);
        self.refreshing.remove(server);
    }
}

fn server_of(s: &App) -> Option<ServerId> {
    crate::launch::window_server(s)
}

pub fn step_link(s: &mut App, server: &str, event: opencode_kit::servers::link::Event, tx: &mut Tx) -> bool {
    use opencode_kit::servers::link::Effect;
    let mut state = s.services.server_links.state(server);
    let was = state.dropped();
    let opened = matches!(event, Event::StreamUp);
    let effects = state.step(event);
    let dropped = state.dropped();
    if state == Link::Online {
        s.services.server_links.states.remove(server);
    } else {
        s.services.server_links.states.insert(server.to_owned(), state);
    }
    if opened || was != dropped {
        crate::servers::health::streaming(s, &opencode_kit::servers::ServerKey::new(server), !dropped, tx);
    }
    let mut changed = false;
    for effect in effects {
        match effect {
            Effect::Repaint => {
                tx.instant();
                changed = true;
            }
            Effect::WakeAt(at) => tx.wake_after(Duration::from_secs_f64((at - *s.clock).max(0.0))),
            Effect::Reconnect => {
                opencode_kit::client::Server::wake_reconnects();
                crate::servers::health::nudge(s, &opencode_kit::servers::ServerKey::new(server), tx);
            }
        }
    }
    changed
}

pub fn link_of(s: &App, server: &str) -> Link {
    s.services.server_links.state(server)
}

pub fn stream_down(s: &mut App, e: opencode_kit::wire_error::WireError, tx: &mut Tx) {
    let Some(server) = server_of(s) else { return };
    let now = *s.clock;
    if !s.transcripts.is_empty() {
        let gaps = &mut s.kernel.slots.get_mut(&crate::events::STREAM_GAPS).0;
        for (sid, t) in s.transcripts.iter() {
            gaps.entry(sid.clone()).or_default().extend(t.open_steps());
        }
    }
    *s.diag.status = e.to_string();
    step_link(s, &server, Event::StreamDown { now, error: Some(e) }, tx);
}

pub fn unanswered(s: &mut App, e: opencode_kit::wire_error::WireError, tx: &mut Tx) {
    let Some(server) = server_of(s) else { return };
    let now = *s.clock;
    *s.diag.status = e.to_string();
    step_link(s, &server, Event::Unanswered { now, error: Some(e) }, tx);
}

pub fn call_failed(s: &mut App, e: &opencode_kit::wire_error::WireError, tx: &mut Tx) {
    use opencode_kit::wire_error::WireKind;
    let Some(server) = server_of(s) else { return };
    if matches!(e.kind, WireKind::Unreachable(_) | WireKind::TimedOut | WireKind::Dropped(_)) {
        let now = *s.clock;
        step_link(s, &server, Event::CallFailed { now }, tx);
    }
}

pub fn back(s: &mut App) {
    let Some(server) = server_of(s) else { return };
    step_link(s, &server, Event::StreamUp, &mut Tx::default());
}

pub fn heard(s: &mut App) -> bool {
    let Some(server) = server_of(s) else { return false };
    if !matches!(s.services.server_links.state(&server), Link::Suspect { .. }) {
        return false;
    }
    step_link(s, &server, Event::Heard, &mut Tx::default())
}

pub fn down(s: &App) -> bool {
    link_of(s, crate::servers::runtime::active(s).as_str()) != Link::Online
}

pub fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let now = *s.clock;
    let mut changed = probed(s, tx);
    let ticking: Vec<ServerId> = s.services.server_links.states.iter().filter(|(_, l)| l.ticks()).map(|(k, _)| k.clone()).collect();
    for server in ticking {
        changed |= step_link(s, &server, Event::Tick { now }, tx);
    }
    if rune::Tracked::untracked(&s.stops).active_sync.is_due(now) && s.stops.active_sync.take_due(now) {
        request_active(s, false);
        crate::windows::peer::touch(s);
    }
    changed
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Probe {
    Unknown,
    Answering,
    SignedOut,
    Incompatible,
    Unreachable,
}

fn probed(s: &mut App, tx: &mut Tx) -> bool {
    use crate::view::server_unavailable::{self as unavailable, Cover};
    let now = *s.clock;
    let mut changed = false;
    let active_key = crate::servers::runtime::active(s).clone();
    for key in s.checkout.keys() {
        let server = key.as_str().to_owned();
        let healthy = crate::servers::health::get(&key).is_some_and(|h| opencode_servers::health::is_healthy(Some(&h)));
        let launch_offline = s.launch.phase(&server).is_some_and(|p| {
            matches!(p, crate::launch::Phase::Unlisted) || (key == active_key && p.offline())
        });
        let probe = match unavailable::cover(&key) {
            Some(Cover::SignedOut) => Probe::SignedOut,
            Some(Cover::Incompatible) => Probe::Incompatible,
            None if launch_offline || unavailable::unreachable(&key) => Probe::Unreachable,
            None if healthy => Probe::Answering,
            None => Probe::Unknown,
        };
        if s.services.server_links.heard.get(&server).copied().unwrap_or(Probe::Unknown) == probe {
            continue;
        }
        let event = match probe {
            Probe::SignedOut => Event::Unauthorized,
            Probe::Incompatible => Event::Healthy { compatible: false },
            Probe::Answering => Event::Healthy { compatible: true },
            Probe::Unreachable if matches!(link_of(s, &server), Link::Online | Link::Suspect { .. }) => continue,
            Probe::Unreachable => Event::Unreachable { now },
            Probe::Unknown => {
                s.services.server_links.heard.insert(server, probe);
                continue;
            }
        };
        s.services.server_links.heard.insert(server.clone(), probe);
        changed |= step_link(s, &server, event, tx);
    }
    changed
}

pub fn audit(s: &App) {
    use std::io::Write;
    static FILE: std::sync::OnceLock<Option<std::sync::Mutex<(std::fs::File, String)>>> = std::sync::OnceLock::new();
    let Some(file) = FILE.get_or_init(|| crate::arg("--stream-audit").and_then(|p| std::fs::File::create(p).ok()).map(|f| std::sync::Mutex::new((f, String::new())))) else { return };
    let Route::Session { id, .. } = &*s.route else { return };
    let Some(Message::Assistant(a)) = s.transcripts.get(id).and_then(|t| t.messages.iter().rev().find(|m| matches!(m, Message::Assistant(_)))) else { return };
    let text: String = a.parts.iter().filter_map(|p| if let Part::Text { text } = p { Some(text.as_str()) } else { None }).collect();
    let mut f = file.lock().unwrap_or_else(|e| e.into_inner());
    if f.1 == text {
        return;
    }
    let line = serde_json::json!({ "t": *s.clock, "msg": a.id, "done": a.completed.is_some(), "text": text });
    writeln!(f.0, "{line}").ok();
    f.1 = text;
}

pub fn catch_up(s: &mut App) {
    let Some(server) = server_of(s) else { return };
    s.services.server_links.catch_up.insert(server.clone(), CatchUp::AwaitingActive);
    s.services.server_links.refreshing.remove(&server);
    let Route::Session { id: open, .. } = &*s.route else { return };
    let root = s.root_of(open);
    let mut kids: Vec<String> = s.running.iter().filter(|id| id.as_str() != root && s.descends(id, root)).cloned().collect();
    for id in [root, open.as_str()] {
        for m in s.transcripts.get(id).map_or(&[][..], |t| &t.messages[..]) {
            let Message::Assistant(a) = m else { continue };
            for p in &a.parts {
                if let Part::Tool { name, status: ToolStatus::Running | ToolStatus::Pending, input, metadata, .. } = p
                    && matches!(name.as_str(), "task" | "subagent")
                    && let Some(child) = model::subagent_session(input, metadata)
                {
                    kids.push(child.to_owned());
                }
            }
        }
    }
    for id in kids {
        refresh(s, &server, id);
    }
}

fn refresh(s: &mut App, server: &str, id: String) {
    let Source::Live { requests: Some(r), .. } = &*s.source else { return };
    if s.services.server_links.refreshing.entry(server.to_owned()).or_default().insert(id.clone()) {
        r.send(Request::Session(id)).ok();
    }
}

pub fn active(s: &mut App, ids: &[String]) {
    let Some(server) = server_of(s) else { return };
    let catching_up = s.services.server_links.catch_up.remove(&server) == Some(CatchUp::AwaitingActive);
    let mut missing: Vec<String> = ids.iter().filter_map(|id| s.missing_ancestor(id)).collect();
    missing.sort();
    missing.dedup();
    for id in missing {
        s.fetch_info(&id);
    }
    if catching_up {
        let kids: Vec<String> = ids.iter().filter(|id| s.session(id).is_none_or(|i| i.parent.is_some())).cloned().collect();
        for id in kids {
            refresh(s, &server, id);
        }
    }
}

pub fn page_in(s: &mut App, id: &str) {
    let Some(server) = server_of(s) else { return };
    if s.services.server_links.refreshing.get_mut(&server).is_some_and(|ids| ids.remove(id)) {
        s.forget_agent_steps(id);
    }
}

mod story {
    use crate::App;
    use crate::stories::{Story, Trigger, replay};

    use super::{Event, Link, step_link};

    fn reconnecting(s: &mut App) {
        crate::open_scene(s);
        s.finish_stream();
        let server = super::server_of(s).unwrap_or_default();
        let now = *s.clock;
        step_link(s, &server, Event::StreamDown { now: now - super::QUIET, error: None }, &mut rune::Tx::default());
        step_link(s, &server, Event::Tick { now }, &mut rune::Tx::default());
        debug_assert_eq!(s.services.server_links.state(&server), Link::Reopening { since: now - super::QUIET, shown: true });
    }

    const KEYS: &[Trigger] = &[
        replay(|s, _| {
            let server = super::server_of(s).unwrap_or_default();
            let now = *s.clock;
            step_link(s, &server, Event::StreamDown { now, error: None }, &mut rune::Tx::default());
        }),
        Trigger { key: 'b', label: "Stream back", run: |s, _| super::back(s) },
    ];

    rune_register::register!(crate::stories::STORY_LIST: Story = [Story::session("Session/Reconnecting", KEYS)]);
    rune_register::register!(crate::scenes::SCENE_LIST: crate::scenes::Scene = [("reconnecting", reconnecting)]);
}
