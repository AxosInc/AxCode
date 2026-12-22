//! One grain of weather: where it is, where it falls, and how far the caret pushes it. Ported from
//! `packages/app/src/ambience/particles.tsx`.

use opencode_ambience::contract::WeatherTuning;
use opencode_ambience::weather::cursor_force;

use crate::rng::Rng;

/// The most grains a band draws: a huge window must not stall a frame.
pub const PARTICLE_CAP: usize = 520;

#[derive(Clone, Copy, Debug, Default)]
pub struct Grain {
    pub x: f64,
    pub y: f64,
    /// Horizontal velocity of the previous frame, so a streak leans along its own path.
    pub vx: f64,
    pub vy: f64,
    pub radius: f64,
    pub alpha: f64,
    /// Sway phase for snow, twinkle phase for stars.
    pub phase: f64,
}

/// Whether this tuning draws falling streaks rather than flakes.
pub fn streak(tuning: &WeatherTuning) -> bool {
    matches!(
        tuning.mode,
        opencode_ambience::contract::ParticleMode::Rain
            | opencode_ambience::contract::ParticleMode::Drizzle
            | opencode_ambience::contract::ParticleMode::Storm
    )
}

fn fresh(tuning: &WeatherTuning, width: f64, height: f64, rng: &mut Rng) -> Grain {
    let rain = streak(tuning);
    let size = tuning.size;
    Grain {
        x: rng.next() * width,
        y: rng.next() * height,
        vx: 0.0,
        vy: if rain { tuning.speed } else { tuning.speed * (0.5 + rng.next() * 0.8) },
        radius: (size * if rain { 0.6 } else { 0.35 + rng.next() * 0.55 }).max(0.35),
        alpha: 0.35 + rng.next() * 0.65,
        phase: rng.next() * std::f64::consts::TAU,
    }
}

/// Fills the field to the count this band carries, keeping every grain that was already there so a
/// density change does not restart the fall.
pub fn seed(tuning: &WeatherTuning, width: f64, height: f64, grains: &mut Vec<Grain>, rng: &mut Rng) {
    let count = opencode_ambience::weather::particle_count(tuning, width, height, PARTICLE_CAP);
    if count == 0 || width <= 0.0 || height <= 0.0 {
        grains.clear();
        return;
    }
    grains.truncate(count);
    while grains.len() < count {
        grains.push(fresh(tuning, width, height, rng));
    }
}

/// One frame of motion: sway, fall, the caret's push, and the wrap from the bottom edge back to the
/// top.
#[allow(clippy::too_many_arguments)]
pub fn step(
    tuning: &WeatherTuning,
    grains: &mut [Grain],
    dt: f64,
    wind: f64,
    width: f64,
    height: f64,
    caret: Option<[f64; 2]>,
    rng: &mut Rng,
) {
    if dt <= 0.0 {
        return;
    }
    let rain = streak(tuning);
    for grain in grains.iter_mut() {
        grain.phase += dt;
        let sway = if rain { 0.0 } else { (grain.phase * 1.6).sin() * tuning.size * 4.0 };
        grain.vx = wind + sway;
        grain.x += grain.vx * dt;
        grain.y += grain.vy * dt;
        if let Some(caret) = caret {
            let force = cursor_force(tuning, [grain.x, grain.y], caret, dt);
            grain.x += force[0];
            grain.y += force[1];
        }
        if grain.y > height + grain.radius {
            grain.y = -grain.radius;
            grain.x = rng.next() * width.max(1.0);
        }
        if grain.x < -8.0 {
            grain.x = width + 8.0;
        }
        if grain.x > width + 8.0 {
            grain.x = -8.0;
        }
    }
}
