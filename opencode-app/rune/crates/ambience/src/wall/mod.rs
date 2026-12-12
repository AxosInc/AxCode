use opencode_platform::storage;
use serde::{Deserialize, Serialize};

pub mod shaders;

/// One look from the Light collection: its own palette, its own knobs, and one of twelve shader bodies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mode {
    pub id: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub z: [f32; 4],
    pub palette: [&'static str; 5],
    pub shader: &'static str,
}

pub const MODES: &[Mode] = &[
    Mode { id: "kept-favorites-silk-fold", group: "Kept favorites", name: "Silk Fold", z: [0.0, 0.0, 0.0, 0.0], palette: ["#121d42", "#23416f", "#434e70", "#817288", "#f7edee"], shader: "s1" },
    Mode { id: "kept-favorites-northern-veil", group: "Kept favorites", name: "Northern Veil", z: [0.0, 0.0, 0.0, 0.0], palette: ["#121d42", "#23416f", "#434e70", "#817288", "#f7edee"], shader: "s2" },
    Mode { id: "kept-favorites-slow-tide", group: "Kept favorites", name: "Slow Tide", z: [0.0, 0.0, 0.0, 0.0], palette: ["#121d42", "#23416f", "#434e70", "#817288", "#f7edee"], shader: "s3" },
    Mode { id: "kept-favorites-soft-bloom", group: "Kept favorites", name: "Soft Bloom", z: [0.0, 0.0, 0.0, 0.0], palette: ["#121d42", "#23416f", "#434e70", "#817288", "#f7edee"], shader: "s4" },
    Mode { id: "kept-favorites-light-ribbon", group: "Kept favorites", name: "Light Ribbon", z: [0.0, 0.0, 0.0, 0.0], palette: ["#121d42", "#23416f", "#434e70", "#817288", "#f7edee"], shader: "s5" },
    Mode { id: "sculpted-light-indigo-channels", group: "Sculpted light", name: "Indigo Channels", z: [0.0, 1.0, 0.0, 0.0], palette: ["#03040c", "#141b38", "#4a547c", "#a9b4e0", "#f4f2ff"], shader: "s6" },
    Mode { id: "sculpted-light-bronze-channels", group: "Sculpted light", name: "Bronze Channels", z: [0.0, 4.0, 0.0, 0.0], palette: ["#070302", "#2a1208", "#7a3f1e", "#e0955c", "#fff0df"], shader: "s6" },
    Mode { id: "sculpted-light-pewter-orbits", group: "Sculpted light", name: "Pewter Orbits", z: [1.0, 0.0, 0.0, 0.0], palette: ["#08090a", "#191b1e", "#454a52", "#a8adb5", "#fbfcff"], shader: "s6" },
    Mode { id: "sculpted-light-sand-orbits", group: "Sculpted light", name: "Sand Orbits", z: [1.0, 2.0, 0.0, 0.0], palette: ["#0e0b08", "#221c15", "#51432f", "#b59a74", "#fff3dc"], shader: "s6" },
    Mode { id: "sculpted-light-slate-slants", group: "Sculpted light", name: "Slate Slants", z: [2.0, 0.0, 0.0, 0.0], palette: ["#060910", "#111827", "#2c3b5c", "#8296c4", "#eaf1ff"], shader: "s6" },
    Mode { id: "sculpted-light-pearl-slants", group: "Sculpted light", name: "Pearl Slants", z: [2.0, 3.0, 0.0, 0.0], palette: ["#050505", "#111112", "#333336", "#9a9a9e", "#ffffff"], shader: "s6" },
    Mode { id: "sculpted-light-ink-lattice", group: "Sculpted light", name: "Ink Lattice", z: [3.0, 0.0, 0.0, 0.0], palette: ["#07070a", "#14141b", "#313244", "#8587a8", "#f0f0ff"], shader: "s6" },
    Mode { id: "sculpted-light-rose-lattice", group: "Sculpted light", name: "Rose Lattice", z: [3.0, 2.0, 0.0, 0.0], palette: ["#0d0609", "#241019", "#5c2a40", "#c97a95", "#ffe8ee"], shader: "s6" },
    Mode { id: "sculpted-light-voltage-contour", group: "Sculpted light", name: "Voltage Contour", z: [0.0, 2.0, 0.0, 0.0], palette: ["#010208", "#06205e", "#0f66e0", "#f0a92c", "#fff6e0"], shader: "s7" },
    Mode { id: "sculpted-light-lava-contour", group: "Sculpted light", name: "Lava Contour", z: [0.0, 8.0, 0.0, 0.0], palette: ["#060100", "#4a0b02", "#c4300c", "#ff7a30", "#ffe2a8"], shader: "s7" },
    Mode { id: "sculpted-light-reef-contour", group: "Sculpted light", name: "Reef Contour", z: [0.0, 15.0, 0.0, 0.0], palette: ["#010605", "#054039", "#12b8a0", "#ff5fae", "#e8fff8"], shader: "s7" },
    Mode { id: "sculpted-light-dawn-beam", group: "Sculpted light", name: "Dawn Beam", z: [0.0, 0.0, 0.0, 0.0], palette: ["#04050b", "#252044", "#b4705c", "#b9b4ff", "#ffffff"], shader: "s8" },
    Mode { id: "grain-haze-poppy-smoke", group: "Grain haze", name: "Poppy Smoke", z: [0.0, 1.0, 0.0, 0.0], palette: ["#0a0506", "#7c0d12", "#e8202a", "#e9dcd9", "#f6f1ee"], shader: "s9" },
    Mode { id: "grain-haze-velvet-aperture", group: "Grain haze", name: "Velvet Aperture", z: [0.0, 6.0, 0.0, 0.0], palette: ["#090405", "#3a0a10", "#f0245a", "#ffb9ae", "#ffe4dc"], shader: "s9" },
    Mode { id: "grain-haze-rosewave-tube", group: "Grain haze", name: "Rosewave Tube", z: [1.0, 11.0, 0.0, 0.0], palette: ["#0b0607", "#8e1034", "#aabbd2", "#e4dcdc", "#f8f4f2"], shader: "s9" },
    Mode { id: "grain-haze-flare-tape", group: "Grain haze", name: "Flare Tape", z: [1.0, 17.0, 0.0, 0.0], palette: ["#080404", "#3c0b06", "#f05a24", "#ffc2a4", "#fbf2ea"], shader: "s9" },
    Mode { id: "grain-haze-frost-ember", group: "Grain haze", name: "Frost Ember", z: [0.0, 23.0, 0.0, 0.0], palette: ["#0d090a", "#5a5456", "#ff2d68", "#cfe4ee", "#f7f2f0"], shader: "s9" },
    Mode { id: "grain-haze-peach-bleed", group: "Grain haze", name: "Peach Bleed", z: [0.0, 29.0, 0.0, 0.0], palette: ["#1a0608", "#e01420", "#ff3d6e", "#ffc4b6", "#ffeae2"], shader: "s9" },
    Mode { id: "grain-haze-late-broadcast", group: "Grain haze", name: "Late Broadcast", z: [1.0, 35.0, 0.0, 0.0], palette: ["#070203", "#5c0610", "#c4122a", "#e8307a", "#ffb0c4"], shader: "s9" },
    Mode { id: "grain-haze-vermilion-tape", group: "Grain haze", name: "Vermilion Tape", z: [1.0, 41.0, 0.0, 0.0], palette: ["#120304", "#6e0a10", "#ee3d14", "#ffb49a", "#f6efea"], shader: "s9" },
    Mode { id: "light-grid-rust-slats", group: "Light grid", name: "Rust Slats", z: [0.0, 0.0, 2.3, 0.0], palette: ["#4a0c04", "#8c1d08", "#c23a10", "#ee6428", "#ffb27a"], shader: "s10" },
    Mode { id: "light-grid-pine-slats", group: "Light grid", name: "Pine Slats", z: [0.0, 1.0, 2.2, 0.0], palette: ["#03221c", "#0b4234", "#17644c", "#349470", "#a6e6c8"], shader: "s10" },
    Mode { id: "light-grid-meadow-lamps", group: "Light grid", name: "Meadow Lamps", z: [1.0, 1.0, 1.0, 0.0], palette: ["#16361a", "#2c6128", "#478a34", "#8cc850", "#d8ff94"], shader: "s10" },
    Mode { id: "light-grid-coal-mesh", group: "Light grid", name: "Coal Mesh", z: [1.0, 1.0, 5.0, 0.0], palette: ["#111112", "#1c1c1e", "#29292c", "#4a4a4e", "#8c8c92"], shader: "s10" },
    Mode { id: "light-grid-seafoam-screen", group: "Light grid", name: "Seafoam Screen", z: [2.0, 2.0, 0.0, 0.0], palette: ["#040c0b", "#11271f", "#3c5f52", "#9cc8b4", "#e2fff0"], shader: "s10" },
    Mode { id: "light-grid-honey-vignette", group: "Light grid", name: "Honey Vignette", z: [3.0, 0.0, 0.0, 0.0], palette: ["#140904", "#3a1a08", "#7a3e16", "#bc7034", "#ffd2a4"], shader: "s10" },
    Mode { id: "light-grid-plum-vignette", group: "Light grid", name: "Plum Vignette", z: [3.0, 3.0, 0.0, 0.0], palette: ["#030105", "#22062e", "#561868", "#8c3a9c", "#e8b4f4"], shader: "s10" },
    Mode { id: "light-grid-moss-lamps", group: "Light grid", name: "Moss Lamps", z: [1.0, 3.0, 3.0, 0.0], palette: ["#1e2410", "#3c481c", "#65752e", "#9aa850", "#e0e898"], shader: "s10" },
    Mode { id: "light-grid-ultramarine-slats", group: "Light grid", name: "Ultramarine Slats", z: [0.0, 0.0, 0.9, 0.0], palette: ["#04103c", "#0a2278", "#1640c0", "#3466e8", "#9cc0ff"], shader: "s10" },
    Mode { id: "light-grid-caramel-screen", group: "Light grid", name: "Caramel Screen", z: [3.0, 2.0, 0.0, 0.0], palette: ["#120703", "#36170a", "#70381a", "#b46c3a", "#f4c89c"], shader: "s10" },
    Mode { id: "light-grid-orchid-vignette", group: "Light grid", name: "Orchid Vignette", z: [3.0, 1.0, 0.0, 0.0], palette: ["#08020c", "#2a0a38", "#641c70", "#a844ac", "#f8c4f0"], shader: "s10" },
    Mode { id: "light-grid-lavender-reeds", group: "Light grid", name: "Lavender Reeds", z: [4.0, 4.0, 0.0, 0.0], palette: ["#45567e", "#5c74c4", "#aab0ee", "#d4f0f0", "#fff0dc"], shader: "s10" },
    Mode { id: "jewel-tones-forest-facet", group: "Jewel tones", name: "Forest Facet", z: [0.0, 1.0, 0.6, 0.0], palette: ["#021a13", "#073a2a", "#0f5a42", "#2e9470", "#7ad8ac"], shader: "s11" },
    Mode { id: "jewel-tones-deep-marine", group: "Jewel tones", name: "Deep Marine", z: [0.0, 5.0, -0.8, 0.0], palette: ["#030a2a", "#0a1a55", "#16348c", "#3c68d0", "#90b4ff"], shader: "s11" },
    Mode { id: "jewel-tones-royal-plum", group: "Jewel tones", name: "Royal Plum", z: [0.0, 9.0, 0.35, 0.0], palette: ["#150524", "#2c0e48", "#4c2878", "#8a58c4", "#d0a8f8"], shader: "s11" },
    Mode { id: "jewel-tones-garnet", group: "Jewel tones", name: "Garnet", z: [0.0, 13.0, -0.65, 0.0], palette: ["#1c0206", "#42060f", "#7c0e20", "#c82c48", "#ff8494"], shader: "s11" },
    Mode { id: "jewel-tones-marigold", group: "Jewel tones", name: "Marigold", z: [0.0, 17.0, 1.2, 0.0], palette: ["#241203", "#4a2804", "#80500c", "#e09c3c", "#ffd88c"], shader: "s11" },
    Mode { id: "jewel-tones-lagoon", group: "Jewel tones", name: "Lagoon", z: [0.0, 21.0, 0.75, 0.0], palette: ["#011c20", "#04383e", "#0a5c64", "#249c9c", "#80e4d8"], shader: "s11" },
    Mode { id: "jewel-tones-twilight-iris", group: "Jewel tones", name: "Twilight Iris", z: [0.0, 25.0, 0.5, 0.0], palette: ["#0a0728", "#1a1250", "#342a80", "#6c5cd0", "#b8acff"], shader: "s11" },
    Mode { id: "jewel-tones-obsidian", group: "Jewel tones", name: "Obsidian", z: [0.0, 29.0, -0.7, 0.0], palette: ["#020203", "#0c0d10", "#1a1c22", "#3c404c", "#80869a"], shader: "s11" },
    Mode { id: "liquid-chrome-opal-spill", group: "Liquid chrome", name: "Opal Spill", z: [0.0, 1.0, 1.6, 0.0], palette: ["#b8c4f4", "#e4c4f4", "#fcd4ec", "#c4e8fc", "#ffffff"], shader: "s12" },
    Mode { id: "liquid-chrome-violet-mercury", group: "Liquid chrome", name: "Violet Mercury", z: [0.0, 4.0, 2.1, 0.0], palette: ["#8a80c8", "#aa9cf0", "#c8bcfc", "#e4dcff", "#ffffff"], shader: "s12" },
    Mode { id: "liquid-chrome-flamingo-foil", group: "Liquid chrome", name: "Flamingo Foil", z: [0.0, 7.0, 1.9, 0.0], palette: ["#d83c84", "#f472ac", "#fca4cc", "#ffd0e8", "#ffffff"], shader: "s12" },
    Mode { id: "liquid-chrome-glacier-foil", group: "Liquid chrome", name: "Glacier Foil", z: [0.0, 10.0, 2.2, 0.0], palette: ["#6c80ac", "#98b8ec", "#bcd8fc", "#dcf0ff", "#ffffff"], shader: "s12" },
    Mode { id: "liquid-chrome-quicksilver", group: "Liquid chrome", name: "Quicksilver", z: [0.0, 13.0, 2.0, 0.0], palette: ["#4c525c", "#8c929e", "#b8bec8", "#dce0e6", "#ffffff"], shader: "s12" },
    Mode { id: "liquid-chrome-candy-melt", group: "Liquid chrome", name: "Candy Melt", z: [0.0, 16.0, 1.5, 0.0], palette: ["#f490c8", "#fcb4e0", "#d0c8fc", "#b8ecfc", "#fff4fc"], shader: "s12" },
    Mode { id: "liquid-chrome-mint-mirage", group: "Liquid chrome", name: "Mint Mirage", z: [0.0, 19.0, 2.0, 0.0], palette: ["#48a8b4", "#84dce4", "#b4f0f4", "#dcfcf8", "#ffffff"], shader: "s12" },
    Mode { id: "liquid-chrome-prism-taffy", group: "Liquid chrome", name: "Prism Taffy", z: [0.0, 22.0, 1.4, 0.0], palette: ["#b898f4", "#fcb8e4", "#fce4c0", "#b4f4ec", "#ffffff"], shader: "s12" },
];

pub const GROUPS: &[&str] = &["Built-in", "Kept favorites", "Sculpted light", "Grain haze", "Light grid", "Jewel tones", "Liquid chrome"];

pub const PRESET_NAMES: &[&str] = &["Original", "Sunset", "Aurora", "Ocean", "Mono", "Ember"];

pub const PRESETS: &[(&str, [&str; 5])] = &[
    ("Original", ["#121d42", "#23416f", "#434e70", "#817288", "#f7edee"]),
    ("Sunset", ["#240b32", "#6a1b5c", "#b4476f", "#ef9a7e", "#fff0dc"]),
    ("Aurora", ["#041d27", "#0a4a52", "#168066", "#78cfa8", "#e9fcf1"]),
    ("Ocean", ["#06122f", "#0c3f77", "#1b7fb0", "#6fcbd3", "#eef9ff"]),
    ("Mono", ["#111214", "#2d3138", "#565c66", "#999ea6", "#f3f3f4"]),
    ("Ember", ["#2a0509", "#6e1216", "#a93d17", "#e58e24", "#ffedc4"]),
];

pub const RESOLUTIONS: &[&str] = &["native", "1920x1080", "2560x1440", "3840x2160"];
pub const QUALITIES: &[u32] = &[360, 540, 900];
pub const RATES: &[u32] = &[24, 30, 60, 120, 0];

/// The whole animation: what draws, in which colours, and how it is rendered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Wall {
    /// `none`, `brushed-light`, or one of `MODES`.
    pub mode: String,
    /// `Default` (the mode's own palette), `Custom`, or one of `PRESET_NAMES`.
    pub preset: String,
    /// Darkest first, brightest last.
    pub colors: [String; 5],
    pub cycle: bool,
    pub seed: u32,
    pub resolution: String,
    pub quality: u32,
    pub fps: u32,
    pub speed: f64,
    pub intensity: f64,
    pub soft: f64,
    pub detail: f64,
    pub contrast: f64,
    pub glow: f64,
    pub paused: bool,
}

impl Default for Wall {
    fn default() -> Self {
        Self {
            mode: "none".to_owned(),
            preset: "Default".to_owned(),
            colors: stop_strings(palette_for("none")),
            cycle: false,
            seed: 7,
            resolution: "native".to_owned(),
            quality: 540,
            fps: 30,
            speed: 1.0,
            intensity: 1.0,
            soft: 1.0,
            detail: 40.0,
            contrast: 1.0,
            glow: 1.0,
            paused: false,
        }
    }
}

fn stop_strings(stops: [&'static str; 5]) -> [String; 5] {
    stops.map(str::to_owned)
}

/// The mode's own palette, which is what `Default` means in the preset list.
pub fn palette_for(mode: &str) -> [&'static str; 5] {
    MODES
        .iter()
        .find(|item| item.id == mode)
        .map(|item| item.palette)
        .unwrap_or(PRESETS[0].1)
}

pub fn preset(name: &str) -> Option<[&'static str; 5]> {
    PRESETS.iter().find(|(id, _)| *id == name).map(|(_, stops)| *stops)
}

pub fn mode_name(mode: &str) -> String {
    if mode == "brushed-light" {
        return "Brushed Light".to_owned();
    }
    MODES
        .iter()
        .find(|item| item.id == mode)
        .map(|item| item.name.to_owned())
        .unwrap_or_else(|| mode.to_owned())
}

pub fn mode_group(mode: &str) -> &'static str {
    MODES.iter().find(|item| item.id == mode).map(|item| item.group).unwrap_or("Built-in")
}

/// A copy of `stops` with one stop replaced.
pub fn with_stop(stops: &[String; 5], index: usize, value: &str) -> [String; 5] {
    let mut next = stops.clone();
    if index < 5 {
        next[index] = value.to_owned();
    }
    next
}

pub fn is_hex(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn read_stops(raw: &[String; 5]) -> Option<[String; 5]> {
    raw.iter().all(|stop| is_hex(stop)).then(|| raw.clone())
}

fn clamp_wall(wall: &Wall) -> Wall {
    let mode = if wall.mode == "brushed-light" || MODES.iter().any(|item| item.id == wall.mode) {
        wall.mode.clone()
    } else {
        "none".to_owned()
    };
    let preset = if wall.preset == "Custom" || wall.preset == "Default" || preset(&wall.preset).is_some() {
        wall.preset.clone()
    } else {
        "Default".to_owned()
    };
    let colors = read_stops(&wall.colors).unwrap_or_else(|| stop_strings(palette_for(&mode)));
    Wall {
        mode,
        preset,
        colors,
        cycle: wall.cycle,
        seed: wall.seed.min(999),
        resolution: if RESOLUTIONS.contains(&wall.resolution.as_str()) { wall.resolution.clone() } else { "native".to_owned() },
        quality: if QUALITIES.contains(&wall.quality) { wall.quality } else { 540 },
        fps: if RATES.contains(&wall.fps) { wall.fps } else { 30 },
        speed: wall.speed.clamp(0.0, 3.0),
        intensity: wall.intensity.clamp(0.0, 2.0),
        soft: wall.soft.clamp(0.4, 1.8),
        detail: wall.detail.clamp(10.0, 60.0),
        contrast: wall.contrast.clamp(0.6, 1.6),
        glow: wall.glow.clamp(0.3, 1.7),
        paused: wall.paused,
    }
}

const GLOBAL: &str = "opencode.global.dat";
const V3: &str = "settings.v3";
const SECTION: &str = "wall";

pub fn load_wall() -> Wall {
    let stored = storage::read_json(GLOBAL, V3)
        .and_then(|v3| v3.get(SECTION).cloned())
        .and_then(|section| serde_json::from_value::<Wall>(section).ok());
    stored.map(|wall| clamp_wall(&wall)).unwrap_or_default()
}

pub fn save_wall(wall: &Wall) {
    let Ok(value) = serde_json::to_value(clamp_wall(wall)) else { return };
    storage::update_json(GLOBAL, V3, |v3| {
        v3.insert(SECTION.to_owned(), value);
    });
}

/// True while an animated wall is the background.
pub fn wall_on(wall: &Wall) -> bool {
    wall.mode != "none"
}

/// The palette a chosen preset or the mode itself gives, written as owned stops.
pub fn colors_for(wall: &Wall) -> [String; 5] {
    match preset(&wall.preset) {
        Some(stops) => stop_strings(stops),
        None => stop_strings(palette_for(&wall.mode)),
    }
}

/// What the settings page needs to list beside the built-in flow: every look, grouped as the collection groups them.
pub fn grouped() -> Vec<(&'static str, Vec<&'static Mode>)> {
    let mut out: Vec<(&'static str, Vec<&'static Mode>)> = Vec::new();
    for group in GROUPS {
        let items: Vec<&'static Mode> = MODES.iter().filter(|item| item.group == *group).collect();
        if !items.is_empty() {
            out.push((group, items));
        }
    }
    out
}

/// A mode id to its own row in `MODES`, for the page's mode picker and the wall's shader lookup.
pub fn mode(id: &str) -> Option<&'static Mode> {
    MODES.iter().find(|item| item.id == id)
}
