#![forbid(unsafe_code)]
//! The ambience renderer: the weather band above the composer, the drift it leaves on the rim, the
//! lightning, and the tactile layer on the composer itself.
//!
//! Ported from `packages/app/src/ambience/` (`particles.tsx`, `weather.ts`, `effects.tsx`). The
//! physics is `opencode_ambience::weather`; this crate owns the grains, the frame and the drawing.

mod band;
mod effects;
mod grain;
mod rng;
pub mod scene;

use std::cell::Cell;
use std::time::Duration;

use opencode_ambience::contract::{EffectTuning, WeatherTuning, clamp_effects, clamp_weather};
use opencode_ambience::store::Ambience;
use opencode_ambience::weather::{EMPTY_FIELD, Field, FrameInput, collapse, step, wind};
use rune::{Color, El, Live, Tx};

pub use band::band;
pub use effects::{BURST_SECONDS, Effects, MAX_RIPPLES, RIPPLE_SECONDS, Ripple, overlay};
pub use grain::{Grain, PARTICLE_CAP};

use rng::Rng;

/// How often the renderer re-reads the stored tuning, in seconds. The settings page writes through
/// `opencode_ambience::save`, so a change lands on the next read without a channel between them.
const REFRESH: f64 = 1.0;

/// The frame the renderer asks for: 60 Hz.
const FRAME: Duration = Duration::from_millis(16);

thread_local! {
    /// Where the composer and its caret are in window points, written by the view pass that laid
    /// them out and read by the frame loop and the tactile layer.
    static GEOMETRY: Cell<(Option<[f32; 4]>, Option<[f32; 4]>)> = const { Cell::new((None, None)) };
}

/// Records the composer's box and caret, in window points, for the frame loop and the tactile layer.
pub fn note_geometry(composer: Option<[f32; 4]>, caret: Option<[f32; 4]>) {
    GEOMETRY.with(|cell| cell.set((composer, caret)));
}

/// The last geometry the view pass noted.
pub fn geometry() -> (Option<[f32; 4]>, Option<[f32; 4]>) {
    GEOMETRY.with(Cell::get)
}

/// What the renderer asks the app for.
pub trait AmbienceHost: 'static {
    fn weather(&self) -> &Weather;
    fn weather_mut(&mut self) -> &mut Weather;
    /// The band's width in points: the composer dock's width.
    fn band_width(&self) -> f32;
    /// A value that changes when the composer's text changes, so a keystroke can kick the gust and
    /// drop a ripple without the renderer listening to the input itself.
    fn composer_signal(&self) -> u64;
    fn composer_focused(&self) -> bool;
    fn composer_busy(&self) -> bool;
    fn reduced_motion(&self) -> bool;
    fn snapshot(&self) -> bool {
        false
    }
}

/// The grains, the pile, the tactile layer and the clock. One value in the app, driven by the frame
/// loop and drawn by the band and the overlay.
pub struct Weather {
    tuning: WeatherTuning,
    effects_tuning: EffectTuning,
    enabled: bool,
    calm: bool,
    field: Field,
    grains: Vec<Grain>,
    /// One offset per grain. Set every frame; the band never re-runs its view to move them.
    x: Vec<Live<[f32; 2]>>,
    /// Twinkle per star grain; empty for the modes that do not twinkle.
    twinkle: Vec<Live<f32>>,
    pile: Live<[f32; 2]>,
    flash: Live<f32>,
    effects: Effects,
    width: f32,
    last: Option<f64>,
    refresh_at: f64,
    /// Keystroke stamps inside the last second.
    keys: Vec<f64>,
    signal: u64,
    focus: bool,
    busy_since: Option<f64>,
    rng: Rng,
    /// The size the grains were seeded at, so a change reseeds.
    seeded: (f32, f32, u64, u64),
}

impl Default for Weather {
    fn default() -> Self {
        Self {
            tuning: WeatherTuning::default(),
            effects_tuning: EffectTuning::default(),
            enabled: true,
            calm: false,
            field: EMPTY_FIELD,
            grains: Vec::new(),
            x: Vec::new(),
            twinkle: Vec::new(),
            pile: Live::new([0.0, 0.0]),
            flash: Live::new(0.0),
            effects: Effects::default(),
            width: 0.0,
            last: None,
            refresh_at: f64::NEG_INFINITY,
            keys: Vec::new(),
            signal: 0,
            focus: false,
            busy_since: None,
            rng: Rng::new(0x5EED_1234),
            seeded: (0.0, 0.0, 0, 0),
        }
    }
}

impl Weather {
    pub fn tuning(&self) -> &WeatherTuning {
        &self.tuning
    }

    pub fn effects_tuning(&self) -> &EffectTuning {
        &self.effects_tuning
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn calm(&self) -> bool {
        self.calm
    }

    pub fn field(&self) -> &Field {
        &self.field
    }

    pub fn grains(&self) -> &[Grain] {
        &self.grains
    }

    pub fn offsets(&self) -> &[Live<[f32; 2]>] {
        &self.x
    }

    pub fn twinkles(&self) -> &[Live<f32>] {
        &self.twinkle
    }

    pub fn pile_offset(&self) -> &Live<[f32; 2]> {
        &self.pile
    }

    pub fn flash_level(&self) -> &Live<f32> {
        &self.flash
    }

    pub fn effects(&self) -> &Effects {
        &self.effects
    }

    fn apply(&mut self, ambience: &Ambience) {
        self.tuning = clamp_weather(&ambience.weather);
        self.effects_tuning = clamp_effects(&ambience.effects);
        self.enabled = ambience.enabled;
        self.calm = ambience.calm;
    }

    fn reseed(&mut self, band_height: f32) {
        let key = (self.width, band_height, self.tuning.density.to_bits(), self.tuning.size.to_bits());
        if key == self.seeded {
            return;
        }
        self.seeded = key;
        grain::seed(&self.tuning, f64::from(self.width), f64::from(band_height), &mut self.grains, &mut self.rng);
        self.x = self.grains.iter().map(|_| Live::new([0.0, 0.0])).collect();
        self.twinkle = self.grains.iter().map(|grain| Live::new(grain.alpha as f32)).collect();
    }
}

/// One frame. Returns whether the view must re-run: the grains move through their live offsets and
/// the working ring through a live opacity, so a running field only asks for the next frame.
pub fn poll(s: &mut dyn AmbienceHost, now: f64, tx: &mut Tx) -> bool {
    let band_height = s.weather().tuning.band as f32;
    let width = s.band_width();
    let signal = s.composer_signal();
    let busy = s.composer_busy();
    let reduced = s.reduced_motion();
    let focused = s.composer_focused();
    let (composer, caret) = geometry();
    let snapshot = s.snapshot();

    let w = s.weather_mut();

    if now >= w.refresh_at {
        w.refresh_at = now + REFRESH;
        let stored = opencode_ambience::load();
        w.apply(&stored);
    }
    if snapshot {
        w.enabled = false;
        w.calm = true;
    }

    if w.width != width {
        w.width = width;
        w.seeded = (0.0, 0.0, 0, 0);
    }
    w.reseed(band_height);
    w.effects.note_geometry(composer, caret);

    let dt = w.last.map_or(0.0, |last| (now - last).clamp(1.0 / 240.0, 1.0 / 30.0));
    w.last = Some(now);

    if !w.enabled {
        return false;
    }

    let calm = w.calm || reduced;
    let dirty = w.effects.step(dt, &w.effects_tuning, signal, busy, calm);
    let animating = !w.effects.ripples().is_empty() || w.effects.burst().is_some() || busy || w.effects.glow().get() > 0.0;

    if signal != w.signal {
        w.signal = signal;
        if !calm {
            w.keys.push(now);
        }
    }
    w.keys.retain(|at| now - *at <= 1.0);

    if focused != w.focus {
        w.focus = focused;
        if focused && w.tuning.collapse_on_focus {
            w.field = collapse(&w.field);
        }
    }

    if busy {
        w.busy_since.get_or_insert(now);
    } else {
        w.busy_since = None;
    }
    let running = w.busy_since.map_or(0.0, |since| now - since);

    if calm || width <= 0.0 || band_height <= 0.0 || dt <= 0.0 {
        w.pile.set([0.0, w.tuning.buildup as f32 - w.field.pile as f32]);
        if animating {
            tx.wake_after(FRAME);
        }
        return dirty;
    }

    let roll = w.rng.next();
    let keys_per_second = w.keys.len() as f64;
    let input = FrameInput { dt, tuning: &w.tuning, focused: w.focus, keys_per_second, running, roll };
    w.field = step(&w.field, &input);

    let gust = wind(&w.field, &w.tuning);
    grain::step(&w.tuning, &mut w.grains, dt, gust, f64::from(width), f64::from(band_height), None, &mut w.rng);

    for (grain, offset) in w.grains.iter().zip(w.x.iter()) {
        offset.set([grain.x as f32, grain.y as f32]);
    }
    let twinkle = w.tuning.mode.starry() && !w.tuning.mode.falling();
    for (grain, alpha) in w.grains.iter().zip(w.twinkle.iter()) {
        let level = if twinkle { (0.55 + 0.45 * (now / 0.9 + grain.phase).sin()) as f32 } else { 1.0 };
        alpha.set(grain.alpha as f32 * level);
    }
    w.pile.set([0.0, w.tuning.buildup as f32 - w.field.pile as f32]);
    w.flash.set((w.field.flash * 0.3).min(0.35) as f32);

    tx.wake_after(FRAME);
    dirty
}

/// Draws the band, or nothing when the ambience is off or calm.
pub fn view<H: AmbienceHost + 'static>(s: &H, dark: bool) -> Option<El> {
    if !s.weather().enabled() || s.weather().calm() {
        return None;
    }
    Some(band::band(s, dark))
}

/// Draws the tactile layer over the composer, or nothing when the ambience is off or calm.
pub fn effects_layer(w: &Weather, accent: Color) -> Option<El> {
    overlay(&w.effects, &w.effects_tuning, accent, w.enabled, w.calm)
}
