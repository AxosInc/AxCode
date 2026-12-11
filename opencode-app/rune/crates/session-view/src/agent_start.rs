
use std::sync::OnceLock;

use rune::{Color, Cycle, El, Spring, SpringPair, TextStyle, Transition, el, text};

use crate::palette::Pal;
use crate::style::{activity_ring_sized, busy_ink};

const WAKE: SpringPair = SpringPair::new(Spring::new(0.7, 0.0), Spring::new(0.7, 0.0));

fn delegating() -> &'static str {
    opencode_i18n::t!("ui.tool.agent.delegating")
}

pub fn spinner(p: &Pal, starting: bool) -> El {
    let fade = Transition::opacity().springs(WAKE);
    let layer = |key: &'static str, child: El| el().key(key).absolute(0.0, 0.0).size(SIZE, SIZE).child(child).transition(fade);
    let shown = if starting { layer("boot", dots(busy_ink(crate::palette::kit(p)))) } else { layer("radar", activity_ring_sized(p, SIZE)) };
    el().key("grid").size(SIZE, SIZE).child(shown)
}

pub fn words(p: &Pal, font: TextStyle) -> El {
    text(delegating()).font(font).color(p.text)
}

const SIZE: f32 = 14.0;

const DIM: f32 = 0.2;
const CENTRE: f32 = 0.2 + 0.8 * 0.55;

fn ripple(x: f32, ring: i32) -> f32 {
    const WIDTH: f32 = 0.45;
    let hump = if x < WIDTH { 0.5 - 0.5 * (std::f32::consts::TAU * x / WIDTH).cos() } else { 0.0 };
    let peak = if ring == 0 { 0.8 } else { 0.7 };
    DIM + (peak - DIM) * hump
}

const PERIOD: f32 = 1.8;
const RING_LAG: f32 = 0.2;

struct Dot {
    x: f32,
    y: f32,
    size: f32,
    cycle: Cycle,
}

fn pattern() -> &'static [Dot] {
    static DOTS: OnceLock<Vec<Dot>> = OnceLock::new();
    DOTS.get_or_init(|| {
        let scale = SIZE / 16.0;
        (0..25)
            .map(|i: i32| {
                let (gx, gy) = (i % 5 - 2, i / 5 - 2);
                let ring = gx.abs().max(gy.abs());
                let (x, y) = ((8.0 + gx as f32 * 3.0 - 1.0) * scale, (8.0 + gy as f32 * 3.0 - 1.0) * scale);
                let rest = if ring == 0 { CENTRE } else { DIM };
                const N: usize = 36;
                let stops: Vec<(f32, f32)> = (0..=N).map(|k| k as f32 / N as f32).map(|x| (x, ripple(x, ring))).collect();
                let cycle = Cycle { period: PERIOD, phase: ring as f32 * RING_LAG, stops: Box::leak(stops.into_boxed_slice()), still: rest, fps: 30.0 };
                Dot { x, y, size: 2.0 * scale, cycle }
            })
            .collect()
    })
}

fn dots(fg: Color) -> El {
    let mut r = el().key("dots").size(SIZE, SIZE).pixel_snap(false);
    for (k, d) in pattern().iter().enumerate() {
        r = r.child(el().key(format!("d{k}")).absolute(d.x, d.y).size(d.size, d.size).radius(d.size * 0.24).fill(fg).cycle(d.cycle));
    }
    r
}