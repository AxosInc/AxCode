
use std::path::{Path, PathBuf};

use rune::{Anim, Color, Curve, Easing, El, Spring, SpringPair, TextStyle, Transition, Tx, col, el, icon, text};
use rune_theme_opencode::icons as ic;
use session_view::palette::{Elevate as _, Pal};

pub use session_view::pickers::AttachmentInput;

const BLUR: f32 = 1.5;
const LABEL: TextStyle = TextStyle::new(15.0, 530.0).lh(24.0);

pub fn fade() -> Curve {
    Curve::tween(0.2, Easing::cubic(0.215, 0.61, 0.355, 1.0))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dropzone {
    #[default]
    Idle,
    Over,
    Landed,
    Leaving { due: Due, input: AttachmentInput },
}

pub type Due = u64;

impl Dropzone {
    pub fn shown(self) -> bool {
        matches!(self, Dropzone::Over | Dropzone::Landed)
    }

    pub fn present(self) -> bool {
        self != Dropzone::Idle
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Enter,
    Leave { now: f64, input: AttachmentInput },
    Dropped,
    Settled { now: f64, input: AttachmentInput },
    Tick { now: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    Fade,
    FadeUntil(f64),
    Instant,
}

pub trait DropzoneHost: opencode_kernel::AppEnv {
    fn dropzone(&self) -> Dropzone;
    fn dropzone_mut(&mut self) -> &mut Dropzone;
    fn attachment_input(&self) -> AttachmentInput;
    fn attach_path(&mut self, path: &Path);
}

const EXIT: f64 = 0.2;

pub fn step(state: &mut Dropzone, event: Event) -> Option<Effect> {
    let leave = |now: f64, input| {
        let due = now + EXIT;
        (Dropzone::Leaving { due: (due * 1000.0).ceil() as Due, input }, Effect::FadeUntil(due))
    };
    let (next, effect) = match (*state, event) {
        (Dropzone::Idle | Dropzone::Leaving { .. }, Event::Enter) => (Dropzone::Over, Effect::Fade),
        (Dropzone::Over, Event::Leave { now, input }) => leave(now, input),
        (_, Event::Dropped) => (Dropzone::Landed, Effect::Instant),
        (Dropzone::Landed, Event::Settled { now, input }) => leave(now, input),
        (Dropzone::Leaving { due, .. }, Event::Tick { now }) if now * 1000.0 >= due as f64 => (Dropzone::Idle, Effect::Instant),
        _ => return None,
    };
    *state = next;
    Some(effect)
}

fn apply(effect: Option<Effect>, tx: &mut Tx) -> bool {
    match effect {
        Some(Effect::Fade) => tx.animated(),
        Some(Effect::FadeUntil(due)) => {
            tx.animated();
            tx.wake_at(due);
        }
        Some(Effect::Instant) => tx.instant(),
        None => return false,
    }
    true
}

pub fn hover(host: &mut dyn DropzoneHost, over: bool, tx: &mut Tx) {
    let event = if over {
        Event::Enter
    } else {
        Event::Leave { now: tx.clock(), input: host.attachment_input() }
    };
    apply(step(host.dropzone_mut(), event), tx);
}

pub fn drop(host: &mut dyn DropzoneHost, paths: &[PathBuf], tx: &mut Tx) {
    apply(step(host.dropzone_mut(), Event::Dropped), tx);
    for p in paths {
        host.attach_path(p);
    }
}

pub fn poll(host: &mut dyn DropzoneHost, tx: &mut Tx) -> bool {
    let zone = host.dropzone();
    if !matches!(zone, Dropzone::Landed | Dropzone::Leaving { .. }) {
        return false;
    }
    let now = tx.clock();
    let event = match zone {
        Dropzone::Landed => Event::Settled { now, input: host.attachment_input() },
        _ => Event::Tick { now },
    };
    apply(step(host.dropzone_mut(), event), tx)
}

pub fn label(input: AttachmentInput) -> &'static str {
    match (input.image, input.pdf) {
        (false, false) => opencode_i18n::t!("ui.promptInput.dropFiles"),
        (true, false) => opencode_i18n::t!("ui.promptInput.dropFiles.image"),
        (false, true) => opencode_i18n::t!("ui.promptInput.dropFiles.pdf"),
        (true, true) => opencode_i18n::t!("ui.promptInput.dropFiles.imagePdf"),
    }
}

pub fn overlay(host: &dyn DropzoneHost, p: &Pal, size: (f32, f32)) -> El {
    let zone = host.dropzone();
    let input = match zone {
        Dropzone::Leaving { input, .. } => input,
        _ => host.attachment_input(),
    };
    layer(p, size, zone, label(input), host.reduced_motion())
}

pub fn layer(p: &Pal, (w, h): (f32, f32), zone: Dropzone, label: &str, reduced: bool) -> El {
    let shown = zone.shown();
    let curve = || if reduced { Anim::INSTANT } else { fade().into() };
    let layer = el()
        .key("drop-layer")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .inert()
        .opacity(if shown { 1.0 } else { 0.0 })
        .opacity_motion(curve());
    if !zone.present() || w <= 0.0 || h <= 0.0 {
        return layer;
    }
    let hold = Transition::identity().springs(SpringPair::new(Spring::new(0.3, 0.0), Spring::new(0.3, 0.0)));
    let (wash, stripe, card) = if p.dark { (0.06, 0.14, p.layer1) } else { (0.04, 0.07, p.bg_base) };
    let badge = el()
        .size(40.0, 40.0)
        .radius(20.0)
        .fill(card)
        .elevate(p.floating)
        .center()
        .child(icon(&ic::ARROW_UP, 20.0).color(p.icon_muted));
    let frost = el()
        .key("drop-frost")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .clip_fade(0.25 * w, 0.28 * h, 0.25 * w, 0.28 * h)
        .transition(hold)
        .child(el().w_full().h_full().backdrop_blur(BLUR));
    let words = col()
        .key("drop-content")
        .gap(20.0)
        .center()
        .offset(0.0, if shown { 0.0 } else { 4.0 })
        .offset_motion(curve())
        .opacity(if shown { 1.0 } else { 0.0 })
        .opacity_motion(curve())
        .child(badge)
        .child(text(label.to_owned()).font(LABEL).color(p.text));
    let content = el()
        .key("drop-overlay")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(p.text.alpha(wash))
        .transition(hold)
        .child(el().absolute(0.0, 0.0).w_full().h_full().fill(p.bg_base.alpha(0.25)).shape(stripes(w, h, p.text.alpha(stripe * 0.6))))
        .center()
        .child(words);
    if session_view::style::permanent_cpu_canvas() {
        return layer.child(content);
    }
    layer.child(frost).child(content)
}

fn stripes(w: f32, h: f32, ink: Color) -> rune::Shape {
    const PERIOD: f32 = 24.0;
    const STEP: f32 = 12.0;
    let k = std::f32::consts::FRAC_1_SQRT_2;
    let cw = w.min(session_view::style::content_w() + 48.0);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let at = |t: f32, u: f32| [cx + (t + u) * k, cy + (t - u) * k];
    let mask = |[x, y]: [f32; 2]| {
        let fx = (x - (cx - cw / 2.0)) / cw;
        let side = (fx / 0.12).min((1.0 - fx) / 0.12).clamp(0.0, 1.0);
        let r = (((x - cx) / (0.59 * cw)).powi(2) + ((y - cy) / (0.4 * h)).powi(2)).sqrt();
        let radial = if r < 0.58 { 1.0 - 0.28 * r / 0.58 } else { (0.72 * (1.0 - r) / 0.42).max(0.0) };
        side * radial
    };
    let reach = (cw + h) * k / 2.0;
    let mut shape = rune::Shape::new();
    let mut t = -(reach / PERIOD).ceil() * PERIOD + PERIOD / 2.0;
    while t < reach {
        let mut u = -reach;
        while u < reach {
            let a = ink.a * mask(at(t + PERIOD / 4.0, u + STEP / 2.0));
            if a > 0.002 {
                let quad = vec![at(t, u), at(t + PERIOD / 2.0, u), at(t + PERIOD / 2.0, u + STEP), at(t, u + STEP)];
                shape = shape.fill(quad, ink.alpha(a));
            }
            u += STEP;
        }
        t += PERIOD;
    }
    shape
}