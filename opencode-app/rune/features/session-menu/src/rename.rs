
use opencode_kit::client::Write;
use opencode_kit::servers::ServerKey;
use rune::machine::{Attempt, Effects, Seq};
use rune::{TextEdit, Tx};

use crate::host::{Offered, SessionMenuHost, on_server};
use crate::{Spot, Target};

pub const SAVE_TIMEOUT: f64 = 15.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    Unsaid,
    NotSent,
    ReadOnly,
    Refused,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Edit {
    #[default]
    Idle,
    Arming { target: Target, initial: String },
    Editing { target: Target, initial: String },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Save {
    #[default]
    Idle,
    Saving { attempt: Attempt, session: String, server: ServerKey, optimistic: String, confirmed: String, due: f64 },
}

pub enum Event<'a> {
    Start { target: Target, title: String },
    Armed,
    Blurred { draft: &'a str, now: f64 },
    Submit { draft: &'a str, now: f64 },
    Cancel,
    Replied { session: &'a str, server: &'a ServerKey, title: &'a str, ok: bool, current: Option<&'a str> },
    Tick { now: f64, current: Option<&'a str> },
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    Arm(String),
    Disarm,
    Remember { session: String, server: ServerKey, title: String },
    Save { session: String, server: ServerKey, title: String },
    WakeAt(f64),
    Failed,
}

pub fn step(seq: &mut Seq, edit: &mut Edit, save: &mut Save, event: Event<'_>) -> Effects<Effect> {
    match event {
        Event::Start { target, title } => {
            if *edit != Edit::Idle {
                return Effects::none();
            }
            *edit = Edit::Arming { target, initial: title.clone() };
            Effects::one(Effect::Arm(title))
        }
        Event::Armed => {
            if let Edit::Arming { target, initial } = std::mem::take(edit) {
                *edit = Edit::Editing { target, initial };
            }
            Effects::none()
        }
        Event::Cancel => close(edit),
        Event::Blurred { draft, now } => match edit {
            Edit::Editing { target, .. } if target.spot == Spot::Row => close(edit),
            Edit::Editing { .. } => commit(seq, edit, save, draft, now),
            _ => Effects::none(),
        },
        Event::Submit { draft, now } => commit(seq, edit, save, draft, now),
        Event::Replied { session, server, title, ok, current } => match save {
            Save::Saving { session: s, server: k, optimistic, .. } if s == session && k == server && optimistic == title => {
                let restore = failed(save, ok, current);
                *save = Save::Idle;
                restore
            }
            _ => Effects::none(),
        },
        Event::Tick { now, current } => match save {
            Save::Saving { due, .. } if now + 1e-9 >= *due => {
                let restore = failed(save, false, current);
                *save = Save::Idle;
                restore
            }
            _ => Effects::none(),
        },
    }
}

fn close(edit: &mut Edit) -> Effects<Effect> {
    if *edit == Edit::Idle {
        return Effects::none();
    }
    *edit = Edit::Idle;
    Effects::one(Effect::Disarm)
}

fn commit(seq: &mut Seq, edit: &mut Edit, save: &mut Save, draft: &str, now: f64) -> Effects<Effect> {
    let (Edit::Arming { target, initial } | Edit::Editing { target, initial }) = std::mem::take(edit) else {
        return Effects::none();
    };
    let next = draft.trim();
    if next.is_empty() || next == initial {
        return Effects::one(Effect::Disarm);
    }
    let confirmed = match save {
        Save::Saving { session, server, confirmed, .. } if *session == target.id && *server == target.server => confirmed.clone(),
        _ => initial,
    };
    let due = now + SAVE_TIMEOUT;
    *save = Save::Saving { attempt: seq.next(), session: target.id.clone(), server: target.server.clone(), optimistic: next.to_owned(), confirmed, due };
    Effects::Many(vec![
        Effect::Disarm,
        Effect::Remember { session: target.id.clone(), server: target.server.clone(), title: next.to_owned() },
        Effect::Save { session: target.id, server: target.server, title: next.to_owned() },
        Effect::WakeAt(due),
    ])
}

fn failed(save: &Save, ok: bool, current: Option<&str>) -> Effects<Effect> {
    let Save::Saving { session, server, optimistic, confirmed, .. } = save else {
        return Effects::none();
    };
    if ok {
        return Effects::none();
    }
    let restore = (current == Some(optimistic.as_str())).then(|| Effect::Remember {
        session: session.clone(),
        server: server.clone(),
        title: confirmed.clone(),
    });
    match restore {
        Some(r) => Effects::two(r, Effect::Failed),
        None => Effects::one(Effect::Failed),
    }
}

pub fn begin_rename(host: &mut dyn SessionMenuHost, t: &Target) {
    if host.menus().generating(&t.server, &t.id) {
        return;
    }
    let Some(title) = on_server(host, &t.server, |h| h.session(&t.id).map(|i| i.title.clone())).flatten() else {
        return;
    };
    finish_rename(host, true);
    dispatch(host, Event::Start { target: t.clone(), title }, Why::Unsaid);
}

pub fn finish_rename(host: &mut dyn SessionMenuHost, save: bool) {
    if host.menus().renaming().is_none() {
        return;
    }
    let draft = host.menus().edit.text.clone();
    let now = host.clock();
    let event = if save { Event::Submit { draft: &draft, now } } else { Event::Cancel };
    dispatch(host, event, Why::Unsaid);
}

pub(crate) fn dispatch(host: &mut dyn SessionMenuHost, event: Event<'_>, why: Why) {
    let waiting = match &host.menus().save {
        Save::Saving { session, optimistic, .. } => Some((session.clone(), optimistic.clone())),
        _ => None,
    };
    let effects = {
        let m = host.menus_mut();
        step(&mut m.seq, &mut m.rename, &mut m.save, event)
    };
    for effect in effects {
        match effect {
            Effect::Arm(title) => {
                let mut edit = TextEdit::new(title);
                edit.anchor = edit.text.len();
                edit.focus = 0;
                edit.focused = true;
                host.menus_mut().edit = edit;
                host.on_rename_focus_taken();
            }
            Effect::Disarm => host.menus_mut().edit.focused = false,
            Effect::Remember { session, server, title } => {
                let _ = on_server(host, &server, |h| {
                    if h.session(&session).is_some() {
                        if let Some(sessions) = h.sessions_mut()
                            && let Some(info) = sessions.iter_mut().find(|s| s.id == session)
                        {
                            info.title = title.clone();
                        }
                        h.on_session_renamed(&server, &session, &title);
                        h.save_tabs();
                    }
                });
            }
            Effect::Save { session, server, title } => {
                let (offered, current) = on_server(host, &server, |h| {
                    let offered = h.write_server_quiet(Write::Rename { session: session.clone(), title: title.clone() });
                    (offered, h.session(&session).map(|i| i.title.clone()))
                })
                .unwrap_or((Offered::NoWriter, None));
                let sent = offered == Offered::Sent;
                if host.stage_active() || !sent {
                    let why = match offered {
                        Offered::Sent => why,
                        Offered::NoWriter => Why::NotSent,
                        Offered::ReadOnly => Why::ReadOnly,
                    };
                    return dispatch(
                        host,
                        Event::Replied { session: &session, server: &server, title: &title, ok: sent, current: current.as_deref() },
                        why,
                    );
                }
            }
            Effect::WakeAt(_) => {}
            Effect::Failed => match why {
                Why::Unsaid => {
                    host.menus_mut().gave_up = waiting.clone();
                    host.toast_fail(opencode_i18n::t!("common.requestFailed"), "");
                }
                Why::NotSent => host.toast_fail(opencode_i18n::t!("common.requestFailed"), opencode_i18n::t!("rune.send.disconnected")),
                Why::ReadOnly => host.toast_fail(opencode_i18n::t!("rune.send.nothingSent"), opencode_i18n::t!("rune.jobs.readOnly")),
                Why::Refused => {}
            },
        }
    }
}

pub fn rename_session(host: &mut dyn SessionMenuHost, id: &str, title: &str) -> bool {
    let title = title.trim();
    let Some(current) = host.session(id).map(|s| s.title.as_str()) else {
        return false;
    };
    if title.is_empty() || title == current {
        return false;
    }
    if let Some(sessions) = host.sessions_mut()
        && let Some(info) = sessions.iter_mut().find(|s| s.id == id)
    {
        info.title = title.to_owned();
    }
    let server = host.active_server();
    host.on_session_renamed(&server, id, title);
    host.save_tabs();
    host.write_server(Write::Rename { session: id.to_owned(), title: title.to_owned() });
    true
}

pub fn poll_rename(host: &mut dyn SessionMenuHost, now: f64, tx: &mut Tx) -> bool {
    let gen_changed = crate::generate_title::poll(host, now, tx);
    let before = host.menus().renaming();
    let focused = host.menus().edit.focused;
    let arming = matches!(host.menus().rename, Edit::Arming { .. });
    let editing = matches!(host.menus().rename, Edit::Editing { .. });
    if arming && focused {
        dispatch(host, Event::Armed, Why::Unsaid);
    } else if editing && !focused {
        let draft = host.menus().edit.text.clone();
        dispatch(host, Event::Blurred { draft: &draft, now }, Why::Unsaid);
    }
    if let Save::Saving { session, server, due, .. } = &host.menus().save {
        let (session, server, due) = (session.clone(), server.clone(), *due);
        if now + 1e-9 >= due {
            let title = on_server(host, &server, |h| h.session(&session).map(|i| i.title.clone())).flatten();
            dispatch(host, Event::Tick { now, current: title.as_deref() }, Why::Unsaid);
        }
        if matches!(host.menus().save, Save::Saving { .. }) {
            tx.wake_at(due);
        }
    }
    let dialog = crate::rename_dialog::poll(host, now, tx);
    gen_changed || before != host.menus().renaming() || dialog
}