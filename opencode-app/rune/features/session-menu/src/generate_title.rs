
use opencode_i18n::t;
use opencode_kit::client::Write;
use opencode_kit::servers::ServerKey;
use opencode_kit::wire_error::WireError;
use rune::Tx;

use crate::SessionMenuHost;
use crate::host::on_server;

const TIMEOUT_SECS: f64 = 90.0;
const REFRESH_SETTLE_SECS: f64 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Succeeded,
    TimedOut,
}

#[derive(Clone, Debug)]
struct InFlight {
    server: ServerKey,
    session: String,
    previous_title: Option<String>,
    deadline: f64,
}

#[derive(Clone, Debug)]
struct PendingRefresh {
    server: ServerKey,
    session: String,
    previous_title: Option<String>,
    outcome: Outcome,
    settle_at: f64,
}

#[derive(Default)]
pub struct Generating {
    active: Vec<InFlight>,
    pending_refresh: Vec<PendingRefresh>,
}

pub enum Event<'a> {
    Asked { server: &'a ServerKey, session: &'a str, previous_title: Option<String>, now: f64 },
    Replied { server: &'a ServerKey, session: &'a str, failed: bool, now: f64 },
    Tick { now: f64 },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    Send,
    Refresh { server: ServerKey, session: String },
    CheckRefreshed { server: ServerKey, session: String, previous_title: Option<String>, outcome: Outcome },
    WakeAt(u64),
}

impl Generating {
    pub fn has(&self, server: &ServerKey, session: &str) -> bool {
        self.active.iter().any(|e| &e.server == server && e.session == session)
    }

    pub fn step(&mut self, event: Event<'_>) -> Vec<Effect> {
        match event {
            Event::Asked { server, session, previous_title, now } => {
                if self.has(server, session) {
                    return Vec::new();
                }
                self.pending_refresh.retain(|p| !(&p.server == server && p.session == session));
                let deadline = now + TIMEOUT_SECS;
                self.active.push(InFlight {
                    server: server.clone(),
                    session: session.to_owned(),
                    previous_title,
                    deadline,
                });
                vec![Effect::Send, Effect::WakeAt((deadline * 1000.0) as u64)]
            }
            Event::Replied { server, session, failed, now } => {
                let Some(pos) = self.active.iter().position(|e| &e.server == server && e.session == session) else {
                    return Vec::new();
                };
                let entry = self.active.remove(pos);
                if failed {
                    return Vec::new();
                }
                let settle_at = now + REFRESH_SETTLE_SECS;
                self.pending_refresh.push(PendingRefresh {
                    server: entry.server.clone(),
                    session: entry.session.clone(),
                    previous_title: entry.previous_title,
                    outcome: Outcome::Succeeded,
                    settle_at,
                });
                vec![
                    Effect::Refresh { server: entry.server, session: entry.session },
                    Effect::WakeAt((settle_at * 1000.0) as u64),
                ]
            }
            Event::Tick { now } => {
                let mut effects = Vec::new();
                let mut idx = 0;
                while idx < self.active.len() {
                    if now >= self.active[idx].deadline {
                        let entry = self.active.remove(idx);
                        let settle_at = now + REFRESH_SETTLE_SECS;
                        effects.push(Effect::Refresh {
                            server: entry.server.clone(),
                            session: entry.session.clone(),
                        });
                        self.pending_refresh.push(PendingRefresh {
                            server: entry.server,
                            session: entry.session,
                            previous_title: entry.previous_title,
                            outcome: Outcome::TimedOut,
                            settle_at,
                        });
                    } else {
                        idx += 1;
                    }
                }
                let mut p = 0;
                while p < self.pending_refresh.len() {
                    if now >= self.pending_refresh[p].settle_at {
                        let item = self.pending_refresh.remove(p);
                        effects.push(Effect::CheckRefreshed {
                            server: item.server,
                            session: item.session,
                            previous_title: item.previous_title,
                            outcome: item.outcome,
                        });
                    } else {
                        p += 1;
                    }
                }
                let next_due = self
                    .active
                    .iter()
                    .map(|e| e.deadline)
                    .chain(self.pending_refresh.iter().map(|p| p.settle_at))
                    .reduce(f64::min);
                if let Some(due) = next_due {
                    effects.push(Effect::WakeAt((due * 1000.0) as u64));
                }
                effects
            }
        }
    }
}

pub fn set_title(host: &mut dyn SessionMenuHost, id: &str, words: &str) {
    let words = words.trim();
    if !words.is_empty() {
        host.write_server(Write::Rename { session: id.to_owned(), title: words.to_owned() });
        return;
    }
    let server = host.active_server();
    regenerate(host, &server, id);
}

pub fn regenerate(host: &mut dyn SessionMenuHost, server: &ServerKey, id: &str) {
    let info = on_server(host, server, |h| {
        h.session(id).map(|i| (i.parent.is_some(), i.title.clone()))
    })
    .flatten();
    if info.as_ref().is_some_and(|(is_subagent, _)| *is_subagent) {
        return;
    }
    let previous_title = info.map(|(_, title)| title);
    let now = host.clock();
    let effects = host.menus_mut().generating.step(Event::Asked {
        server,
        session: id,
        previous_title,
        now,
    });
    if !effects.iter().any(|e| matches!(e, Effect::Send)) {
        return;
    }
    let sent = on_server(host, server, |h| {
        h.write_server(Write::Rename { session: id.to_owned(), title: String::new() })
    })
    .unwrap_or(false);
    if host.stage_active() || !sent {
        let _ = host.menus_mut().generating.step(Event::Replied {
            server,
            session: id,
            failed: true,
            now,
        });
    }
}

pub fn replied(host: &mut dyn SessionMenuHost, session: &str, error: Option<WireError>) {
    let server = host.active_server();
    let now = host.clock();
    let effects = host.menus_mut().generating.step(Event::Replied {
        server: &server,
        session,
        failed: error.is_some(),
        now,
    });
    if let Some(e) = error {
        let desc = host.format_wire_error("", &e);
        let fallback = t!("toast.session.regenerateTitle.failed.description");
        host.toast_fail(
            t!("toast.session.regenerateTitle.failed.title"),
            if desc.is_empty() { fallback } else { &desc },
        );
        return;
    }
    for effect in effects {
        if let Effect::Refresh { session, .. } = effect {
            host.refresh_session(&session);
        }
    }
}

pub fn poll(host: &mut dyn SessionMenuHost, now: f64, tx: &mut Tx) -> bool {
    if host.menus().generating.active.is_empty() && host.menus().generating.pending_refresh.is_empty() {
        return false;
    }
    let effects = host.menus_mut().generating.step(Event::Tick { now });
    let mut changed = false;
    for effect in effects {
        match effect {
            Effect::Send => {}
            Effect::Refresh { server, session } => {
                changed = true;
                let _ = on_server(host, &server, |h| h.refresh_session(&session));
            }
            Effect::CheckRefreshed { server, session, previous_title, outcome } => {
                let updated = on_server(host, &server, |h| h.session(&session).map(|i| i.title.clone())).flatten();
                if let Some(ref title) = updated
                    && previous_title.as_deref() != Some(title.as_str())
                {
                    host.on_session_renamed(&server, &session, title);
                }
                match outcome {
                    Outcome::Succeeded if updated.is_some() && updated == previous_title => {
                        changed = true;
                        host.toast_say(
                            t!("toast.session.regenerateTitle.unchanged.title"),
                            t!("toast.session.regenerateTitle.unchanged.description"),
                        );
                    }
                    Outcome::TimedOut if updated.as_deref().is_none_or(str::is_empty) || updated == previous_title => {
                        changed = true;
                        host.toast_fail(
                            t!("toast.session.regenerateTitle.failed.title"),
                            t!("toast.session.regenerateTitle.failed.description"),
                        );
                    }
                    _ => {}
                }
            }
            Effect::WakeAt(due_ms) => {
                let wait = ((due_ms as f64) / 1000.0 - now).max(0.05);
                tx.wake_after(std::time::Duration::from_secs_f64(wait));
            }
        }
    }
    changed
}