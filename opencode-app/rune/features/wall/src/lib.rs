#![forbid(unsafe_code)]
use std::time::Duration;

use opencode_ambience::wall::{self, Wall};
use rune::{El, ElementShader, ShaderSpec};

const REFRESH: f64 = 0.5;
const CYCLE: f64 = 12.0;

/// The wall's own clock and the settings it draws with. The settings are re-read from the store on a
/// slow beat so a change made on the settings page reaches the wall without either side knowing the
/// other, and so a change made by Desktop lands the same way.
#[derive(Debug, Default)]
pub struct WallLayer {
    pub config: Wall,
    pub now: f64,
    pub last: Option<f64>,
    pub elapsed: f64,
    pub refresh_at: f64,
    pub cycle_at: f64,
    pub loaded: bool,
}

pub trait WallHost {
    fn wall_layer(&self) -> &WallLayer;
    fn wall_layer_mut(&mut self) -> &mut WallLayer;
}

/// True while a wall is meant to draw, which is what the window asks before it mounts the layer.
pub fn active(s: &dyn WallHost) -> bool {
    let layer = s.wall_layer();
    layer.loaded && wall::wall_on(&layer.config)
}

/// The delay to the next wall frame: the chosen rate, or 60 Hz when the rate is uncapped.
fn frame(config: &Wall) -> Duration {
    if config.fps == 0 {
        return Duration::from_millis(16);
    }
    Duration::from_secs_f64(1.0 / f64::from(config.fps.max(1)))
}

/// One frame: re-read the settings on the slow beat, advance the clock while unpaused, and move the
/// preset along when cycling is on. Returns whether the window must draw again.
pub fn poll(s: &mut dyn WallHost, now: f64, tx: &mut rune::Tx) -> bool {
    let layer = s.wall_layer_mut();
    layer.now = now;
    let mut redraw = false;

    if !layer.loaded || now >= layer.refresh_at {
        let fresh = wall::load_wall();
        if fresh != layer.config {
            layer.config = fresh;
            redraw = true;
        }
        layer.loaded = true;
        layer.refresh_at = now + REFRESH;
        layer.last = None;
    }

    let dt = layer.last.map_or(0.0, |last| (now - last).clamp(0.0, 0.25));
    layer.last = Some(now);

    if wall::wall_on(&layer.config) {
        if layer.config.paused {
            // Paused walls still re-read the store on the slow beat so a change on the settings page lands.
            tx.wake_after(Duration::from_secs_f64((layer.refresh_at - now).max(0.05)));
        } else {
            layer.elapsed += dt * layer.config.speed;
            redraw = true;
            tx.wake_after(frame(&layer.config));
        }
    } else {
        // Keep the slow beat alive while the wall is off so turning it on in settings lands without
        // waiting for some other event to wake the window.
        tx.wake_after(Duration::from_secs_f64((layer.refresh_at - now).max(0.05)));
    }

    if !layer.config.cycle {
        layer.cycle_at = 0.0;
    } else if layer.cycle_at <= 0.0 {
        layer.cycle_at = layer.elapsed + CYCLE;
    } else if layer.config.preset != "Custom" && layer.elapsed >= layer.cycle_at {
        layer.cycle_at = layer.elapsed + CYCLE;
        let names = opencode_ambience::PRESET_NAMES;
        let index = names.iter().position(|name| *name == layer.config.preset).unwrap_or(0);
        let next = names[(index + 1) % names.len()];
        if let Some(stops) = wall::preset(next) {
            layer.config.preset = next.to_owned();
            layer.config.colors = stops.map(str::to_owned);
            wall::save_wall(&layer.config);
            redraw = true;
        }
    }

    redraw
}

fn stop(color: &str) -> rune::Color {
    rune::color::hex(color).unwrap_or(rune::Color::BLACK)
}

/// The seven uniform slots the wall's prelude reads: a reserved first slot, the five colour stops,
/// the mode's own knobs, and the clock.
pub fn uniform(stops: &[String; 5], z: [f32; 4], clock: [f32; 4], flow: [f32; 4], look: [f32; 4]) -> Vec<[f32; 4]> {
    let mut out = Vec::with_capacity(10);
    out.push([1.0, 1.0, 0.0, 0.0]);
    for value in stops {
        let c = stop(value);
        out.push([c.r, c.g, c.b, 1.0]);
    }
    out.push(z);
    out.push(clock);
    out.push(flow);
    out.push(look);
    out
}

/// The wall itself: one element over the whole window, a fragment pass per mode.
pub fn layer(s: &dyn WallHost) -> Option<El> {
    let layer = s.wall_layer();
    if !layer.loaded || !wall::wall_on(&layer.config) {
        return None;
    }
    let config = &layer.config;
    let shader = wall::shaders::shader_for(&config.mode)?;
    let source = wall::shaders::source(shader)?;
    let mode = wall::mode(&config.mode);
    let z = mode.map(|item| item.z).unwrap_or([0.0; 4]);
    let mut element = ElementShader::new(ShaderSpec::new(source)).clock(true);
    let flow = [config.seed as f32, config.intensity as f32, config.soft as f32, config.detail as f32];
    let look = [config.contrast as f32, config.glow as f32, 0.0, 0.0];
    for value in uniform(&config.colors, z, [layer.elapsed as f32, 0.0, 0.0, 0.0], flow, look) {
        element = element.uniform_vec4(value);
    }
    Some(
        rune::el()
            .key("wall-animation")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(rune::Color::BLACK)
            .a11y_hidden()
            .shader(element),
    )
}
