//! The band itself: the falling grains, the drift they leave on the rim, and the flash. Everything
//! is positioned by live offsets, so a running field never re-runs the view.

use opencode_ambience::contract::ParticleMode;
use rune::color::oklch;
use rune::{Color, El, Shape, el};

use crate::grain::streak;
use crate::AmbienceHost;

/// The drift is built as one polygon across the band: how many segments its crest has.
const CREST: usize = 48;

fn ink(dark: bool) -> Color {
    if dark { Color::WHITE } else { oklch(0.48, 0.05, 265.0) }
}

fn rain_ink(dark: bool) -> Color {
    if dark { oklch(0.86, 0.04, 255.0) } else { oklch(0.5, 0.08, 255.0) }
}

pub fn band<H: AmbienceHost + 'static>(s: &H, dark: bool) -> El {
    let w = s.weather();
    let tuning = w.tuning();
    let width = s.band_width();
    let height = tuning.band as f32;
    let snow = ink(dark);
    let rain_ink = rain_ink(dark);

    let fog = tuning.mode == ParticleMode::Fog;
    let stars = tuning.mode.starry() && !tuning.mode.falling();
    let rain = streak(tuning);

    let mut root = el().key("ambience-band").w(width).h(height).clip_soft(0.0);

    if fog {
        root = root.child(el().key("ambience-fog").w(width).h(height).fill(snow.alpha(0.06)));
    }

    if !fog {
        for (index, grain) in w.grains().iter().enumerate() {
            let live = match w.offsets().get(index) {
                Some(live) => live,
                None => continue,
            };
            let node = if rain {
                let streak_w = (grain.radius * 0.5).max(0.6) as f32;
                let streak_h = (grain.radius * 4.0).max(6.0) as f32;
                el()
                    .key(format!("ambience-grain-{index}"))
                    .pin(Some(0.0), Some(0.0), None, None)
                    .size(streak_w, streak_h)
                    .radius(streak_w * 0.5)
                    .gradient(rain_ink.alpha(0.0), rain_ink.alpha((grain.alpha * 0.8) as f32))
                    .live_offset(live)
            } else {
                let reach = (grain.radius * 4.0).max(1.2) as f32;
                let core = if stars { snow.alpha(1.0) } else { snow.alpha(grain.alpha as f32) };
                let node = el()
                    .key(format!("ambience-grain-{index}"))
                    .pin(Some(0.0), Some(0.0), None, None)
                    .size(reach, reach)
                    .radius(reach * 0.5)
                    .radial_gradient(
                        [0.5, 0.5],
                        reach * 0.5,
                        [(0.0, core), (0.42, snow.alpha((grain.alpha * 0.78) as f32)), (1.0, snow.alpha(0.0))],
                    )
                    .live_offset(live);
                if stars && let Some(alpha) = w.twinkles().get(index) {
                    node.live_opacity(alpha)
                } else {
                    node
                }
            };
            root = root.child(node);
        }
    }

    let depth = tuning.buildup as f32;
    if depth > 0.0 {
        let crest_ink = snow.alpha(0.22);
        let line_ink = snow.alpha(0.16);
        root = root.child(
            el()
                .key("ambience-pile")
                .pin(None, None, None, Some(0.0))
                .w(width)
                .h(depth)
                .live_offset(w.pile_offset())
                .shape_with(move |[w, h], _| {
                    let envelope = |t: f32| (t * 7.0).min((1.0 - t) * 7.0).clamp(0.0, 1.0);
                    let surface = |index: usize| {
                        let t = index as f32 / CREST as f32;
                        let wave = (t * 9.4 + 0.8).sin() * 0.42 + (t * 23.7 + 2.1).sin() * 0.2 + (t * 3.1).sin() * 0.24;
                        h - h * envelope(t) * (0.55 + wave * 0.35)
                    };
                    let span = w / CREST as f32;
                    let mut points = Vec::with_capacity(CREST + 3);
                    points.push([0.0, surface(0)]);
                    for index in 1..=CREST {
                        points.push([index as f32 * span, surface(index)]);
                    }
                    let mut closed = points.clone();
                    closed.push([w, h]);
                    closed.push([0.0, h]);
                    let crest = points.clone();
                    Shape::new().fill(closed, crest_ink).stroke(crest, 0.8, line_ink)
                }),
        );
    }

    root.child(el().key("ambience-flash").w(width).h(height).fill(snow).live_opacity(w.flash_level()))
}
