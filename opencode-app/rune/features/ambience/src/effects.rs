//! The tactile layer over the composer: a ring at the caret per keystroke, a slow accent ring while a
//! generation runs, and a burst when it finishes. Ported from §packages/app/src/ambience/effects.tsx§.
//!
//! Only the transients rebuild the view. The working ring pulses through a §Live<f32>§ so a long turn
//! costs no view passes.

use opencode_ambience::contract::EffectTuning;
use rune::{Color, El, Live, el};

/// How long one keystroke ring lives, in seconds (§620ms§ in the reference).
pub const RIPPLE_SECONDS: f64 = 0.62;

/// How long the completion burst lives, in seconds.
pub const BURST_SECONDS: f64 = 0.7;

/// At most this many rings are on screen; older keys are dropped rather than queued.
pub const MAX_RIPPLES: usize = 12;

/// The ring's diameter at birth and at death, in points.
const RIPPLE_FROM: f32 = 18.0 * 0.35;
const RIPPLE_TO: f32 = 18.0 * 1.9;

/// The composer's corner radius, matched to §session-view§'s §RADIUS§.
const CORNER: f32 = 12.0;

#[derive(Clone, Copy, Debug)]
pub struct Ripple {
    /// The caret's centre in window points when the key landed.
    pub at: [f32; 2],
    /// Seconds since the key.
    pub age: f64,
}

/// Everything the tactile layer draws, and the clock it runs on.
pub struct Effects {
    ripples: Vec<Ripple>,
    /// Seconds since the last completion burst, or §None§ between bursts.
    burst: Option<f64>,
    /// The working ring's opacity, driven by the frame loop rather than a view pass.
    glow: Live<f32>,
    /// The last composer signal seen, so one key is one ripple.
    signal: u64,
    /// Whether a generation was running on the previous frame.
    busy: bool,
    /// Seconds of glow pulse, advanced while a generation runs.
    pulse: f64,
    /// Bumped whenever the transients change, so the host can cache the layer on it.
    rev: u64,
    /// The composer box and the caret, both in window points, as the last view pass saw them.
    pub composer: Option<[f32; 4]>,
    pub caret: Option<[f32; 4]>,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            ripples: Vec::new(),
            burst: None,
            glow: Live::new(0.0),
            signal: 0,
            busy: false,
            pulse: 0.0,
            rev: 0,
            composer: None,
            caret: None,
        }
    }
}

impl Effects {
    pub fn ripples(&self) -> &[Ripple] {
        &self.ripples
    }

    pub fn burst(&self) -> Option<f64> {
        self.burst
    }

    pub fn glow(&self) -> &Live<f32> {
        &self.glow
    }

    pub fn rev(&self) -> u64 {
        self.rev
    }

    /// Records where the composer and its caret are in window points, drawn this pass.
    pub fn note_geometry(&mut self, composer: Option<[f32; 4]>, caret: Option<[f32; 4]>) {
        self.composer = composer;
        self.caret = caret;
    }

    /// One frame. Returns whether the transients changed and the layer must be rebuilt.
    ///
    /// §keys§ is the composer's own change counter; §busy§ is true while a generation runs; §calm§
    /// stops the motion but leaves the dials where they are.
    pub fn step(&mut self, dt: f64, tuning: &EffectTuning, signal: u64, busy: bool, calm: bool) -> bool {
        let mut dirty = false;

        for ripple in &mut self.ripples {
            ripple.age += dt;
        }
        let before = self.ripples.len();
        self.ripples.retain(|ripple| ripple.age < RIPPLE_SECONDS);
        dirty |= self.ripples.len() != before;

        if signal != self.signal && self.signal != 0 && !calm && tuning.ripples {
            if let Some(rect) = self.caret {
                self.ripples.push(Ripple { at: [rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5], age: 0.0 });
                if self.ripples.len() > MAX_RIPPLES {
                    let drop = self.ripples.len() - MAX_RIPPLES;
                    self.ripples.drain(..drop);
                }
                dirty = true;
            }
        }
        self.signal = signal;

        if let Some(age) = self.burst {
            let next = age + dt;
            if next >= BURST_SECONDS {
                self.burst = None;
                dirty = true;
            } else {
                self.burst = Some(next);
                dirty = true;
            }
        }
        if self.busy && !busy && tuning.bursts && !calm {
            self.burst = Some(0.0);
            dirty = true;
        }
        self.busy = busy;

        let lit = busy && tuning.glow && !calm && self.composer.is_some();
        if lit {
            self.pulse += dt;
            let wave = 0.5 + 0.5 * (self.pulse * std::f64::consts::TAU / 2.6).sin();
            let level = 0.25 + tuning.accent * 0.55 * (0.62 + 0.38 * wave);
            self.glow.set(level as f32);
        } else if self.glow.get() != 0.0 && !busy {
            self.pulse = 0.0;
            self.glow.set(0.0);
        }

        if dirty {
            self.rev = self.rev.wrapping_add(1);
        }
        dirty
    }
}

/// The layer itself: the glass tint, the working ring, the completion burst and the keys' rings, all
/// in window points. §None§ when the ambience is off, calm, or the composer has not been laid out yet.
pub fn overlay(effects: &Effects, tuning: &EffectTuning, accent: Color, enabled: bool, calm: bool) -> Option<El> {
    if !enabled || calm {
        return None;
    }
    let composer = effects.composer?;
    let [x, y, w, h] = composer;
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let mut layer = el().key("ambience-effects").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert().a11y_hidden();

    if tuning.glass > 0.0 {
        let tint = accent.alpha((tuning.glass * 0.12 * tuning.accent) as f32);
        layer = layer.child(
            el()
                .key("ambience-glass")
                .pin(Some(x), Some(y), None, None)
                .size(w, h)
                .radius(CORNER)
                .fill(tint)
                .inert(),
        );
    }

    layer = layer.child(
        el()
            .key("ambience-glow")
            .pin(Some(x), Some(y), None, None)
            .size(w, h)
            .radius(CORNER)
            .outline(1.0, 0.0, accent)
            .live_opacity(effects.glow())
            .inert(),
    );

    if let Some(age) = effects.burst() {
        let t = (age / BURST_SECONDS).clamp(0.0, 1.0) as f32;
        let spread = 3.0 + 11.0 * t;
        let ring = accent.alpha(1.0 - t);
        layer = layer.child(
            el()
                .key("ambience-burst")
                .pin(Some(x - spread), Some(y - spread), None, None)
                .size(w + spread * 2.0, h + spread * 2.0)
                .radius(CORNER + spread)
                .outline(2.0 + 1.0 * (1.0 - t), 0.0, ring)
                .inert(),
        );
    }

    for (index, ripple) in effects.ripples().iter().enumerate() {
        let t = (ripple.age / RIPPLE_SECONDS).clamp(0.0, 1.0) as f32;
        let diameter = RIPPLE_FROM + (RIPPLE_TO - RIPPLE_FROM) * t;
        let fade = if t < 0.2 { 0.6 * (t / 0.2) } else { 0.6 * (1.0 - (t - 0.2) / 0.8).max(0.0) };
        layer = layer.child(
            el()
                .key(format!("ambience-ripple-{index}"))
                .pin(Some(ripple.at[0] - diameter * 0.5), Some(ripple.at[1] - diameter * 0.5), None, None)
                .size(diameter, diameter)
                .radius(diameter * 0.5)
                .outline(1.0, 0.0, accent.alpha(fade))
                .inert(),
        );
    }

    Some(layer)
}
