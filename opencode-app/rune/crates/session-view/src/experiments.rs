
use rune::growth::{StreamEdge, edge};
use rune_knobs::{Group, Knob, Knobs};

pub const PACER: Knob = Knob::choice("Input pacer", &["Drip", "Off"], 0)
    .about("How arrived text deltas release to layout")
    .hints(&["Smooth leaky-bucket drip", "Render every delta immediately"]);

pub const FEATHER: Knob = Knob::new("Feather", 0.0, 48.0, 24.0)
    .step(2.0)
    .about("Points the vertical bottom edge feathers over");

pub const WORD_FADE_S: Knob = Knob::new("Word fade", 0.0, 0.36, 0.18)
    .step(0.02)
    .about("Seconds a newly revealed word fades in");

pub const GROUP: Group = Group::new("Streaming motion", "motion-experiments", &[PACER, FEATHER, WORD_FADE_S]).under("Timeline");

pub fn drip(k: &Knobs) -> bool {
    k.get(&PACER).round() as usize == 0
}

pub fn stream_edge(k: &Knobs) -> StreamEdge {
    let feather = k.get(&FEATHER).clamp(0.0, 64.0);
    let fade = k.get(&WORD_FADE_S).clamp(0.0, 0.4);
    StreamEdge {
        mask_max: feather,
        floor: 0.0,
        shrink: 300.0,
        clip: true,
        overflow: false,
        word_fade: fade,
        line_lag: true,
        ..edge::FEATHER
    }
}

pub fn version_key(k: &Knobs) -> (bool, u32, u32) {
    (drip(k), k.get(&FEATHER).to_bits(), k.get(&WORD_FADE_S).to_bits())
}