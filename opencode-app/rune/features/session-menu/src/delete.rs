
use opencode_kit::client::Write;
use opencode_kit::model::SessionInfo;
use opencode_kit::servers::ServerKey;
use rune::Tx;
use rune::machine::Effects;

use crate::DELETE_OVERLAY_ID;
use crate::host::{SessionMenuHost, on_server};

pub const TIMEOUT: f64 = 15.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub session: String,
    pub server: ServerKey,
    pub title: String,
}

#[derive(Clone, Debug, Default)]
pub enum Delete {
    #[default]
    Closed,
    Confirming { asked: Asked },
}

pub enum Event {
    Ask(Asked),
    Cancel,
    Confirm { tree: Vec<SessionInfo> },
}

#[derive(Debug)]
pub enum Effect {
    Hide(ServerKey, Vec<String>),
    Defer { server: ServerKey, session: String, hidden: Vec<SessionInfo> },
}

pub fn step(delete: &mut Delete, event: Event) -> Effects<Effect> {
    match (std::mem::take(delete), event) {
        (_, Event::Ask(asked)) => {
            *delete = Delete::Confirming { asked };
            Effects::none()
        }
        (Delete::Confirming { .. }, Event::Cancel) => Effects::none(),
        (Delete::Confirming { asked }, Event::Confirm { tree }) => {
            if tree.is_empty() {
                return Effects::none();
            }
            let hide = Effect::Hide(asked.server.clone(), tree.iter().map(|s| s.id.clone()).collect());
            Effects::two(hide, Effect::Defer { server: asked.server, session: asked.session, hidden: tree })
        }
        (state, _) => {
            *delete = state;
            Effects::none()
        }
    }
}

#[derive(Clone, Debug)]
struct Sending {
    server: ServerKey,
    session: String,
    hidden: Vec<SessionInfo>,
    due: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Sent(Vec<Sending>);

pub enum SentEvent {
    Sent { server: ServerKey, session: String, hidden: Vec<SessionInfo>, now: f64 },
    Replied { session: String, server: ServerKey, ok: bool },
    Tick { now: f64 },
}

#[derive(Debug)]
pub enum SentEffect {
    Removed(ServerKey, Vec<String>),
    Failed(ServerKey, Vec<SessionInfo>),
    WakeAt(f64),
}

impl Sent {
    pub fn step(&mut self, event: SentEvent) -> Effects<SentEffect> {
        match event {
            SentEvent::Sent { server, session, hidden, now } => {
                let due = now + TIMEOUT;
                self.0.retain(|s| !(s.session == session && s.server == server));
                self.0.push(Sending { server, session, hidden, due });
                Effects::one(SentEffect::WakeAt(due))
            }
            SentEvent::Replied { session, server, ok } => {
                let Some(at) = self.0.iter().position(|s| s.session == session && s.server == server) else {
                    return if ok { Effects::one(SentEffect::Removed(server, vec![session])) } else { Effects::none() };
                };
                let s = self.0.remove(at);
                if ok {
                    return Effects::one(SentEffect::Removed(s.server, s.hidden.into_iter().map(|h| h.id).collect()));
                }
                Effects::one(SentEffect::Failed(s.server, s.hidden))
            }
            SentEvent::Tick { now } => {
                let (late, waiting): (Vec<Sending>, Vec<Sending>) = std::mem::take(&mut self.0).into_iter().partition(|s| now + 1e-9 >= s.due);
                self.0 = waiting;
                let mut effects: Vec<SentEffect> = late.into_iter().map(|s| SentEffect::Failed(s.server, s.hidden)).collect();
                effects.extend(self.next_due().map(SentEffect::WakeAt));
                Effects::Many(effects)
            }
        }
    }

    pub fn next_due(&self) -> Option<f64> {
        self.0.iter().map(|s| s.due).reduce(f64::min)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

pub fn ask_delete(host: &mut dyn SessionMenuHost, id: &str) {
    let server = host.active_server();
    ask_delete_on(host, &server, id);
}

pub fn ask_delete_on(host: &mut dyn SessionMenuHost, server: &ServerKey, id: &str) {
    let title = on_server(host, server, |h| h.session(id).map(crate::title_of))
        .flatten()
        .unwrap_or_else(|| opencode_i18n::t!("command.session.new").to_owned());
    let asked = Asked { session: id.to_owned(), server: server.clone(), title };
    dispatch(host, Event::Ask(asked), &mut Tx::default());
}

pub fn cancel_delete(host: &mut dyn SessionMenuHost, tx: &mut Tx) {
    dispatch(host, Event::Cancel, tx);
}

pub fn delete_session(host: &mut dyn SessionMenuHost, tx: &mut Tx) {
    let Some(asked) = host.menus().asked().cloned() else {
        return;
    };
    let tree = on_server(host, &asked.server, |h| {
        let mut gone = vec![asked.session.clone()];
        let mut at = 0;
        while at < gone.len() {
            let parent = gone[at].clone();
            gone.extend(h.sessions().iter().filter(|s| s.parent.as_deref() == Some(&parent)).map(|s| s.id.clone()));
            at += 1;
        }
        gone.iter().filter_map(|g| h.session(g).cloned()).collect()
    })
    .unwrap_or_default();
    dispatch(host, Event::Confirm { tree }, tx);
}

pub fn poll_delete(host: &mut dyn SessionMenuHost, now: f64, tx: &mut Tx) -> bool {
    let Some(due) = host.menus().sent.next_due() else {
        return false;
    };
    if now + 1e-9 < due {
        tx.wake_at(due);
        return false;
    }
    sent_event(host, SentEvent::Tick { now }, "", tx);
    true
}

fn dispatch(host: &mut dyn SessionMenuHost, event: Event, tx: &mut Tx) {
    let was_open = host.menus().asked().is_some();
    if !was_open && matches!(event, Event::Cancel | Event::Confirm { .. }) {
        return;
    }
    let effects = step(&mut host.menus_mut().delete, event);
    let now_open = host.menus().asked().is_some();
    match (was_open, now_open) {
        (false, true) => {
            tx.instant();
            host.on_overlay_opened(DELETE_OVERLAY_ID, None);
        }
        (true, false) => {
            tx.instant();
            host.on_overlay_closed(DELETE_OVERLAY_ID);
        }
        _ => {}
    }
    for effect in effects {
        tx.instant();
        match effect {
            Effect::Hide(server, ids) => {
                let _ = on_server(host, &server, |h| {
                    h.record_inbox_shown();
                    if let Some(sessions) = h.sessions_mut() {
                        sessions.retain(|s| !ids.contains(&s.id));
                    }
                    h.on_sessions_hidden(&server, &ids);
                });
            }
            Effect::Defer { server, session, hidden } => {
                host.offer_delete_undo(opencode_i18n::t!("rune.undo.sessionDeleted"), server, session, hidden);
            }
        }
    }
}

pub fn send_delete(host: &mut dyn SessionMenuHost, server: ServerKey, session: String, hidden: Vec<SessionInfo>, tx: &mut Tx) {
    let now = host.clock();
    sent_event(host, SentEvent::Sent { server: server.clone(), session: session.clone(), hidden, now }, "", tx);
    let sent = on_server(host, &server, |h| h.write_server(Write::Delete(session.clone()))).unwrap_or(false);
    if host.stage_active() || !sent {
        sent_event(host, SentEvent::Replied { session, server, ok: sent }, "", tx);
    }
}

pub fn undelete(host: &mut dyn SessionMenuHost, server: &ServerKey, hidden: Vec<SessionInfo>) {
    let _ = on_server(host, server, |h| unhide(h, server, hidden));
}

fn unhide(host: &mut dyn SessionMenuHost, server: &ServerKey, hidden: Vec<SessionInfo>) {
    if hidden.is_empty() {
        return;
    }
    let missing: Vec<SessionInfo> = hidden.into_iter().filter(|h| host.session(&h.id).is_none()).collect();
    if !missing.is_empty()
        && let Some(sessions) = host.sessions_mut()
    {
        sessions.extend(missing);
    }
    host.on_sessions_unhidden(server);
}

pub(crate) fn sent_event(host: &mut dyn SessionMenuHost, event: SentEvent, why: &str, tx: &mut Tx) {
    let effects = host.menus_mut().sent.step(event);
    for effect in effects {
        match effect {
            SentEffect::WakeAt(due) => tx.wake_at(due),
            SentEffect::Removed(server, gone) => {
                tx.instant();
                let _ = on_server(host, &server, |h| {
                    h.record_inbox_shown();
                    if let Some(sessions) = h.sessions_mut() {
                        sessions.retain(|s| !gone.contains(&s.id));
                    }
                    h.on_sessions_removed(&server, &gone, tx);
                });
            }
            SentEffect::Failed(server, hidden) => {
                tx.instant();
                let _ = on_server(host, &server, |h| unhide(h, &server, hidden));
                if why.is_empty() {
                    host.toast_fail(opencode_i18n::t!("session.delete.failed.title"), "");
                }
            }
        }
    }
}