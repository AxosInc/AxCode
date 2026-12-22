
use std::sync::OnceLock;

use rune::{Anim, Curve, Easing, Key, KeyEvent, LiveRegion, Tx};
use rune_kit::{ToastEffect, ToastEvent, ToastPage, ToastStackState};

use super::{DURATION, Entry, FailureNotice, MOVE, STACK, Shown, ToastAction, ToastHost};

const PULSE_SECS: f32 = 0.16;
const PULSE_PEAK: f32 = 1.025;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Pulse {
    #[default]
    Still,
    Rising { id: u64, until: f64 },
    Falling { id: u64, until: f64 },
}

pub(super) enum PulseEvent {
    Start { id: u64, now: f64 },
    Tick { now: f64 },
}

impl Pulse {
    pub(super) fn step(&mut self, event: PulseEvent) -> Option<f64> {
        let (rise, fall) = pulse_phases();
        *self = match (*self, event) {
            (_, PulseEvent::Start { id, now }) => Pulse::Rising { id, until: now + f64::from(rise) },
            (Pulse::Rising { id, until }, PulseEvent::Tick { now }) if now + 1e-3 >= until => {
                Pulse::Falling { id, until: until + f64::from(fall) }
            }
            (Pulse::Falling { until, .. }, PulseEvent::Tick { now }) if now + 1e-3 >= until => Pulse::Still,
            (pulse, PulseEvent::Tick { .. }) => pulse,
        };
        self.due()
    }

    pub(super) fn due(&self) -> Option<f64> {
        match *self {
            Pulse::Still => None,
            Pulse::Rising { until, .. } | Pulse::Falling { until, .. } => Some(until),
        }
    }

    pub(super) fn of(&self, id: u64) -> Option<(f32, Anim)> {
        let (rise, fall) = pulse_phases();
        match *self {
            Pulse::Rising { id: at, .. } if at == id => {
                Some((PULSE_PEAK, Anim::new(Curve::tween(rise, pulse_easing(true)))))
            }
            Pulse::Falling { id: at, .. } if at == id => {
                Some((1.0, Anim::new(Curve::tween(fall, pulse_easing(false)))))
            }
            _ => None,
        }
    }
}

fn pulse_phases() -> (f32, f32) {
    static SPLIT: OnceLock<f32> = OnceLock::new();
    let half = *SPLIT.get_or_init(|| {
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        for _ in 0..40 {
            let mid = (lo + hi) / 2.0;
            if Easing::EASE_OUT.eval(mid) < 0.5 { lo = mid } else { hi = mid }
        }
        (lo + hi) / 2.0
    });
    (PULSE_SECS * half, PULSE_SECS * (1.0 - half))
}

fn pulse_easing(rising: bool) -> Easing {
    static STOPS: OnceLock<[&'static [[f32; 2]]; 2]> = OnceLock::new();
    let stops = STOPS.get_or_init(|| {
        let (rise, _) = pulse_phases();
        let split = rise / PULSE_SECS;
        let phase = |from: f32, to: f32| -> &'static [[f32; 2]] {
            let points: Vec<[f32; 2]> = (0..=32)
                .map(|i| {
                    let x = i as f32 / 32.0;
                    let p = Easing::EASE_OUT.eval(from + (to - from) * x);
                    let start = Easing::EASE_OUT.eval(from);
                    let end = Easing::EASE_OUT.eval(to);
                    [x, (p - start) / (end - start)]
                })
                .collect();
            Box::leak(points.into_boxed_slice())
        };
        [phase(0.0, split), phase(split, 1.0)]
    });
    Easing::Piecewise(if rising { stops[0] } else { stops[1] })
}

pub(super) fn step<S: ToastHost>(s: &mut S, event: ToastEvent<Shown<S::CustomAction>>, mut tx: Option<&mut Tx>) {
    let effects = s.toast_mut().stack.step(event);
    for effect in effects {
        let wake = match effect {
            ToastEffect::WakeAt(due) => Some(due),
            ToastEffect::Pulse(id) if !s.reduced_motion() => {
                let now = s.clock();
                s.toast_mut().pulse.step(PulseEvent::Start { id, now })
            }
            ToastEffect::Closed(id) => {
                s.on_closed(id);
                None
            }
            ToastEffect::Pulse(_) => None,
        };
        if let (Some(due), Some(tx)) = (wake, tx.as_deref_mut()) {
            tx.wake_at(due);
        }
    }
}

pub fn show<S: ToastHost>(s: &mut S, entry: Entry<S::CustomAction>, secs: Option<f64>) -> u64 {
    let action = entry.action.as_ref().map(|a| match a {
        ToastAction::Reveal(label, _) => label.clone(),
        ToastAction::CopyDetails(_) => "details".to_owned(),
        ToastAction::Custom(c) => s.custom_action_meta(c).dedup,
    });
    let buttons: Vec<(&str, &str, bool)> = entry.buttons.iter().map(|b| (b.key.unwrap_or(""), b.label.as_str(), b.secondary)).collect();
    let parts = [entry.description.as_deref(), entry.quote.as_deref(), entry.next.as_deref()].map(|p| p.unwrap_or(""));
    let key = format!("{}\u{1f}{}\u{1f}{secs:?}\u{1f}{action:?}\u{1f}{buttons:?}", entry.title, parts.join("\u{1f}"));
    let now = s.clock();
    let words = std::iter::once(entry.title.as_str())
        .chain(parts)
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .fold(String::new(), |out, w| match out.chars().last() {
            None => w.to_owned(),
            Some('.' | ':' | '!' | '?') => format!("{out} {w}"),
            Some(_) => format!("{out}. {w}"),
        });
    s.announce(words, LiveRegion::Polite);
    step(s, ToastEvent::Shown { key, options: Shown::Status(Box::new(entry)), secs, now }, None);
    let Some(front) = s.toast().stack.front().map(|f| f.id) else { return 0 };
    if let Some(e) = s.toast_mut().current_mut() {
        e.id = front;
    }
    front
}

pub fn say<S: ToastHost>(s: &mut S, title: impl Into<String>, description: impl Into<String>) {
    let (title, description) = noted(s, title.into(), description.into());
    show(s, Entry::new(title, description, false), Some(DURATION));
}

pub fn succeed<S: ToastHost>(s: &mut S, title: impl Into<String>, description: impl Into<String>) {
    let (title, description) = noted(s, title.into(), description.into());
    let e = Entry { icon: Some(&rune_theme_opencode::icons::CIRCLE_CHECK), ..Entry::new(title, description, false) };
    show(s, e, Some(DURATION));
}

pub fn from_server<S: ToastHost>(s: &mut S, e: String) {
    if e == "Configuration reloaded" {
        s.set_status(String::new());
        return succeed(s, opencode_i18n::t!("command.config.reload.done"), String::new());
    }
    s.set_status(e);
}

pub fn fail_details<S: ToastHost>(s: &mut S, notice: FailureNotice<'_>) -> u64 {
    let (title, _) = noted(s, notice.what.to_owned(), notice.status_summary.to_owned());
    let cut = |t: &str| t.trim().chars().take(240).collect::<String>();
    let entry = Entry {
        quote: notice.quote.map(cut),
        next: notice.next.map(cut),
        action: Some(ToastAction::CopyDetails(notice.details.to_owned())),
        ..Entry::new(title, Some(cut(notice.why)), true)
    };
    let id = show(s, entry, None);
    s.announce_urgent();
    id
}

pub fn write_title(method: &str, path: &str) -> &'static str {
    let path = path.split('?').next().unwrap_or(path);
    let last = path.rsplit('/').next().unwrap_or("");
    let session_only = path.strip_prefix("/api/session/").is_some_and(|rest| !rest.contains('/'));
    match (method, last) {
        ("POST", "prompt" | "agent" | "model") => opencode_i18n::t!("prompt.toast.promptSendFailed.title"),
        ("POST", "command") => opencode_i18n::t!("prompt.toast.commandSendFailed.title"),
        ("POST", "shell") => opencode_i18n::t!("prompt.toast.shellSendFailed.title"),
        ("POST", "session") => opencode_i18n::t!("prompt.toast.sessionCreateFailed.title"),
        ("POST", "reload") => opencode_i18n::t!("command.config.reload.failed"),
        ("PATCH", _) if session_only => opencode_i18n::t!("rune.toast.renameFailed"),
        ("DELETE", _) if session_only => opencode_i18n::t!("session.delete.failed.title"),
        _ => opencode_i18n::t!("common.requestFailed"),
    }
}

pub fn plain(e: &str) -> String {
    let e = e.trim();
    let e = match e.rfind(" (os error ") {
        Some(i) if e.ends_with(')') => &e[..i],
        _ => e,
    };
    opencode_kit::plain_error::plain_error(e)
}

pub fn waiting<S: ToastHost>(s: &mut S, title: &str) -> u64 {
    let (title, description) = noted(s, title.to_owned(), String::new());
    show(s, Entry::new(title, description, true), None)
}

pub fn fail<S: ToastHost>(s: &mut S, title: impl Into<String>, description: impl Into<String>) {
    let (title, description) = noted(s, title.into(), description.into());
    show(s, Entry::new(title, description, true), None);
    s.announce_urgent();
}

pub fn noted<S: ToastHost>(s: &mut S, title: String, desc: String) -> (String, Option<String>) {
    let trimmed = desc.trim();
    s.set_status(if trimmed.is_empty() { title.clone() } else { format!("{title}: {trimmed}") });
    let description = (!trimmed.is_empty()).then(|| trimmed.chars().take(240).collect());
    (title, description)
}

pub fn uploads_shown<S: ToastHost>(s: &mut S) {
    if s.toast().stack.entries().iter().any(|e| matches!(e.options, Shown::Uploads)) {
        return;
    }
    let now = s.clock();
    step(s, ToastEvent::Shown { key: "\u{1}uploads".into(), options: Shown::Uploads, secs: None, now }, None);
}

pub fn dismiss<S: ToastHost>(s: &mut S) -> bool {
    let Some(id) = s.toast().current().map(|e| e.id) else { return false };
    let now = s.clock();
    step(s, ToastEvent::Dismissed { id: Some(id), now }, None);
    true
}

pub fn dismiss_id<S: ToastHost>(s: &mut S, id: u64) {
    if s.toast().stack.entries().iter().any(|e| e.id == id) {
        let now = s.clock();
        step(s, ToastEvent::Dismissed { id: Some(id), now }, None);
    }
}

pub fn poll<S: ToastHost>(s: &mut S, now: f64, tx: &mut Tx) -> bool {
    let pulsed = match s.toast().pulse.due() {
        Some(due) if now + 1e-3 >= due => {
            if let Some(next) = s.toast_mut().pulse.step(PulseEvent::Tick { now }) {
                tx.wake_at(next);
            }
            true
        }
        Some(due) => {
            tx.wake_at(due);
            false
        }
        None => false,
    };
    toast_timers(s, now, tx) || pulsed
}

pub fn visibility<S: ToastHost>(s: &mut S, shown: bool, tx: &mut Tx) {
    let page = if shown { ToastPage::Shown } else { ToastPage::Hidden };
    let now = tx.clock();
    step(s, ToastEvent::Page { page, now }, Some(tx));
}

fn toast_timers<S: ToastHost>(s: &mut S, now: f64, tx: &mut Tx) -> bool {
    if !s.toast().stack.stack().expanded()
        && !s.toast().stack.entries().is_empty()
        && tx.focused().is_some_and(|k| k.starts_with("toast-"))
    {
        step(s, ToastEvent::Hotkey { now }, Some(tx));
        tx.motion_curve(MOVE);
    }
    let uploads = s.toast().stack.entries().iter().find(|e| matches!(e.options, Shown::Uploads)).map(|e| e.id);
    if let Some(id) = uploads.filter(|_| !s.has_uploads()) {
        tx.instant();
        step(s, ToastEvent::Dismissed { id: Some(id), now }, Some(tx));
        return true;
    }
    let Some(due) = s.toast().stack.next_due() else { return false };
    if now + 1e-3 >= due {
        tx.instant();
        step(s, ToastEvent::Tick { now }, Some(tx));
        return true;
    }
    tx.wake_at(due);
    false
}

pub fn hotkey<S: ToastHost>(s: &mut S, ev: &KeyEvent, tx: &mut Tx) {
    let t = |c: char| c.eq_ignore_ascii_case(&'t');
    let on_t = tx.key_base().is_some_and(t)
        || matches!(&ev.key, Key::Command(c) if t(*c))
        || matches!(&ev.key, Key::Text(x) if x.chars().eq(['t']) || x.chars().eq(['T']));
    if !ev.mods.alt || !on_t || s.toast().stack.entries().is_empty() || s.toast().stack.stack().expanded() {
        return;
    }
    let now = s.clock();
    step(s, ToastEvent::Hotkey { now }, Some(tx));
    tx.motion_curve(MOVE);
    s.on_focus_taken();
    tx.focus(STACK, false);
}

pub(super) fn stack_key<S: ToastHost>(s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape && s.toast().stack.stack() == ToastStackState::Expanded {
        let now = tx.clock();
        step(s, ToastEvent::Escape { now }, Some(tx));
        tx.motion_curve(MOVE);
    }
    false
}

pub fn key<S: ToastHost>(s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let plain_esc = ev.key == Key::Escape && !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt && !ev.mods.shift;
    let dismissible = s.toast().current().is_some_and(|e| {
        e.persistent
            && !e.action.as_ref().is_some_and(|a| matches!(a, ToastAction::Custom(c) if s.custom_action_blocks_escape(c)))
    });
    if plain_esc && dismissible {
        tx.instant();
        dismiss(s);
        return true;
    }
    false
}