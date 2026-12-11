
use std::collections::HashMap;
use std::time::Duration;

use opencode_kit::client::Write;
use opencode_kit::model::Pending;
use opencode_kit::wire_error::{WireError, WireKind};
use rune::machine::{Attempt, Effects};
use serde_json::{Value, json};

use crate::question::reply::{self as form, Action};

pub mod reply;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplyTimeoutKind {
    Permission,
    Form,
}

#[derive(Default)]
pub struct Sent(pub HashMap<String, Request>);

pub struct Request {
    kind: Kind,
    owed: u32,
}

enum Kind {
    Permission(reply::Reply),
    Form(form::Reply),
}

impl Sent {
    pub fn busy(&self, id: &str) -> bool {
        self.0.get(id).is_some_and(|r| match &r.kind {
            Kind::Permission(reply) => !matches!(reply, reply::Reply::Idle { .. }),
            Kind::Form(reply) => form::busy(reply),
        })
    }

    pub fn replied(&self, id: &str) -> bool {
        self.0.get(id).is_some_and(|r| matches!(r.kind, Kind::Permission(reply::Reply::Replied)))
    }

    pub fn contains(&self, id: &str) -> bool {
        self.0.contains_key(id)
    }

    pub fn remove(&mut self, id: &str) -> bool {
        self.0.remove(id).is_some()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }
}

pub trait PermissionHost: opencode_kernel::AppFeedback {
    fn permission_sent(&self) -> &Sent;
    fn permission_sent_mut(&mut self) -> &mut Sent;

    fn pending_session(&self, id: &str) -> Option<String>;

    fn pending_directory(&self, _id: &str) -> Option<String> {
        None
    }

    fn permission_asked(&self) -> Option<Pending> {
        None
    }

    fn dock_face(&self) -> Option<String> {
        self.permission_asked().map(|p| p.id().to_owned())
    }

    fn writes_open(&self) -> bool;

    fn answers_permission_at_once(&self) -> bool {
        false
    }

    fn settles_form_at_once(&self) -> bool {
        false
    }

    fn write(&mut self, write: Write) -> bool;

    fn schedule_reply_timeout(&mut self, kind: ReplyTimeoutKind, id: String, attempt: Attempt, delay: Duration);

    fn on_permission_replied(&mut self, id: &str);

    fn forget_request(&mut self, id: &str);

    fn format_wire_error(&self, err: &WireError) -> String {
        err.to_string()
    }
}

pub fn permission_asked(host: &dyn PermissionHost) -> Option<Pending> {
    host.permission_asked()
}

pub fn dock_face(host: &dyn PermissionHost) -> Option<String> {
    host.dock_face()
}

pub fn dock_shown(host: &dyn PermissionHost) -> bool {
    host.dock_face().is_some()
}

pub fn reply_permission(host: &mut dyn PermissionHost, id: &str, decision: &str) {
    let Some(session) = host.pending_session(id) else { return };
    if !host.answers_permission_at_once() && !host.writes_open() {
        host.write(Write::Permission { session, request: id.to_owned(), decision: decision.to_owned() });
        return;
    }
    let r = host
        .permission_sent_mut()
        .0
        .entry(id.to_owned())
        .or_insert(Request { kind: Kind::Permission(reply::Reply::Idle { attempt: Attempt(0) }), owed: 0 });
    let Kind::Permission(state) = &mut r.kind else { return };
    let effects = reply::step(state, reply::Event::Decide { session: &session, decision });
    permission_effects(host, id, effects);
}

pub fn send_form(host: &mut dyn PermissionHost, id: &str, action: Action) {
    let Some(session) = host.pending_session(id) else { return };
    if !host.settles_form_at_once() && !host.writes_open() {
        let directory = (session == "global").then(|| host.pending_directory(id)).flatten();
        host.write(Write::CancelForm { session, form: id.to_owned(), directory });
        return;
    }
    let r = host
        .permission_sent_mut()
        .0
        .entry(id.to_owned())
        .or_insert(Request { kind: Kind::Form(form::Reply::Answering { attempt: Attempt(0) }), owed: 0 });
    let Kind::Form(state) = &mut r.kind else { return };
    let effects = form::step(state, form::Event::Send(action));
    form_effects(host, id, &session, effects);
}

pub fn reply_timed_out(host: &mut dyn PermissionHost, kind: ReplyTimeoutKind, id: &str, attempt: Attempt) {
    match kind {
        ReplyTimeoutKind::Permission => permission_step(host, id, reply::Event::TimedOut { attempt }),
        ReplyTimeoutKind::Form => form_step(host, id, form::Event::TimedOut { attempt }),
    }
}

pub fn reply_answered(host: &mut dyn PermissionHost, id: &str, result: Result<(), &str>) {
    if !host.permission_sent().contains(id) {
        return;
    }
    let pending_step = {
        let Some(r) = host.permission_sent_mut().0.get_mut(id) else { return };
        if r.owed > 0 {
            r.owed -= 1;
            return;
        }
        match &r.kind {
            Kind::Permission(reply::Reply::Responding { attempt, .. }) => Some((ReplyTimeoutKind::Permission, *attempt)),
            Kind::Form(form::Reply::Sending { attempt, .. }) => Some((ReplyTimeoutKind::Form, *attempt)),
            _ => None,
        }
    };
    match pending_step {
        Some((ReplyTimeoutKind::Permission, attempt)) => {
            let event = match result {
                Ok(()) => reply::Event::Succeeded { attempt },
                Err(error) => reply::Event::Failed { attempt, error },
            };
            permission_step(host, id, event);
        }
        Some((ReplyTimeoutKind::Form, attempt)) => {
            let event = match result {
                Ok(()) => form::Event::Succeeded { attempt },
                Err(error) => form::Event::Failed { attempt, error },
            };
            form_step(host, id, event);
        }
        None => {}
    }
}

fn is_permission_not_found(e: &WireError) -> bool {
    match &e.kind {
        WireKind::Status { tag: Some(tag), .. } => tag == "PermissionNotFoundError",
        WireKind::Status { status: 404, tag: None, .. } => true,
        _ => false,
    }
}

fn is_form_already_gone(e: &WireError) -> bool {
    match &e.kind {
        WireKind::Status { tag: Some(tag), .. } => {
            matches!(tag.as_str(), "FormNotFoundError" | "FormAlreadySettledError")
        }
        WireKind::Status { status: 404, tag: None, .. } => true,
        _ => false,
    }
}

pub fn failed_request_id(e: &WireError) -> Option<&str> {
    let path = e.path.split('?').next().unwrap_or(e.path.as_str());
    match e.method {
        "POST" => path
            .strip_prefix("/api/session/")
            .and_then(|r| r.strip_suffix("/reply"))
            .and_then(|r| r.split_once("/permission/").or_else(|| r.split_once("/form/"))),
        "DELETE" => path.strip_prefix("/api/session/").and_then(|r| r.split_once("/form/")),
        _ => None,
    }
    .map(|(_, id)| id)
}

pub fn failed(host: &mut dyn PermissionHost, e: &WireError) -> bool {
    let Some(id) = failed_request_id(e).map(str::to_owned) else {
        return false;
    };
    let path = e.path.split('?').next().unwrap_or(e.path.as_str());
    let is_permission = path.contains("/permission/");
    if (is_permission && is_permission_not_found(e)) || (!is_permission && is_form_already_gone(e)) {
        if host.permission_sent().contains(&id) {
            reply_answered(host, &id, Ok(()));
            if !is_permission {
                host.forget_request(&id);
            }
        } else {
            host.forget_request(&id);
        }
        return true;
    }
    if !host.permission_sent().contains(&id) {
        return false;
    }
    let why = host.format_wire_error(e);
    reply_answered(host, &id, Err(&why));
    true
}

pub fn scene_permission_ask(session_id: &str) -> Value {
    json!({
        "id": "per_scene_bash",
        "sessionID": session_id,
        "action": "bash",
        "resources": ["bun test test/net/backoff.test.ts"],
        "save": ["bun test test/net/backoff.test.ts"],
    })
}

fn permission_step(host: &mut dyn PermissionHost, id: &str, event: reply::Event<'_>) {
    let Some(Request { kind: Kind::Permission(state), .. }) = host.permission_sent_mut().0.get_mut(id) else {
        return;
    };
    let effects = reply::step(state, event);
    permission_effects(host, id, effects);
}

fn permission_effects(host: &mut dyn PermissionHost, id: &str, effects: Effects<reply::Effect>) {
    for effect in effects {
        match effect {
            reply::Effect::Send { attempt, session, decision } => {
                if host.answers_permission_at_once() {
                    permission_step(host, id, reply::Event::Succeeded { attempt });
                    continue;
                }
                if !host.write(Write::Permission { session, request: id.to_owned(), decision }) {
                    permission_step(host, id, reply::Event::Failed { attempt, error: opencode_i18n::t!("rune.send.disconnected") });
                    continue;
                }
                host.schedule_reply_timeout(ReplyTimeoutKind::Permission, id.to_owned(), attempt, Duration::from_secs_f64(reply::TIMEOUT_S));
            }
            reply::Effect::Abort => {
                if let Some(r) = host.permission_sent_mut().0.get_mut(id) {
                    r.owed += 1;
                }
            }
            reply::Effect::ToastFailed(error) => {
                host.toast_fail(opencode_i18n::t!("common.requestFailed").to_owned(), error.unwrap_or_default());
            }
        }
    }
    if host.permission_sent().replied(id) {
        host.on_permission_replied(id);
    }
}

fn form_step(host: &mut dyn PermissionHost, id: &str, event: form::Event<'_>) {
    let Some(Request { kind: Kind::Form(state), .. }) = host.permission_sent_mut().0.get_mut(id) else {
        return;
    };
    let effects = form::step(state, event);
    let session = host.pending_session(id).unwrap_or_default();
    form_effects(host, id, &session, effects);
}

fn form_effects(host: &mut dyn PermissionHost, id: &str, session: &str, effects: Effects<form::Effect>) {
    for effect in effects {
        match effect {
            form::Effect::Send { attempt, action } => {
                if host.settles_form_at_once() {
                    host.forget_request(id);
                    return;
                }
                let directory = (session == "global").then(|| host.pending_directory(id)).flatten();
                let w = match action {
                    Action::Reply(answer) => Write::Form { session: session.to_owned(), form: id.to_owned(), answer, directory },
                    Action::Dismiss => Write::CancelForm { session: session.to_owned(), form: id.to_owned(), directory },
                };
                if !host.write(w) {
                    form_step(host, id, form::Event::Failed { attempt, error: opencode_i18n::t!("rune.send.disconnected") });
                    continue;
                }
                host.schedule_reply_timeout(ReplyTimeoutKind::Form, id.to_owned(), attempt, Duration::from_secs_f64(form::TIMEOUT_S));
            }
            form::Effect::Abort => {
                if let Some(r) = host.permission_sent_mut().0.get_mut(id) {
                    r.owed += 1;
                }
            }
            form::Effect::ToastFailed(error) => {
                host.toast_fail(opencode_i18n::t!("common.requestFailed").to_owned(), error.unwrap_or_default());
            }
        }
    }
}