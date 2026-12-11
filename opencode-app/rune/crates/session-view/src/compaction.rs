
use std::f32::consts::FRAC_PI_2;
use std::sync::OnceLock;

use opencode_kit::model::{Compaction, CompactionStatus, Tokens};
use rune::{AnimExt, Color, Curve, Cursor, Cycle, Easing, Effect, El, LoopSpec, Spring, SpringPair, Transition, Tx, col, el, row, text};

use rune_knobs::{Group, Knob};
use unicode_segmentation::UnicodeSegmentation;

use crate::TimelineHost;
use crate::focus::FocusExt;
use crate::palette::Pal;
use crate::style::{BUBBLE, UI, markdown_tinted, readable};

const CYCLE: f32 = 3.2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    Quiet,
    Start,
    End,
    Error,
}

impl Piece {
    pub fn key(self, id: &str) -> String {
        let name = match self {
            Piece::Quiet => "quiet",
            Piece::Start => "start",
            Piece::End => "end",
            Piece::Error => "error",
        };
        format!("cmp-{id}-{name}")
    }
}

pub fn quiet(c: &Compaction) -> bool {
    c.status != CompactionStatus::Failed
}

pub fn pieces(c: &Compaction) -> Vec<Piece> {
    if quiet(c) {
        return vec![Piece::Quiet];
    }
    let mut v = vec![Piece::End];
    if error(c).is_some() {
        v.push(Piece::Error);
    }
    v
}

pub fn is_divider(piece: Piece) -> bool {
    piece != Piece::Error
}

pub fn view<S: TimelineHost>(s: &S, p: &Pal, c: &Compaction, piece: Piece, run: Run) -> El {
    match piece {
        Piece::Quiet => quiet_view(s, p, c, run),
        Piece::Start => divider(s, p, opencode_i18n::t!("ui.messagePart.compaction.started"), run),
        Piece::End => {
            let label = [outcome(c).to_owned(), usage(c).unwrap_or_default()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
            divider(s, p, &label, run).key("ended").transition(Transition::none())
        }
        Piece::Error => error_card(p, error(c).unwrap_or_default()),
    }
}

pub fn queued<S: TimelineHost>(s: &S, p: &Pal, run: Run) -> El {
    divider(s, p, opencode_i18n::t!("ui.messagePart.compaction.queued"), run)
}

pub const DIVIDER_GAP: Knob = Knob::new("Divider gap", 16.0, 48.0, 28.0).step(2.0).about("Line to line for stacked dividers");

pub const GROUP: Group = Group::new("Dividers", "dividers", &[DIVIDER_GAP]).under("Timeline");

pub const WORDS: f32 = 16.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Beside {
    #[default]
    Other,
    Spaced,
    Divider,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Run {
    pub above: Beside,
    pub below: Beside,
    pub over: Over,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Over {
    #[default]
    Own,
    Above,
    Waiting,
}

pub fn side<S: TimelineHost>(s: &S, beside: Beside) -> f32 {
    match beside {
        Beside::Other => 16.0,
        Beside::Spaced => 0.0,
        Beside::Divider => (s.knobs().get(&DIVIDER_GAP).max(WORDS) - WORDS) / 2.0,
    }
}

pub fn space<S: TimelineHost>(s: &S, run: Run) -> (f32, f32) {
    (if run.over == Over::Own { side(s, run.above) } else { 0.0 }, side(s, run.below))
}

pub fn divider<S: TimelineHost>(s: &S, p: &Pal, label: &str, run: Run) -> El {
    divider_of(s, p, text(label.to_owned()).key("label").font(UI).color(p.faint).truncate_fade(), run)
}

pub fn divider_of<S: TimelineHost>(s: &S, p: &Pal, words: El, run: Run) -> El {
    let line = |key: &'static str| el().key(key).h(1.0).grow(1.0).min_w(24.0).fill(p.border_muted);
    col().w_full().child(divider_bar(line("start"), words, line("end"), space(s, run)).key("separator"))
}

fn divider_bar(start: El, words: El, end: El, (over, under): (f32, f32)) -> El {
    row().w_full().pt(over).pb(under).gap(12.0).center_y().child(start).child(words).child(end)
}

const RAMP: f32 = 0.7;

fn hairline(p: &Pal, line: El, end: bool) -> El {
    let strong = p.q.border_strong;
    let clear = Color { a: 0.0, ..strong };
    line.linear_gradient(if end { -FRAC_PI_2 } else { FRAC_PI_2 }, [(0.0, clear), (RAMP, strong)])
}

fn summary(c: &Compaction) -> &str {
    if c.status == CompactionStatus::Failed { "" } else { c.summary.trim() }
}

fn error(c: &Compaction) -> Option<&str> {
    let (ty, message) = c.error.as_ref().filter(|_| c.status == CompactionStatus::Failed)?;
    (!matches!(ty.as_str(), "aborted" | "compaction.interrupted") && !message.is_empty()).then_some(message.as_str())
}

pub fn outcome(c: &Compaction) -> &'static str {
    match (c.status, c.error.as_ref().map(|e| e.0.as_str())) {
        (CompactionStatus::Failed, Some("aborted")) => opencode_i18n::t!("ui.messagePart.compaction.cancelled"),
        (CompactionStatus::Failed, Some("compaction.interrupted")) => opencode_i18n::t!("ui.messagePart.compaction.interrupted"),
        (CompactionStatus::Failed, _) => opencode_i18n::t!("ui.messagePart.compaction.failed"),
        (CompactionStatus::Completed, _) if c.native => opencode_i18n::t!("ui.messagePart.providerCompaction"),
        _ => opencode_i18n::t!("ui.messagePart.compaction"),
    }
}

pub fn usage(c: &Compaction) -> Option<String> {
    let t: &Tokens = c.tokens.as_ref().filter(|_| c.status != CompactionStatus::Running)?;
    let input = t.input + t.cache_read + t.cache_write;
    let output = t.output + t.reasoning;
    (input + output > 0).then(|| opencode_i18n::t!("ui.messagePart.compaction.usage", input = compact(input), output = compact(output)))
}

pub fn compact(n: u64) -> String {
    let mut v = n as f64;
    let mut unit = 0;
    const UNITS: [&str; 5] = ["", "K", "M", "B", "T"];
    while unit + 1 < UNITS.len() && (v * 10.0).round() / 10.0 >= 1000.0 {
        v /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        return n.to_string();
    }
    let r = (v * 10.0).round() / 10.0;
    let s = if r.fract() == 0.0 { format!("{r:.0}") } else { format!("{r:.1}") };
    format!("{s}{}", UNITS[unit])
}

fn error_card(p: &Pal, message: &str) -> El {
    let accent = el().key("accent").pin(Some(0.0), Some(8.0), None, Some(8.0)).w(2.0).radius(2.0).fill(p.danger);
    let body = readable(p, text(message.to_owned()).font(BUBBLE).color(p.text).wrap_anywhere().w_full());
    row().key("error-card").w_full().pt(10.0).pb(10.0).pl(10.0).pr(12.0).child(accent).child(body)
}


fn quiet_view<S: TimelineHost>(s: &S, p: &Pal, c: &Compaction, run: Run) -> El {
    let running = c.status == CompactionStatus::Running;
    let start = if running { s.clock() - s.now_ms().saturating_sub(c.created).max(0) as f64 / 1000.0 } else { 0.0 };
    let body = summary(c);
    let expandable = !running && !body.is_empty();
    let key = Piece::Quiet.key(&c.id);
    let open = expandable && s.expanded().contains(&key);
    let shutting = expandable && !open && crate::disclosure::is_shutting(s, &key);
    let lit = running && !s.reduced_motion();
    let words = quiet_label(s, p, running, open, start);
    let (over, under) = space(s, run);
    let mut divider = divider_bar(quiet_line(s, p, lit, start, false), words, quiet_line(s, p, lit, start, true), (over, under))
        .key("divider")
        .label(if running { opencode_i18n::t!("ui.messagePart.compaction.running") } else { opencode_i18n::t!("ui.messagePart.compaction.done") })
        .transition(Transition::none());
    if expandable {
        let id = c.id.clone();
        divider = divider.role("button").expanded(open).radius(4.0).focus_default(p).hover_group_focus().cursor(Cursor::Pointer).on_press_tx(move |s: &mut S, tx: &mut Tx| press(s, tx, &id));
    }
    let mut bar = col().key("bar").w_full().child(divider);
    let mut out = col().w_full();
    if open || shutting {
        let soft = rune::Shadow { y: 10.0, blur: 20.0, color: p.bg_base, ..Default::default() };
        bar = bar.fill(p.bg_base).sticky_top(crate::style::sticky_top()).stuck_shadow(soft);
        if run.over == Over::Above {
            let room = side(s, run.above);
            bar = bar.pt(room);
            out = out.mt(-room);
        }
    }
    let mut out = out.child(bar);
    if open || shutting {
        let summary = col()
            .key("summary")
            .w_full()
            .pt((16.0 - under).max(0.0))
            .pb(8.0)
            .transition(Transition::none())
            .child(markdown_tinted::<S>(p, body, 0.0, false, p.muted, crate::genui::width(s)))
            .children(usage(c).map(|u| text(u).key("usage").font(UI).color(p.faint).mt(8.0)));
        let held = col().key("summary-box").w_full().transition(Transition::none());
        out = out.child(if open { held } else { held.h(0.0) }.child(summary));
    }
    out
}

pub fn press<S: TimelineHost>(s: &mut S, tx: &mut Tx, id: &str) {
    let row = Piece::Quiet.key(id);
    crate::disclosure::press_fold(s, tx, &row, &row, &format!("{row}/bar"), 0.0);
}

fn quiet_line<S: TimelineHost>(s: &S, p: &Pal, lit: bool, start: f64, end: bool) -> El {
    let base = el()
        .key("base")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .opacity(if lit { 0.6 } else { 1.0 })
        .opacity_motion(Curve::tween(0.36, Easing::EASE_OUT));
    let base = hairline(p, base, end);
    let mut line = el().key(if end { "end" } else { "start" }).h(1.0).grow(1.0).min_w(0.0).clip_soft(0.0).child(base);
    if lit {
        line = line.child(light(s, p, start, end));
    }
    line
}

const BEAM: f32 = 0.4;
const SLIDE: (f32, f32) = (-1.0, 2.5);
const PEAK: f32 = 0.65;

fn light<S: TimelineHost>(s: &S, p: &Pal, start: f64, end: bool) -> El {
    let peak = Color { a: p.muted.a * 0.55, ..p.muted };
    let clear = Color { a: 0.0, ..p.muted };
    let (from, to) = if end { (-SLIDE.0, -SLIDE.1) } else { SLIDE };
    let slide = LoopSpec { delay: loop_delay(s.clock(), start), ..LoopSpec::slide(f64::from(CYCLE), [from, 0.0], [to, 0.0]).easing(travel()) };
    let beam = el()
        .key("beam")
        .pin((!end).then_some(0.0), Some(0.0), end.then_some(0.0), None)
        .w_frac(BEAM)
        .h_full()
        .linear_gradient(if end { -FRAC_PI_2 } else { FRAC_PI_2 }, [(0.0, clear), (PEAK, peak), (1.0, clear)])
        .looping(slide);
    el().key("light").absolute(0.0, 0.0).w_full().h_full().cycle(cycle(start, light_stops())).transition(fade_out(0.36)).child(beam)
}

fn quiet_label<S: TimelineHost>(s: &S, p: &Pal, running: bool, open: bool, start: f64) -> El {
    let (running_w, done_w) = (opencode_i18n::t!("ui.messagePart.compaction.running"), opencode_i18n::t!("ui.messagePart.compaction.done"));
    let shared = running_w.grapheme_indices(true).zip(done_w.graphemes(true)).take_while(|((_, a), b)| a == b).last().map_or(0, |((at, g), _)| at + g.len());
    let shared = running_w[..shared].trim_end().len();
    let (stem, ing, ed) = (&running_w[..shared], &running_w[shared..], &done_w[shared..]);
    let width = |w: &str| rune::text::measure(w, &[], UI, None).0;
    let ending_w = width(ing).max(width(ed)).ceil();
    let calm = s.reduced_motion();
    let (shift, blur) = if calm { (0.0, 0.0) } else { (3.0, 2.0) };
    let out = Curve::tween(0.2, Easing::cubic(0.4, 0.0, 1.0, 1.0));
    let into = Curve::tween(0.28, Easing::cubic(0.2, 0.8, 0.2, 1.0)).delay(0.08);
    let morph = |t: El, shown: bool, dy: f32, anim: rune::Anim| {
        t.absolute(0.0, 0.0)
            .opacity(if shown { 1.0 } else { 0.0 })
            .offset(0.0, if shown { 0.0 } else { dy })
            .blur(if shown { 0.0 } else { blur })
            .opacity_motion(anim)
            .offset_motion(anim)
            .blur_motion(anim)
    };
    let lit = |t: El| t.font(UI).color(if open { p.muted } else { p.faint }).group_color(p.muted);
    let done = lit(text(ed).key("done"));
    let ending = el()
        .key("ending")
        .w(ending_w)
        .h(16.0)
        .child(morph(text(ing).key("running").font(UI).color(p.faint), running, -shift, out.into()))
        .child(morph(done, !running, shift, into));
    let mut label = row().key("label").child(lit(text(stem).key("stem"))).child(ending);
    if running && !calm {
        let glint = row()
            .key("glint")
            .absolute(0.0, 0.0)
            .cycle(cycle(start, glint_stops()))
            .transition(fade_out(0.2))
            .child(text(stem).font(UI).color(p.muted))
            .child(el().w(ending_w).h(16.0).child(text(ing).font(UI).color(p.muted).absolute(0.0, 0.0)));
        label = label.child(glint);
    }
    label
}

fn fade_out(secs: f32) -> Transition {
    Transition { insertion: Effect::IDENTITY, removal: Effect::opacity(0.0), pop_layout: true, springs: SpringPair::new(Spring::NONE, Spring::new(secs, 0.0)) }
}

fn loop_delay(now: f64, start: f64) -> f64 {
    let period = f64::from(CYCLE);
    if now < start {
        return start - now;
    }
    let d = (start - now).rem_euclid(period);
    if d > period - 1e-6 { 0.0 } else { d }
}

fn cycle(start: f64, stops: &'static [(f32, f32)]) -> Cycle {
    Cycle { period: CYCLE, phase: (start / f64::from(CYCLE)).rem_euclid(1.0) as f32, stops, still: 0.0, fps: Cycle::DISPLAY_RATE }
}

fn eased(curve: Easing, (x0, y0): (f32, f32), (x1, y1): (f32, f32), n: usize) -> impl Iterator<Item = (f32, f32)> {
    (1..=n).map(move |i| {
        let u = i as f32 / n as f32;
        (x0 + (x1 - x0) * u, y0 + (y1 - y0) * curve.eval(u))
    })
}

fn travel() -> Easing {
    static STOPS: OnceLock<&'static [[f32; 2]]> = OnceLock::new();
    let stops = STOPS.get_or_init(|| {
        let mut v = vec![[0.0, 0.0]];
        v.extend(eased(Easing::cubic(0.4, 0.0, 0.6, 1.0), (0.0, 0.0), (0.7, 1.0), 28).map(|(x, y)| [x, y]));
        v.push([1.0, 1.0]);
        Box::leak(v.into_boxed_slice())
    });
    Easing::Piecewise(stops)
}

fn light_stops() -> &'static [(f32, f32)] {
    static STOPS: OnceLock<&'static [(f32, f32)]> = OnceLock::new();
    STOPS.get_or_init(|| {
        let mut shape = vec![(0.0, 0.0)];
        shape.extend(eased(Easing::cubic(0.4, 0.0, 0.6, 1.0), (0.0, 0.0), (0.14, 1.0), 8));
        shape.extend([(0.495, 1.0), (0.7, 0.0), (1.0, 0.0)]);
        let shape = Cycle { period: 1.0, phase: 0.0, stops: Box::leak(shape.into_boxed_slice()), still: 0.0, fps: Cycle::DISPLAY_RATE };
        let travel = travel();
        let ramp = |t: f32| {
            let peak = BEAM * (SLIDE.0 + (SLIDE.1 - SLIDE.0) * travel.eval(t) + PEAK);
            (peak / RAMP).clamp(0.0, 1.0)
        };
        let mut v: Vec<(f32, f32)> = (0..=56).map(|i| i as f32 * 0.7 / 56.0).map(|t| (t, shape.sample(f64::from(t)) * ramp(t))).collect();
        v.push((1.0, 0.0));
        Box::leak(v.into_boxed_slice())
    })
}

fn glint_stops() -> &'static [(f32, f32)] {
    static STOPS: OnceLock<&'static [(f32, f32)]> = OnceLock::new();
    STOPS.get_or_init(|| {
        let mut v = vec![(0.0, 0.0), (0.49, 0.0)];
        v.extend(eased(Easing::cubic(0.2, 0.8, 0.2, 1.0), (0.49, 0.0), (0.57, 0.75), 8));
        v.extend(eased(Easing::cubic(0.4, 0.0, 0.6, 1.0), (0.57, 0.75), (0.82, 0.0), 10));
        v.push((1.0, 0.0));
        Box::leak(v.into_boxed_slice())
    })
}