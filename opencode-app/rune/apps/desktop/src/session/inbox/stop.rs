
use std::collections::HashMap;

use opencode_kit::client::{Ticket, TicketKind, Write};
use opencode_kit::model::Message;
use rune::machine::{Attempt, Effects, Seq};
use serde_json::json;

use crate::{App, Route, Source};

pub const CONFIRM_SECS: f64 = 5.0;
pub const FIXTURE_SECS: f64 = 1.2;
const ON_THE_WAY_SECS: f64 = 0.3;

#[derive(Default)]
pub struct Stops {
    by: HashMap<String, Stop>,
    seq: Seq,
    pub(crate) active_sync: crate::reconnect::ActiveSync,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stop {
    Asked { at: i64, attempt: Attempt },
    Confirmed,
}

enum Event {
    Pressed { now: i64 },
    Confirmed,
    Failed { attempt: Attempt },
    Due { now: i64 },
    Forgotten,
    Closed,
}

#[derive(Debug, PartialEq)]
enum Effect {
    Interrupt(Attempt),
    Resume { failed: bool },
}

fn step(stop: &mut Option<Stop>, seq: &mut Seq, event: Event) -> Effects<Effect> {
    match (*stop, event) {
        (None, Event::Pressed { now }) => {
            let attempt = seq.next();
            *stop = Some(Stop::Asked { at: now, attempt });
            Effects::one(Effect::Interrupt(attempt))
        }
        (Some(Stop::Asked { .. }), Event::Confirmed) => {
            *stop = Some(Stop::Confirmed);
            Effects::none()
        }
        (Some(Stop::Asked { attempt, .. }), Event::Failed { attempt: a }) if attempt == a => {
            *stop = None;
            Effects::one(Effect::Resume { failed: true })
        }
        (Some(Stop::Asked { at, .. }), Event::Due { now }) if (now - at) as f64 / 1000.0 >= CONFIRM_SECS => {
            *stop = None;
            Effects::one(Effect::Resume { failed: false })
        }
        (Some(_), Event::Forgotten) | (Some(Stop::Confirmed), Event::Closed) => {
            *stop = None;
            Effects::none()
        }
        _ => Effects::none(),
    }
}

impl Stops {
    pub fn has(&self, sid: &str) -> bool {
        self.by.contains_key(sid)
    }

    pub fn pending(&self, sid: &str) -> bool {
        matches!(self.by.get(sid), Some(Stop::Asked { .. }))
    }

    fn step(&mut self, sid: &str, event: Event) -> Effects<Effect> {
        let mut stop = self.by.get(sid).copied();
        let effects = step(&mut stop, &mut self.seq, event);
        match stop {
            Some(stop) => self.by.insert(sid.to_owned(), stop),
            None => self.by.remove(sid),
        };
        effects
    }

    pub fn forget(&mut self, sid: &str) {
        self.step(sid, Event::Forgotten);
    }

    pub fn reconcile(&mut self, active: &[String]) {
        let ended: Vec<String> = self.by.keys().filter(|id| !active.contains(id)).cloned().collect();
        for id in ended {
            self.step(&id, Event::Confirmed);
        }
    }
}

impl App {
    pub fn stop(&mut self) {
        self.stop_tx(&mut rune::Tx::default());
    }

    pub fn stop_tx(&mut self, tx: &mut rune::Tx) {
        let Route::Session { id: sid, .. } = (*self.route).clone() else { return };
        if self.cancel_start(&sid, tx) {
            return;
        }
        if !self.busy(&sid) || self.stops.has(&sid) {
            return;
        }
        let fixture = self.fixture_run.stage.is_some() || matches!(*self.source, Source::Fixture);
        let now = *self.now_ms;
        for effect in self.stops.step(&sid, Event::Pressed { now }) {
            let Effect::Interrupt(attempt) = effect else { continue };
            let asked = if fixture {
                self.fixture_interrupt(&sid);
                true
            } else {
                let ticket = Ticket { kind: TicketKind::Stop, session: sid.clone(), attempt: attempt.0 };
                self.write(Write::Tracked { ticket, write: Box::new(Write::Interrupt(sid.clone())) })
            };
            if asked {
                self.running.remove(&sid);
                self.tail_moves(&sid);
                crate::rewind::take_back::stopped(self, &sid);
            } else {
                self.stops.step(&sid, Event::Forgotten);
            }
        }
        if fixture {
            self.wake_at_playback();
        }
    }

    fn fixture_interrupt(&mut self, sid: &str) {
        let on_the_way = *self.clock + ON_THE_WAY_SECS;
        self.fixture_run.playback.retain(|(at, _, d)| *at <= on_the_way || d["sessionID"].as_str() != Some(sid));
        let at = *self.clock + FIXTURE_SECS;
        let open = self.transcripts.get(sid).and_then(|t| match t.messages.last() {
            Some(Message::Assistant(a)) if a.completed.is_none() => Some(a.id.clone()),
            _ => None,
        });
        if let Some(step) = open {
            let error = json!({ "type": "aborted", "message": "Step interrupted" });
            self.schedule(at, "session.step.failed", json!({ "sessionID": sid, "assistantMessageID": step, "error": error }));
        }
        self.schedule(at, "session.execution.interrupted", json!({ "sessionID": sid, "reason": "user" }));
    }

    pub fn stopping(&self, id: &str) -> bool {
        self.stops.pending(id)
    }
}

pub fn escape_stops(s: &App) -> bool {
    let Route::Session { id, .. } = &*s.route else { return false };
    if s.dock_shown() {
        return false;
    }
    if !session_view::composer::is_stop_shortcut(&rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() }) {
        return false;
    }
    (s.composer.focused && (s.busy(id) || s.stopping(id))) || s.queue.starts.has(id)
}

pub fn key(s: &mut App, ev: &rune::KeyEvent, tx: &mut rune::Tx) -> bool {
    let Route::Session { id, .. } = (*s.route).clone() else { return false };
    if s.dock_shown() || !session_view::composer::is_stop_shortcut_tx(ev, tx) {
        return false;
    }
    if s.queue.starts.has(&id) {
        press(s, tx);
        return true;
    }
    if !s.composer.focused {
        return false;
    }
    if s.busy(&id) {
        press(s, tx);
        return true;
    }
    s.stopping(&id)
}

pub fn press(s: &mut App, tx: &mut rune::Tx) {
    s.stop_tx(tx);
}

pub fn confirmed(s: &mut App, sid: &str) {
    s.stops.step(sid, Event::Confirmed);
}

pub fn failed(s: &mut App, sid: &str, attempt: u32, e: &opencode_kit::wire_error::WireError) {
    for effect in s.stops.step(sid, Event::Failed { attempt: Attempt(attempt) }) {
        if effect == (Effect::Resume { failed: true }) {
            s.running.insert(sid.to_owned());
            s.tail_moves(sid);
            crate::rewind::take_back::forget(s, sid);
            crate::windows::peer::touch(s);
            crate::status_toast::failed_wire(s, opencode_i18n::t!("rune.stop.failed"), e);
        }
    }
}

pub fn poll(s: &mut App, _clock: f64, tx: &mut rune::Tx) -> bool {
    if s.stops.by.is_empty() {
        return false;
    }
    let now = *s.now_ms;
    let ids: Vec<String> = s.stops.by.keys().cloned().collect();
    let mut late = false;
    for sid in ids {
        for effect in s.stops.step(&sid, Event::Due { now }) {
            if effect == (Effect::Resume { failed: false }) {
                late = true;
                s.running.insert(sid.clone());
                s.tail_moves(&sid);
                let why = if crate::reconnect::down(s) { opencode_i18n::t!("rune.stop.unreachable") } else { opencode_i18n::t!("rune.stop.unconfirmed") };
                crate::status_toast::fail(s, why, "");
            }
        }
        if !s.transcripts.get(&sid).is_some_and(|t| t.busy()) {
            s.stops.step(&sid, Event::Closed);
        }
    }
    if late {
        crate::reconnect::request_active(s, false);
        crate::windows::peer::touch(s);
    }
    let left = |st: &Stop| match *st { Stop::Asked { at, .. } => Some((at - now) as f64 / 1000.0 + CONFIRM_SECS), Stop::Confirmed => None };
    if let Some(next) = s.stops.by.values().filter_map(left).reduce(f64::min) {
        tx.wake_after(std::time::Duration::from_secs_f64(next.max(0.0)));
    }
    late
}
