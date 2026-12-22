
use rune::{El, KeyEvent, Tx};
use rune_knobs::{Group, Knob};

use crate::App;

#[allow(unused_imports)]
pub use session_view::dock::knobs::{ARRIVE, ARRIVE_SLIDE, FACE_IN, FACE_RISE, FADE_OUT, MORPH_BOUNCE, MORPH_CURVE, MORPH_DURATION, QUESTION_DOCK, QUESTION_MAX};
#[allow(unused_imports)]
pub use session_view::knobs::*;

#[allow(unused_imports)]
pub use opencode_feature_subagents::{CAPSULE_FILL, CAPSULE_RING};

pub const SPEED: Knob = Knob::new("Speed", 0.25, 4.0, 1.0).step(0.05).about("Global animation speed");
pub const SLOW: Knob = Knob::choice("Slow motion (0.25x)", &["Off", "On"], 0).about("Run every animation at a quarter speed")
    .hints(&["Use the selected speed", "Slow the selected speed fourfold"]);

pub fn time_scale(s: &App) -> f32 {
    s.diag.knobs.get(&SPEED) * if s.diag.knobs.get(&SLOW) > 0.5 { 0.25 } else { 1.0 }
}

rune_register::slice!(pub GROUP_LIST: Group);

rune_register::register!(GROUP_LIST: Group = [
    Group::new("Global", "window", &[SPEED, SLOW]),
    Group::new("Composer", "composer", &[CAPSULE_FILL, CAPSULE_RADIUS, CAPSULE_RING, JUMP_PLACE, COMPOSER_FADE]),
    TIMELINE_GROUP,
    crate::disclosure::GROUP,
    WORKING,
    crate::compaction::GROUP,
    crate::copied::GROUP,
    session_view::knobs::EXPERIMENTS,
    session_view::experiments::GROUP,
]);

const ORDER: &[&str] = &[
    "Global", "Composer", "Question dock", "Timeline", "Scroll bar", "Tool groups", "Working", "Terminal",
    "Header", "Dividers", "Copy", "Popover", "Stream", "Todo pill",
];

pub fn groups() -> &'static [Group] {
    static ALL: std::sync::OnceLock<Vec<Group>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| crate::stories::ordered(rune_register::collect(&GROUP_LIST), ORDER, |g| g.name))
}

pub fn apply_preset(s: &mut App, name: &str) {
    let Some(g) = groups().iter().find(|g| g.name == "Question dock") else { return };
    let name = if name.eq_ignore_ascii_case("desktop") { "Default" } else { name };
    s.diag.knobs.apply(g, name);
}

pub fn apply_arg(s: &mut App, pair: &str) {
    let Some((name, value)) = pair.split_once('=') else { return };
    let found = groups().iter().flat_map(|g| g.knobs).find(|k| k.name.eq_ignore_ascii_case(name) || k.label.eq_ignore_ascii_case(name));
    let Some(knob) = found else { return };
    let v = knob.labels.iter().position(|l| l.eq_ignore_ascii_case(value)).map(|i| i as f32).or_else(|| value.parse().ok());
    if let Some(v) = v {
        s.diag.knobs.set(knob, v);
    }
}

pub fn key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let ours = crate::keymap::Bind::Knobs.matches_tx(ev, tx) || (ev.key == rune::Key::Escape && !ev.mods.alt && !ev.mods.ctrl);
    if !ours || !rune_knobs::key(&mut s.diag.knobs, ev) {
        return false;
    }
    tx.instant();
    true
}

pub fn layer(s: &App) -> El {
    rune_knobs::layer(&s.diag.knobs, groups(), rune_knobs::Style::dark(), |s: &mut App| &mut s.diag.knobs)
}
