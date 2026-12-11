
use std::collections::HashMap;

mod fade;
mod heading;
pub use fade::{Fade, Fades};
pub use heading::{STAGGER as HEADING_STAGGER, heading_row, heading_row_with, reasoning_heading};

use rune::color::{hex, srgb_decode, srgb_encode};
use rune::{Color, Easing, El, LoopSpec, TextStyle, el, text};

use crate::TimelineHost;
use crate::run_state::{LiveActivity, SessionRunState};
use crate::knobs::{
    WORKING_BAND, WORKING_DIRECTION, WORKING_INTENSITY, WORKING_PACE, WORKING_PAUSE, WORKING_PERIOD, WORKING_SOFTNESS, WORKING_SPEED, WORKING_UNIT,
    secs,
};
use crate::palette::Pal;
use crate::style::UI;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Handoff {
    #[default]
    Idle,
    Active { session: String, run_key: String, saw_reply: bool },
    Settling { session: String, run_key: String, deadline: f64 },
    Settled { session: String, run_key: String },
}

const SETTLE_CAP: f64 = 0.28;

#[derive(Default)]
pub struct Working {
    since: HashMap<String, f64>,
    label: Option<&'static str>,
    relabeled: Relabel,
    shown: Option<(String, &'static str)>,
    pub fades: Fades,
    hold: Hold,
    handoff: Handoff,
    last_activity: Option<(String, LiveActivity)>,
}

const HOLD: f64 = 0.45;

#[derive(Clone, Debug, Default, PartialEq)]
enum Hold {
    #[default]
    Steady,
    Holding { session: String, words: &'static str, until: f64 },
}

struct HoldSeen<'a> {
    raw: Option<(&'a str, &'static str)>,
    shown: Option<(&'a str, &'static str)>,
    now: f64,
}

fn hold_step(hold: &Hold, seen: HoldSeen) -> (Hold, Option<&'static str>) {
    let working = opencode_i18n::t!("session.timeline.status.working");
    let held = [opencode_i18n::t!("session.timeline.status.waitingShell")];
    match (hold, seen.raw) {
        (_, None) => (Hold::Steady, None),
        (Hold::Holding { session, words, until }, Some((id, now))) if session == id && now == working && seen.now < *until => (hold.clone(), Some(*words)),
        (Hold::Steady, Some((id, now))) if now == working && seen.shown.is_some_and(|(at, was)| at == id && held.contains(&was)) => {
            let words = seen.shown.map_or(working, |(_, was)| was);
            (Hold::Holding { session: id.to_owned(), words, until: seen.now + HOLD }, Some(words))
        }
        (_, Some((_, now))) => (Hold::Steady, Some(now)),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Relabel {
    #[default]
    Steady,
    Finishing { old: &'static str, at: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waiting {
    Approval,
    Answer,
}

pub fn status<S: TimelineHost>(s: &S, session: &str, run: SessionRunState) -> &'static str {
    if !run.is_running() {
        return words_of(s, run);
    }
    match &s.working_state().hold {
        Hold::Holding { session: at, words, .. } if at == session => words,
        _ => words_of(s, run),
    }
}

fn words_of<S: TimelineHost>(s: &S, run: SessionRunState) -> &'static str {
    match run.activity() {
        Some(LiveActivity::Preparing(words)) => words,
        activity => s.working_state().label.unwrap_or_else(|| activity.map_or(opencode_i18n::t!("session.timeline.status.working"), LiveActivity::words)),
    }
}

pub fn thinking<S: TimelineHost>(s: &S, session: &str) -> bool {
    let detail = s.timeline_detail();
    if detail.placement(crate::detail::Category::Thinking) == crate::detail::Placement::Hidden {
        return false;
    }
    let revert = s.session_revert(session);
    s.with_transcript(session, |t| crate::turns::ends_in_thought(&t.messages[..t.visible_len(revert)])) == Some(true)
}

pub fn live_thought_heading<S: TimelineHost>(s: &S, session: &str) -> Option<(String, String)> {
    let detail = s.timeline_detail();
    if detail.placement(crate::detail::Category::Thinking) != crate::detail::Placement::Grouped {
        return None;
    }
    let revert = s.session_revert(session);
    s.with_transcript(session, |t| {
        let vis = &t.messages[..t.visible_len(revert)];
        for m in vis.iter().rev() {
            match m {
                opencode_kit::model::Message::Assistant(a) => {
                    for part in a.parts.iter().rev() {
                        if let opencode_kit::model::Part::Reasoning { text, .. } = part
                            && let Some(h) = reasoning_heading(text)
                        {
                            return Some((format!("status-thought-{session}"), h));
                        }
                        if matches!(part, opencode_kit::model::Part::Text { text } if !text.trim().is_empty()) {
                            return None;
                        }
                    }
                }
                opencode_kit::model::Message::Notice(n) if n.kind == opencode_kit::model::NoticeKind::Idle => continue,
                _ => return None,
            }
        }
        None
    })
    .flatten()
}

impl Working {
    pub fn label(&self) -> &'static str {
        self.label.unwrap_or(opencode_i18n::t!("session.timeline.status.working"))
    }
    pub fn since(&self, session: &str) -> Option<f64> {
        self.since.get(session).copied()
    }
    pub fn relabel(&mut self, label: &'static str, now: f64) {
        if self.relabeled == Relabel::Steady {
            self.relabeled = Relabel::Finishing { old: self.label(), at: now };
        }
        self.label = Some(label);
    }
    pub fn is_settling(&self, session: &str, run_key: &str) -> bool {
        matches!(&self.handoff, Handoff::Settling { session: s, run_key: r, .. } if s == session && r == run_key)
    }
    pub fn settling_activity(&self, session: &str) -> Option<LiveActivity> {
        self.last_activity.as_ref().and_then(|(s, a)| (s == session).then_some(*a))
    }
}

pub fn on_growth_settled<S: TimelineHost>(s: &mut S, tx: &mut rune::Tx) {
    let should_release = matches!(s.working_state().handoff, Handoff::Settling { .. });
    if !should_release {
        return;
    }
    let w = s.working_state_mut();
    if let Handoff::Settling { session, run_key, .. } = std::mem::take(&mut w.handoff) {
        w.handoff = Handoff::Settled { session, run_key };
        tx.wake_after(std::time::Duration::from_secs_f64(f64::from(fade::FADE_OUT)));
    }
}

fn active_turn_info<S: TimelineHost>(s: &S, session: &str) -> Option<(String, Option<String>, bool)> {
    let revert = s.session_revert(session);
    s.with_transcript(session, |t| {
        let vis = &t.messages[..t.visible_len(revert)];
        let last_user = vis.iter().rposition(|m| matches!(m, opencode_kit::model::Message::User { .. }))?;
        let idle = vis[..last_user]
            .iter()
            .rposition(|m| matches!(m, opencode_kit::model::Message::Notice(n) if n.kind == opencode_kit::model::NoticeKind::Idle))
            .map_or(0, |i| i + 1);
        let run_start = (idle..=last_user).find(|&i| matches!(vis[i], opencode_kit::model::Message::User { .. })).unwrap_or(last_user);
        let run_key = vis[run_start].id().to_owned();
        let reply_id = vis[last_user + 1..].iter().rev().find_map(|m| match m {
            opencode_kit::model::Message::Assistant(a)
                if a.parts.iter().any(|p| matches!(p, opencode_kit::model::Part::Text { text } if !text.trim().is_empty())) =>
            {
                Some(a.id.clone())
            }
            _ => None,
        });
        let has_prose = reply_id.is_some();
        Some((run_key, reply_id, has_prose))
    })
    .flatten()
}

pub fn sync<S: TimelineHost>(s: &mut S, tx: &mut rune::Tx) -> bool {
    let clock = s.clock();
    let active_sid = s.active_session_id().map(str::to_owned);
    let turn_info = active_sid.as_deref().and_then(|id| active_turn_info(s, id));
    let active_live = active_sid.as_deref().is_some_and(|id| s.is_session_live(id));
    let active_draining = active_sid.as_deref().zip(turn_info.as_ref().and_then(|(_, r, _)| r.as_deref()))
        .is_some_and(|(id, mid)| s.line_hold().is_draining(id, mid));
    let active_has_prose = turn_info.as_ref().is_some_and(|(_, _, p)| *p);
    let raw = s.active_session_id().filter(|id| s.is_session_live(id)).map(|id| {
        let run = s.run_state(id);
        (id, words_of(s, run))
    });
    let w = s.working_state();
    let (mut hold, mut held) = hold_step(&w.hold, HoldSeen { raw, shown: w.shown.as_ref().map(|(id, x)| (id.as_str(), *x)), now: clock });
    if active_has_prose && matches!(hold, Hold::Holding { .. }) && raw.is_some_and(|(_, w)| w == opencode_i18n::t!("session.timeline.status.working")) {
        hold = Hold::Steady;
        held = raw.map(|(_, w)| w);
    }
    let next_handoff = match (&w.handoff, active_sid.as_deref(), turn_info.as_ref()) {
        (_, Some(sid), Some((rk, _, has_prose))) if active_live || active_draining => {
            Handoff::Active { session: sid.to_owned(), run_key: rk.clone(), saw_reply: *has_prose }
        }
        (Handoff::Active { session, run_key, saw_reply }, Some(sid), Some((rk, _, has_prose)))
            if session == sid && run_key == rk =>
        {
            let pinned = s.ends().at_end(sid);
            let stopped = s.is_session_stopped(sid);
            let reduced = s.reduced_motion();
            if (*saw_reply || *has_prose) && pinned && !stopped && !reduced {
                Handoff::Settling { session: sid.to_owned(), run_key: rk.clone(), deadline: clock + SETTLE_CAP }
            } else {
                Handoff::Settled { session: sid.to_owned(), run_key: rk.clone() }
            }
        }
        (Handoff::Settling { session, run_key, deadline }, Some(sid), Some((rk, _, _)))
            if session == sid && run_key == rk =>
        {
            if clock >= *deadline || !s.ends().at_end(sid) || s.is_session_stopped(sid) || s.reduced_motion() {
                Handoff::Settled { session: sid.to_owned(), run_key: rk.clone() }
            } else {
                w.handoff.clone()
            }
        }
        (Handoff::Settled { session, run_key }, Some(sid), Some((rk, _, _)))
            if session == sid && run_key == rk =>
        {
            w.handoff.clone()
        }
        _ => Handoff::Idle,
    };
    let words = raw.zip(held).map(|((id, _), words)| (id, words));
    let same_words = w.shown.as_ref().map(|(a, x)| (a.as_str(), *x)) == words;
    let mut quiet = same_words
        && hold == w.hold
        && next_handoff == w.handoff
        && !w.fades.due(clock)
        && pass_end(s, w).is_none_or(|end| clock < end)
        && w.since.keys().all(|id| s.is_session_live(id));
    if quiet {
        s.for_each_tracked_session(|id| quiet &= w.since.contains_key(id) || !s.is_session_live(id));
    }
    if quiet {
        arm(s, clock, tx);
        return false;
    }
    let relabel = match (&w.shown, words) {
        (Some((a, old)), Some((b, new))) if a == b && old != &new && w.relabeled == Relabel::Steady => Some(*old),
        _ => None,
    };
    let shown = words.map(|(id, words)| (id.to_owned(), words));
    let live_activity = active_sid.as_deref().filter(|id| s.is_session_live(id)).and_then(|id| s.run_state(id).activity());
    let mut working = std::mem::take(s.working_state_mut());
    let handoff_changed = working.handoff != next_handoff;
    let words_changed = working.shown != shown;
    let mut changed = words_changed || handoff_changed || working.fades.settle(clock);
    if let (Some(sid), Some(act)) = (active_sid.as_deref(), live_activity) {
        working.last_activity = Some((sid.to_owned(), act));
    } else if matches!(next_handoff, Handoff::Idle | Handoff::Settled { .. }) {
        working.last_activity = None;
    }
    working.shown = shown;
    working.hold = hold;
    working.handoff = next_handoff;
    if handoff_changed
        && let Handoff::Settled { ref session, ref run_key } = working.handoff
        && !s.ends().at_end(session)
    {
        let tk = format!("{session}\u{0}{run_key}");
        working.fades.working.show(&tk, false, clock, true);
        working.fades.footer.show(&tk, active_has_prose, clock, true);
    }
    if let Some(old) = relabel {
        working.relabeled = Relabel::Finishing { old, at: clock };
    }
    let runs = working.since.len();
    working.since.retain(|id, _| s.is_session_live(id));
    changed |= working.since.len() != runs;
    s.for_each_tracked_session(|id| {
        if !working.since.contains_key(id) && s.is_session_live(id) {
            working.since.insert(id.to_owned(), clock);
            changed = true;
        }
    });
    if pass_end(s, &working).is_some_and(|end| clock >= end) {
        if let (Some(id), Some(end)) = (s.active_session_id(), pass_end(s, &working).filter(|end| end.is_finite())) {
            working.since.insert(id.to_owned(), end);
        }
        working.relabeled = Relabel::Steady;
        changed = true;
    }
    *s.working_state_mut() = working;
    if changed {
        tx.wake_after(std::time::Duration::from_secs_f64(f64::from(fade::FADE)));
    }
    arm(s, clock, tx);
    changed
}

fn pass_end<S: TimelineHost>(s: &S, w: &Working) -> Option<f64> {
    let Relabel::Finishing { old, at } = w.relabeled else { return None };
    let Some(since) = s.active_session_id().and_then(|id| w.since.get(id).copied()) else { return Some(f64::NEG_INFINITY) };
    let period = band(s, width(old)).period;
    Some(since + (((at - since) / period).floor() + 1.0) * period)
}

fn arm<S: TimelineHost>(s: &S, clock: f64, tx: &mut rune::Tx) {
    let w = s.working_state();
    let hold = match w.hold {
        Hold::Holding { until, .. } => Some(until),
        Hold::Steady => None,
    };
    let settle = match w.handoff {
        Handoff::Settling { deadline, .. } => Some(deadline),
        _ => None,
    };
    let due = [w.fades.leaving_until(), pass_end(s, w), hold, settle].into_iter().flatten().fold(f64::INFINITY, f64::min);
    if due.is_finite() {
        tx.wake_after(std::time::Duration::from_secs_f64((due - clock).max(0.0)));
    }
}

pub fn row<S: TimelineHost>(s: &S, p: &Pal, session: &str, live: bool, words: &'static str, drum_key: Option<&str>) -> El {
    let reduced = s.reduced_motion();
    let on = live && !reduced;
    let Some(key) = drum_key else {
        return rune::row().w(width(words)).h(LINE).center_y().child(label(s, p, session, on, words));
    };
    opencode_ui::drum::Drum::new(format!("status/{key}"), words, UI, p.muted)
        .reduced(reduced)
        .face(&|w, _is_live| label_str(s, p, session, on, w))
        .build()
}

pub const LANE_PAD: f32 = 12.0;
pub const LANE_TEXT_TOP: f32 = 11.0;
pub const H: f32 = 24.0;
pub const LANE: f32 = LANE_PAD + H;
pub const LINE: f32 = 16.0;
pub const ROW_TOP: f32 = LANE_TEXT_TOP - (H - LINE) / 2.0;

pub const COPY: f32 = 20.0;
pub const COPY_GLYPH: f32 = 14.0;
pub const COPY_AT: (f32, f32) = (-2.0, 8.0);

pub fn width(label: &str) -> f32 {
    rune::text::measure(label, &[], UI, None).0
}

fn label<S: TimelineHost>(s: &S, p: &Pal, session: &str, on: bool, words: &'static str) -> El {
    label_str(s, p, session, on, words)
}

fn label_str<S: TimelineHost>(s: &S, p: &Pal, session: &str, on: bool, words: &str) -> El {
    let (weak, strong) = colors(p);
    let ink = if on { weak } else { p.muted };
    let base = rune::row().key("label").w_full().h(LINE).child(text(words.to_owned()).key("a").font(UI).color(ink));
    if !on || words.is_empty() {
        return base;
    }
    let clock = s.clock();
    let run = Run { since: s.working_state().since.get(session).copied().unwrap_or(clock), now: clock };
    let lit = weak.mix(strong, s.knobs().get(&WORKING_INTENSITY));
    let w = width(words);
    let waiting = words == opencode_i18n::t!("session.timeline.status.waitingShell");
    let mut b = band_for(s, w, if waiting { 190.0 } else { s.knobs().get(&WORKING_SPEED) });
    let relabeled = if s.active_session_id() == Some(session) { s.working_state().relabeled } else { Relabel::Steady };
    if let Relabel::Finishing { old, at } = relabeled {
        let was = band(s, width(old));
        if ((clock - run.since) / was.period).floor() == ((at - run.since) / was.period).floor() {
            b = finish_pass(was, w, ((at - run.since) / was.period).rem_euclid(1.0) as f32);
        }
    }
    base.child(sheen(run, words, UI, lit, b))
}

pub fn shimmer<S: TimelineHost>(s: &S, p: &Pal, words: &str, font: TextStyle, since: f64) -> El {
    let (weak, strong) = colors(p);
    if s.reduced_motion() {
        return rune::row().child(text(words.to_owned()).key("label").font(font).color(p.text));
    }
    let base = text(words.to_owned()).key("label").font(font).color(weak);
    let lit = weak.mix(strong, s.knobs().get(&WORKING_INTENSITY));
    let w = rune::text::measure(words, &[], font, None).0;
    sweep(Run { since, now: s.clock() }, words, font, base, lit, band(s, w))
}

#[derive(Clone, Copy)]
pub struct Run {
    pub since: f64,
    pub now: f64,
}

impl Run {
    pub fn delay(self, period: f64) -> f64 {
        let d = (-(self.now - self.since) / period).rem_euclid(1.0) * period;
        if d > period - 1e-6 { 0.0 } else { d }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub width: f32,
    pub soft: f32,
    pub x0: f32,
    pub x1: f32,
    pub period: f64,
}

pub fn band<S: TimelineHost>(s: &S, w: f32) -> Band {
    band_for(s, w, s.knobs().get(&WORKING_SPEED))
}

fn band_for<S: TimelineHost>(s: &S, w: f32, speed: f32) -> Band {
    let k = s.knobs();
    let width = (if k.get(&WORKING_UNIT) > 0.5 { w * k.get(&WORKING_BAND) / 100.0 } else { k.get(&WORKING_BAND) }).max(4.0);
    let span = w + width;
    let pass = if k.get(&WORKING_PACE) > 0.5 { f64::from(span / speed.max(20.0)) } else { secs(k, &WORKING_PERIOD) };
    let period = pass + secs(k, &WORKING_PAUSE);
    let soft = k.get(&WORKING_SOFTNESS) * width / 2.0;
    let x0 = -width;
    let x1 = x0 + span * (period / pass) as f32;
    let (x0, x1) = if k.get(&WORKING_DIRECTION) > 0.5 { (w - x0 - width, w - x1 - width) } else { (x0, x1) };
    Band { width, soft, x0, x1, period }
}

fn finish_pass(was: Band, w: f32, at: f32) -> Band {
    let here = was.x0 + at * (was.x1 - was.x0);
    let speed = was.x1 - was.x0;
    let left = (1.0 - at).max(1e-3);
    let slope = if speed >= 0.0 { speed.max((w - here) / left) } else { speed.min((-was.width - here) / left) };
    Band { x0: here - at * slope, x1: here + (1.0 - at) * slope, ..was }
}

fn sweep(run: Run, words: &str, font: TextStyle, base: El, lit: Color, b: Band) -> El {
    rune::row().child(base).child(sheen(run, words, font, lit, b))
}

fn sheen(run: Run, words: &str, font: TextStyle, lit: Color, b: Band) -> El {
    let w = b.width;
    let delay = run.delay(b.period);
    let spec = |a: f32, c: f32| LoopSpec { delay, ..LoopSpec::slide(b.period, [a, 0.0], [c, 0.0]).easing(Easing::LINEAR) };
    let copy = el().key("lit").absolute(0.0, 0.0).w(w).h_full().looping(spec(-b.x0 / w, -b.x1 / w))
        .child(text(words.to_owned()).font(font).color(lit).absolute(0.0, 0.0));
    el().key("sheen").absolute(0.0, 0.0).w(w).h_full().clip_fade(b.soft, 0.0, b.soft, 0.0).looping(spec(b.x0 / w, b.x1 / w)).child(copy)
}

pub fn colors(p: &Pal) -> (Color, Color) {
    if p.theme > 0 {
        return (p.muted, p.text);
    }
    if !p.dark {
        return (hex("#8f8f8f").unwrap_or(p.muted), hex("#171717").unwrap_or(p.text));
    }
    let bg = p.bg_base;
    let over = |a: f32| {
        let c = |b: f32| srgb_decode(srgb_encode(b) + (1.0 - srgb_encode(b)) * a);
        Color { r: c(bg.r), g: c(bg.g), b: c(bg.b), a: 1.0 }
    };
    (over(0.422), over(0.936))
}