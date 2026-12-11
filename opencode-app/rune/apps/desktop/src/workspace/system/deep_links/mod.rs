
use rune::Tx;
use rune::machine::Effects;

mod dialog;
#[cfg(not(target_arch = "wasm32"))]
mod parse;
mod session;

pub(crate) use dialog::{asking, decline_current, dialog, key};
pub(crate) use session::LOOKUPS;
use session::{open_session, poll_session_lookups};
#[cfg(not(target_arch = "wasm32"))]
use parse::{Jump, console_return, jump, project, session_link};

use crate::reconnect::ServerId;
use crate::{App, Source};

pub const DEEP_LINK_OVERLAY_ID: &str = "dialog.deep_link_open";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queued {
    pub server: ServerId,
    pub dir: String,
    pub prompt: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeepLink {
    Folder(Queued),
    Session { session_id: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeepLinkConfirm {
    Idle { attempt: u64 },
    Asking { attempt: u64, link: Queued, queued: Vec<Queued> },
}

impl Default for DeepLinkConfirm {
    fn default() -> Self {
        Self::Idle { attempt: 0 }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeepLinks {
    confirm: DeepLinkConfirm,
    waiting: Vec<DeepLink>,
    prompt: Option<Pending>,
}

#[derive(Clone, Debug, PartialEq)]
struct Pending {
    dir: String,
    prompt: String,
    at: f64,
    before: Option<String>,
}

pub enum DeepLinkEvent {
    Received(DeepLink),
    Accepted { attempt: u64 },
    Declined { attempt: u64 },
    Ready { server: ServerId },
}

#[derive(Debug, PartialEq, Eq)]
pub enum DeepLinkEffect {
    Focus,
    Open { server: ServerId, dir: String, prompt: Option<String> },
    OpenSession { session_id: String },
}

impl DeepLinks {
    pub fn step(&mut self, event: DeepLinkEvent, ready: impl Fn(&str) -> bool) -> Effects<DeepLinkEffect> {
        let mut effects = Effects::none();
        match event {
            DeepLinkEvent::Received(DeepLink::Folder(link)) => {
                effects.push(DeepLinkEffect::Focus);
                match &mut self.confirm {
                    DeepLinkConfirm::Asking { queued, .. } => queued.push(link),
                    DeepLinkConfirm::Idle { attempt } => {
                        let next_attempt = attempt.saturating_add(1);
                        self.confirm = DeepLinkConfirm::Asking { attempt: next_attempt, link, queued: Vec::new() };
                    }
                }
                return effects;
            }
            DeepLinkEvent::Received(DeepLink::Session { session_id }) => {
                effects.push(DeepLinkEffect::Focus);
                self.waiting.push(DeepLink::Session { session_id });
            }
            DeepLinkEvent::Accepted { attempt } => {
                let current = std::mem::take(&mut self.confirm);
                match current {
                    DeepLinkConfirm::Asking { attempt: cur, link, queued } if cur == attempt => {
                        self.confirm = advance_confirm(attempt, queued);
                        self.waiting.push(DeepLink::Folder(link));
                    }
                    other => {
                        self.confirm = other;
                        return effects;
                    }
                }
            }
            DeepLinkEvent::Declined { attempt } => {
                let current = std::mem::take(&mut self.confirm);
                match current {
                    DeepLinkConfirm::Asking { attempt: cur, queued, .. } if cur == attempt => {
                        self.confirm = advance_confirm(attempt, queued);
                    }
                    other => self.confirm = other,
                }
                return effects;
            }
            DeepLinkEvent::Ready { .. } => {}
        }
        let queue = std::mem::take(&mut self.waiting);
        let mut held = self.prompt.is_some();
        let mut later = Vec::new();
        for link in queue {
            match link {
                DeepLink::Folder(q) => {
                    if held || !ready(&q.server) {
                        later.push(DeepLink::Folder(q));
                        continue;
                    }
                    held = q.prompt.is_some();
                    effects.push(DeepLinkEffect::Open { server: q.server, dir: q.dir, prompt: q.prompt });
                }
                DeepLink::Session { session_id } => {
                    if !ready(opencode_kit::servers::ServerKey::SIDECAR) {
                        later.push(DeepLink::Session { session_id });
                        continue;
                    }
                    effects.push(DeepLinkEffect::OpenSession { session_id });
                }
            }
        }
        self.waiting = later;
        effects
    }

    pub fn is_waiting(&self) -> bool { !self.waiting.is_empty() }

    pub fn asking(&self) -> Option<(u64, &Queued)> {
        match &self.confirm {
            DeepLinkConfirm::Asking { attempt, link, .. } => Some((*attempt, link)),
            DeepLinkConfirm::Idle { .. } => None,
        }
    }
}

fn advance_confirm(attempt: u64, mut queued: Vec<Queued>) -> DeepLinkConfirm {
    if queued.is_empty() {
        DeepLinkConfirm::Idle { attempt }
    } else {
        let link = queued.remove(0);
        DeepLinkConfirm::Asking { attempt: attempt.saturating_add(1), link, queued }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn open(s: &mut App, url: &str, tx: &mut Tx) {
    if let Some(click) = rune_notify::click_from_url(url) {
        crate::notifications::clicked(s, &click);
        return;
    }
    if let Some(id) = console_return(url, crate::launch::product().scheme()) {
        match crate::windows::handle(&id) {
            Some(w) => w.focus(),
            None => rune_notify::bring_to_front(),
        }
        return;
    }
    match jump(url, crate::launch::product().scheme()) {
        Some(Jump::NewWindow) => {
            crate::windows::new_window(s);
            return;
        }
        Some(Jump::NewSession) => {
            rune_notify::bring_to_front();
            s.close_settings();
            s.new_session(tx);
            return;
        }
        Some(Jump::Session(id)) => {
            crate::notifications::clicked(s, &rune_notify::Click { id: String::new(), info: vec![("session".into(), id), ("server".into(), String::new())] });
            return;
        }
        None => {}
    }
    let product = crate::launch::product();
    let scheme = product.scheme();
    if let Some(session_id) = session_link(url, scheme) {
        let ready = ready_servers(s);
        let effects = s
            .services
            .deep_links
            .step(DeepLinkEvent::Received(DeepLink::Session { session_id }), |server| ready.iter().any(|r| r == server));
        run(s, effects, tx);
        return;
    }
    match (project(url, scheme), server_of(s)) {
        (Some((dir, prompt)), Some(server)) => {
            let ready = ready_servers(s);
            let effects = s
                .services
                .deep_links
                .step(DeepLinkEvent::Received(DeepLink::Folder(Queued { server, dir, prompt })), |server| ready.iter().any(|r| r == server));
            run(s, effects, tx);
        }
        _ => eprintln!("opencode-rune: ignored a link it doesn't open: {url}"),
    }
}

#[cfg(target_arch = "wasm32")]
pub fn open(_: &mut App, _: &str, _: &mut Tx) {}

pub fn drain(s: &mut App, tx: &mut Tx) -> bool {
    let mut changed = type_prompt(s) | poll_session_lookups(s, tx);
    if !s.services.deep_links.is_waiting() {
        return changed;
    }
    if let Some(p) = &s.services.deep_links.prompt {
        tx.wake_after(std::time::Duration::from_secs_f64((p.at + 30.0 - *s.clock).max(0.0) + 0.05));
    }
    let ready = ready_servers(s);
    let Some(server) = ready.first().cloned() else { return changed };
    let effects = s.services.deep_links.step(DeepLinkEvent::Ready { server }, |server| ready.iter().any(|r| r == server));
    changed |= run(s, effects, tx);
    changed
}

fn run(s: &mut App, effects: Effects<DeepLinkEffect>, tx: &mut Tx) -> bool {
    let mut changed = false;
    for effect in effects {
        match effect {
            #[cfg(not(target_arch = "wasm32"))]
            DeepLinkEffect::Focus if s.live() => rune_notify::bring_to_front(),
            DeepLinkEffect::Focus => {}
            DeepLinkEffect::Open { server, dir, prompt } => {
                s.close_settings();
                crate::servers::runtime::switch(s, &opencode_kit::servers::ServerKey::new(&server));
                let before = match &*s.route {
                    crate::Route::Session { id, .. } => Some(id.clone()),
                    _ => None,
                };
                s.open_project_dir(&dir, true, tx);
                if let Some(prompt) = prompt {
                    s.services.deep_links.prompt = Some(Pending { dir, prompt, at: *s.clock, before });
                }
                changed = true;
            }
            DeepLinkEffect::OpenSession { session_id } => {
                changed |= open_session(s, session_id, tx);
            }
        }
    }
    changed
}

#[cfg(not(target_arch = "wasm32"))]
fn server_of(_: &App) -> Option<ServerId> {
    Some(opencode_kit::servers::ServerKey::SIDECAR.to_owned())
}

fn ready_servers(s: &mut App) -> Vec<ServerId> {
    if s.live() && !s.kernel.slots.get(&crate::restore::RESTORE).hydrated() {
        return Vec::new();
    }
    let can_write = |s: &mut App| matches!(&*s.source, Source::Live { writes: Some(_), .. } | Source::Fixture);
    s.checkout.keys().into_iter().filter(|k| crate::servers::runtime::with_server(s, k, can_write).unwrap_or(false)).map(|k| k.as_str().to_owned()).collect()
}

fn type_prompt(s: &mut App) -> bool {
    let Some(Pending { dir, prompt, at, before }) = s.services.deep_links.prompt.clone() else { return false };
    if *s.clock - at > 30.0 {
        s.services.deep_links.prompt = None;
        return false;
    }
    let crate::Route::Session { id, .. } = &*s.route else { return false };
    let same = |a: &str, b: &str| a.trim_end_matches(['/', '\\']).eq_ignore_ascii_case(b.trim_end_matches(['/', '\\']));
    if before.as_deref() == Some(id.as_str()) || !s.session(id).is_some_and(|i| same(&i.directory, &dir)) {
        return false;
    }
    s.services.deep_links.prompt = None;
    if !s.composer.text.is_empty() {
        return false;
    }
    *s.composer = rune::TextEdit::new(prompt);
    true
}

mod scenes {
    use super::{DeepLink, DeepLinkEvent, Queued};
    use crate::App;

    fn open_deep_link_confirm(s: &mut App) {
        crate::scenes::open_scene(s);
        let server = opencode_kit::servers::ServerKey::SIDECAR.to_owned();
        let _ = s.services.deep_links.step(
            DeepLinkEvent::Received(DeepLink::Folder(Queued {
                server: server.clone(),
                dir: "/Users/dev/untrusted-repo".into(),
                prompt: None,
            })),
            |_| true,
        );
        let _ = s.services.deep_links.step(
            DeepLinkEvent::Received(DeepLink::Folder(Queued {
                server,
                dir: "/Users/dev/second-repo".into(),
                prompt: None,
            })),
            |_| true,
        );
    }

    fn open_deep_link_confirm_prompt(s: &mut App) {
        crate::scenes::open_scene(s);
        let server = opencode_kit::servers::ServerKey::SIDECAR.to_owned();
        let _ = s.services.deep_links.step(
            DeepLinkEvent::Received(DeepLink::Folder(Queued {
                server,
                dir: "/Users/dev/untrusted-repo".into(),
                prompt: Some("  fix \u{202e}the build\nline two\nline three\nline four\nline five hidden  ".into()),
            })),
            |_| true,
        );
    }

    fn open_deep_link_session(s: &mut App) {
        crate::scenes::open_scene(s);
        let _ = s.services.deep_links.step(
            DeepLinkEvent::Received(DeepLink::Session {
                session_id: "ses_fx0003aaaaaaaaaaaaaaaaaa".into(),
            }),
            |_| false,
        );
    }

    fn open_deep_link_session_not_found(s: &mut App) {
        crate::scenes::open_scene(s);
        let _ = s.services.deep_links.step(
            DeepLinkEvent::Received(DeepLink::Session {
                session_id: "ses_missing_9999999999999999".into(),
            }),
            |_| false,
        );
    }

    rune_register::register!(crate::scenes::SCENE_LIST: crate::scenes::Scene = [
        ("deep-link-confirm", open_deep_link_confirm),
        ("deep-link-confirm-prompt", open_deep_link_confirm_prompt),
        ("deep-link-session", open_deep_link_session),
        ("deep-link-session-not-found", open_deep_link_session_not_found),
    ]);
}