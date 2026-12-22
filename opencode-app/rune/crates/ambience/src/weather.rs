//! The numbers behind the weather, ported from `packages/app/src/ambience/weather.ts`.
//!
//! Pure functions over a plain field value: no timers, no drawing, no randomness the caller cannot
//! supply. The renderer owns particle positions; this module owns the pile on the rim, the gust the
//! typing leaves behind, and the lightning decay.

use crate::contract::{CursorMode, WeatherTuning};

/// The parts of the weather that survive a frame without an array of particles.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Field {
    /// Snow lying on the top rim, in points of height, never above `tuning.buildup`.
    pub pile: f64,
    /// Extra horizontal wind from fast typing, in points per second. Decays to zero.
    pub gust: f64,
    /// Lightning brightness, 1 at the strike, fading to 0.
    pub flash: f64,
    /// Seconds left of a collapse push; while positive the pile is pushed down hard.
    pub collapse: f64,
}

pub const EMPTY_FIELD: Field = Field { pile: 0.0, gust: 0.0, flash: 0.0, collapse: 0.0 };

/// The pile grows at `accumulation` and shrinks three times faster, so a collapse reads as a drop.
const COLLAPSE_RATE: f64 = 3.0;

/// The gust left by one keystroke, as a fraction of `tuning.gust` per keystroke per second.
const GUST_PER_KEY: f64 = 0.25;

/// Gust decay, in reciprocal seconds: half its value every ~170 ms.
const GUST_DECAY: f64 = 4.0;

/// Flash decay: a strike is visible for about a third of a second.
const FLASH_DECAY: f64 = 3.0;

/// A long generation has to be running this long before a storm flashes.
pub const LIGHTNING_AFTER: f64 = 4.0;

/// How long the collapse push lasts, in seconds.
pub const COLLAPSE_SECONDS: f64 = 0.45;

/// What one frame knows about the composer.
#[derive(Clone, Copy, Debug)]
pub struct FrameInput<'a> {
    /// Seconds since the previous frame, already clamped by the caller.
    pub dt: f64,
    pub tuning: &'a WeatherTuning,
    pub focused: bool,
    /// Keystrokes seen in the last second; the renderer keeps its own decaying counter.
    pub keys_per_second: f64,
    /// How long the current generation has been running, in seconds.
    pub running: f64,
    /// A uniform sample the caller drew for this frame, so `step` stays pure.
    pub roll: f64,
}

/// True while this mode draws a pile on the rim at all.
pub fn piles_up(tuning: &WeatherTuning) -> bool {
    tuning.buildup > 0.0 && tuning.accumulation > 0.0
}

/// The target height the pile moves toward this frame.
pub fn pile_target(input: &FrameInput<'_>) -> f64 {
    if !piles_up(input.tuning) {
        return 0.0;
    }
    if input.tuning.collapse_on_focus && input.focused {
        return 0.0;
    }
    input.tuning.buildup
}

/// One frame of pile, gust, flash and collapse.
///
/// The pile approaches its target at the accumulation rate, and `COLLAPSE_RATE` times faster when
/// it is shrinking. A collapse push empties the pile immediately and holds it down for
/// `COLLAPSE_SECONDS`, which is what makes a focus or a keystroke read as snow falling off the bar
/// rather than as a fade.
pub fn step(field: &Field, input: &FrameInput<'_>) -> Field {
    let dt = input.dt;
    let tuning = input.tuning;
    let target = pile_target(input);
    let collapse = (field.collapse - dt).max(0.0);
    let pushed = collapse > 0.0;
    let shrinking = target < field.pile || pushed;
    let rate = (if pushed { tuning.accumulation * COLLAPSE_RATE * 3.0 } else { tuning.accumulation })
        * (if shrinking { COLLAPSE_RATE } else { 1.0 });
    let pile = if pushed { 0.0 } else { move_towards(field.pile, target, rate * dt) };

    let kicked = (field.gust + input.keys_per_second.min(24.0) * tuning.gust * GUST_PER_KEY * dt).min(tuning.gust);
    let gust = decay(kicked, GUST_DECAY * dt);
    let strike = tuning.lightning && input.running >= LIGHTNING_AFTER && field.flash <= 0.0 && input.roll < 0.04 * dt * 60.0;
    let flash = if strike { 1.0 } else { decay(field.flash, FLASH_DECAY * dt) };

    Field { pile, gust: decay(gust, 0.0), flash, collapse }
}

/// Pushes the pile down and starts the collapse window. Idempotent within one window.
pub fn collapse(field: &Field) -> Field {
    if field.collapse > 0.0 && field.pile == 0.0 {
        return *field;
    }
    Field { pile: 0.0, collapse: COLLAPSE_SECONDS, ..*field }
}

/// The wind this frame, tuning plus gust.
pub fn wind(field: &Field, tuning: &WeatherTuning) -> f64 {
    tuning.wind + field.gust
}

/// The force the caret applies to one particle, as a velocity delta in points per second.
///
/// `repel` pushes a particle away from the caret, `attract` pulls it in, and both stop at
/// `tuning.cursor` points. A particle outside the radius, or a tuning with no radius, gets nothing.
pub fn cursor_force(tuning: &WeatherTuning, particle: [f64; 2], caret: [f64; 2], dt: f64) -> [f64; 2] {
    if tuning.cursor <= 0.0 {
        return [0.0, 0.0];
    }
    let (dx, dy) = (particle[0] - caret[0], particle[1] - caret[1]);
    let distance = (dx * dx + dy * dy).sqrt();
    if distance == 0.0 || distance >= tuning.cursor {
        return [0.0, 0.0];
    }
    let falloff = 1.0 - distance / tuning.cursor;
    let magnitude = (if tuning.cursor_mode == CursorMode::Repel { 1.0 } else { -1.0 }) * falloff * falloff * tuning.cursor * 6.0 * dt;

    [dx / distance * magnitude, dy / distance * magnitude]
}

/// How many particles a band of this size carries at this density, capped so a huge window cannot
/// stall a frame.
pub fn particle_count(tuning: &WeatherTuning, width: f64, height: f64, cap: usize) -> usize {
    let area = width.max(0.0) * height.max(0.0);
    ((area / 1000.0 * tuning.density).round() as i64).clamp(0, cap as i64) as usize
}

fn move_towards(value: f64, target: f64, delta: f64) -> f64 {
    if delta <= 0.0 {
        return value;
    }
    if value < target { (value + delta).min(target) } else { (value - delta).max(target) }
}

/// Exponential decay toward zero, frame-rate independent.
fn decay(value: f64, amount: f64) -> f64 {
    if value <= 0.0 {
        return 0.0;
    }
    if amount <= 0.0 {
        return value;
    }
    value * (-amount).exp()
}
