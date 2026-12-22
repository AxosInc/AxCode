//! Constants and shapes shared by the ambience engine: the weather modes, the one-click presets, the
//! numeric limits every dial is clamped to, the pet roster ids and the scene-layer kinds.
//!
//! The whole file is `packages/app/src/ambience/contract.ts` as Rust. Nothing here touches a
//! renderer or a store, so the settings page, the drawing code and the persistence all agree on one
//! set of numbers.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// What falls above the composer bar. `Storm` reuses the rain renderer and adds lightning, `Fog`
/// nothing falls (`PARTICLE_MODES`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParticleMode {
    #[default]
    Snowflakes,
    Stars,
    Mixed,
    Rain,
    Drizzle,
    Fog,
    Storm,
}

/// Every mode, in the order the page's chips list them.
pub const PARTICLE_MODES: [ParticleMode; 7] = [
    ParticleMode::Snowflakes,
    ParticleMode::Stars,
    ParticleMode::Mixed,
    ParticleMode::Rain,
    ParticleMode::Drizzle,
    ParticleMode::Fog,
    ParticleMode::Storm,
];

impl ParticleMode {
    /// The stored name, also the i18n key's last segment (`settings.ambience.mode.<name>`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Snowflakes => "snowflakes",
            Self::Stars => "stars",
            Self::Mixed => "mixed",
            Self::Rain => "rain",
            Self::Drizzle => "drizzle",
            Self::Fog => "fog",
            Self::Storm => "storm",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        PARTICLE_MODES.into_iter().find(|mode| mode.name() == name)
    }

    /// Modes that draw from the top edge down to the rim (`FALLING_MODES`).
    pub fn falling(self) -> bool {
        matches!(self, Self::Snowflakes | Self::Mixed | Self::Rain | Self::Drizzle | Self::Storm)
    }

    /// Modes that sit in the atmosphere rather than falling (`STARRY_MODES`).
    pub fn starry(self) -> bool {
        matches!(self, Self::Stars | Self::Mixed | Self::Fog)
    }
}

/// Every numeric control, clamped at the edge that owns it. A stored value outside a range means an
/// old build or a hand-edited config, and it is clamped rather than rejected so a scene never fails
/// to load (`LIMITS`).
pub const SIZE: [f64; 2] = [0.5, 6.0];
/// Particles per 1000 square points of the composer band, rounded by the renderer.
pub const DENSITY: [f64; 2] = [0.0, 12.0];
/// Fall speed in points per second, before the mode's own multiplier.
pub const SPEED: [f64; 2] = [4.0, 640.0];
/// Horizontal wind in points per second, negative drifting left.
pub const WIND: [f64; 2] = [-320.0, 320.0];
/// Snow accumulated along the top rim, in points of height. A thin drift, never a bank.
pub const BUILDUP: [f64; 2] = [0.0, 14.0];
/// How far above the composer the weather starts, in points.
pub const BAND: [f64; 2] = [60.0, 380.0];
/// Redraw budget for the whole band, in milliseconds per frame.
pub const FRAME: [f64; 2] = [8.0, 64.0];

/// Which [`LIMITS`] row a value belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitKey {
    Size,
    Density,
    Speed,
    Wind,
    Buildup,
    Band,
    Frame,
}

impl LimitKey {
    pub fn range(self) -> [f64; 2] {
        match self {
            Self::Size => SIZE,
            Self::Density => DENSITY,
            Self::Speed => SPEED,
            Self::Wind => WIND,
            Self::Buildup => BUILDUP,
            Self::Band => BAND,
            Self::Frame => FRAME,
        }
    }
}

/// Where a value lands after clamping, so a corrupt or hand-edited value never reaches the renderer.
pub fn clamp(key: LimitKey, value: f64) -> f64 {
    let [low, high] = key.range();
    if value.is_finite() { value.clamp(low, high) } else { low }
}

/// Whether the caret pushes particles away or pulls them in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorMode {
    #[default]
    Repel,
    Attract,
}

impl CursorMode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Repel => "repel",
            Self::Attract => "attract",
        }
    }

    pub fn parse(name: &str) -> Self {
        if name == "attract" { Self::Attract } else { Self::Repel }
    }
}

/// The tunables a preset writes, and the ones the dials read (`WeatherTuning`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WeatherTuning {
    pub mode: ParticleMode,
    pub size: f64,
    pub density: f64,
    pub speed: f64,
    pub wind: f64,
    pub buildup: f64,
    /// How far above the composer the weather starts, in points.
    pub band: f64,
    /// How fast the rim pile grows, in points per second while the composer is idle.
    pub accumulation: f64,
    /// Wind gust per keystroke per second of typing, so fast typing pushes the field around.
    pub gust: f64,
    /// Radius in points around the caret that pushes particles away.
    pub cursor: f64,
    pub cursor_mode: CursorMode,
    /// Whether focusing or typing collapses the pile.
    pub collapse_on_focus: bool,
    /// Whether a storm flashes on a long running generation.
    pub lightning: bool,
}

impl Default for WeatherTuning {
    fn default() -> Self {
        Self {
            mode: ParticleMode::Snowflakes,
            size: 1.5,
            density: 5.5,
            speed: 42.0,
            wind: 6.0,
            buildup: 4.0,
            band: 95.0,
            accumulation: 1.6,
            gust: 40.0,
            cursor: 64.0,
            cursor_mode: CursorMode::Repel,
            collapse_on_focus: true,
            lightning: true,
        }
    }
}

/// The whole tuning with every number clamped, ready for the renderer.
pub fn clamp_weather(weather: &WeatherTuning) -> WeatherTuning {
    WeatherTuning {
        mode: weather.mode,
        size: clamp(LimitKey::Size, weather.size),
        density: clamp(LimitKey::Density, weather.density),
        speed: clamp(LimitKey::Speed, weather.speed),
        wind: clamp(LimitKey::Wind, weather.wind),
        buildup: clamp(LimitKey::Buildup, weather.buildup),
        band: clamp(LimitKey::Band, weather.band),
        accumulation: weather.accumulation.max(0.0),
        gust: weather.gust.max(0.0),
        cursor: weather.cursor.max(0.0),
        cursor_mode: weather.cursor_mode,
        collapse_on_focus: weather.collapse_on_focus,
        lightning: weather.lightning,
    }
}

/// One-click scenes. Every field of [`WeatherTuning`] is present so a preset fully replaces the
/// tuning (`PRESETS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PresetId {
    CozyMidnightSnow,
    Blizzard,
    StarlightDrift,
    CalmFrost,
    RainyNight,
}

/// Every preset, in the order the page lists them.
pub const PRESET_IDS: [PresetId; 5] = [
    PresetId::CozyMidnightSnow,
    PresetId::Blizzard,
    PresetId::StarlightDrift,
    PresetId::CalmFrost,
    PresetId::RainyNight,
];

impl PresetId {
    /// The stored name, also the i18n key's last segment (`settings.ambience.preset.<name>`).
    pub fn name(self) -> &'static str {
        match self {
            Self::CozyMidnightSnow => "cozy-midnight-snow",
            Self::Blizzard => "blizzard",
            Self::StarlightDrift => "starlight-drift",
            Self::CalmFrost => "calm-frost",
            Self::RainyNight => "rainy-night",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        PRESET_IDS.into_iter().find(|id| id.name() == name)
    }

    /// The tuning this preset writes in full.
    pub fn tuning(self) -> WeatherTuning {
        match self {
            Self::CozyMidnightSnow => WeatherTuning {
                mode: ParticleMode::Snowflakes,
                size: 1.5,
                density: 5.5,
                speed: 42.0,
                wind: 6.0,
                buildup: 4.0,
                band: 95.0,
                accumulation: 1.6,
                gust: 40.0,
                cursor: 64.0,
                cursor_mode: CursorMode::Repel,
                collapse_on_focus: true,
                lightning: false,
            },
            Self::Blizzard => WeatherTuning {
                mode: ParticleMode::Storm,
                size: 3.6,
                density: 11.0,
                speed: 220.0,
                wind: -170.0,
                buildup: 9.0,
                band: 140.0,
                accumulation: 4.0,
                gust: 120.0,
                cursor: 96.0,
                cursor_mode: CursorMode::Repel,
                collapse_on_focus: true,
                lightning: true,
            },
            Self::StarlightDrift => WeatherTuning {
                mode: ParticleMode::Stars,
                size: 1.6,
                density: 4.4,
                speed: 14.0,
                wind: 3.0,
                buildup: 0.0,
                band: 110.0,
                accumulation: 0.0,
                gust: 0.0,
                cursor: 40.0,
                cursor_mode: CursorMode::Attract,
                collapse_on_focus: false,
                lightning: false,
            },
            Self::CalmFrost => WeatherTuning {
                mode: ParticleMode::Mixed,
                size: 1.4,
                density: 1.6,
                speed: 18.0,
                wind: 0.0,
                buildup: 3.0,
                band: 80.0,
                accumulation: 0.9,
                gust: 12.0,
                cursor: 48.0,
                cursor_mode: CursorMode::Repel,
                collapse_on_focus: true,
                lightning: false,
            },
            Self::RainyNight => WeatherTuning {
                mode: ParticleMode::Rain,
                size: 1.8,
                density: 8.0,
                speed: 320.0,
                wind: -22.0,
                buildup: 2.0,
                band: 70.0,
                accumulation: 0.6,
                gust: 24.0,
                cursor: 56.0,
                cursor_mode: CursorMode::Repel,
                collapse_on_focus: true,
                lightning: false,
            },
        }
    }
}

/// The ten companions, in the order the settings page lists them (`PET_IDS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PetId {
    Snowman,
    BlockBot,
    PixelCat,
    SnowFox,
    LittleGhost,
    MiniGolem,
    Crab,
    NightOwl,
    MiniDragon,
    Slime,
}

pub const PET_IDS: [PetId; 10] = [
    PetId::Snowman,
    PetId::BlockBot,
    PetId::PixelCat,
    PetId::SnowFox,
    PetId::LittleGhost,
    PetId::MiniGolem,
    PetId::Crab,
    PetId::NightOwl,
    PetId::MiniDragon,
    PetId::Slime,
];

impl PetId {
    pub fn name(self) -> &'static str {
        match self {
            Self::Snowman => "snowman",
            Self::BlockBot => "block-bot",
            Self::PixelCat => "pixel-cat",
            Self::SnowFox => "snow-fox",
            Self::LittleGhost => "little-ghost",
            Self::MiniGolem => "mini-golem",
            Self::Crab => "crab",
            Self::NightOwl => "night-owl",
            Self::MiniDragon => "mini-dragon",
            Self::Slime => "slime",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        PET_IDS.into_iter().find(|id| id.name() == name)
    }
}

/// Every pose a pet can hold. `Perch` is the rim-sitting rest, `Working` the long-generation state
/// (`PET_STATES`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PetState {
    Idle,
    Walk,
    Hop,
    Rest,
    Perch,
    TypingReactive,
    Working,
    Error,
    Celebrate,
    Sleep,
    Clicked,
}

pub const PET_STATES: [PetState; 11] = [
    PetState::Idle,
    PetState::Walk,
    PetState::Hop,
    PetState::Rest,
    PetState::Perch,
    PetState::TypingReactive,
    PetState::Working,
    PetState::Error,
    PetState::Celebrate,
    PetState::Sleep,
    PetState::Clicked,
];

impl PetState {
    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Walk => "walk",
            Self::Hop => "hop",
            Self::Rest => "rest",
            Self::Perch => "perch",
            Self::TypingReactive => "typing-reactive",
            Self::Working => "working",
            Self::Error => "error",
            Self::Celebrate => "celebrate",
            Self::Sleep => "sleep",
            Self::Clicked => "clicked",
        }
    }
}

/// How many companions may share the rim; beyond this they overlap into noise instead of company.
pub const PET_MIN: usize = 0;
pub const PET_MAX: usize = 6;

/// Animation speed multiplier for pet movement.
pub const PET_SPEED: [f64; 2] = [0.25, 3.0];

/// The tunables the Pets page writes (`PetsTuning`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PetsTuning {
    pub enabled: bool,
    /// The companions the user picked, in roster order. An empty list means none share the rim.
    pub chosen: Vec<PetId>,
    /// Animation speed multiplier applied to every pet.
    pub speed: f64,
    /// When false, a pet never wanders off on its own.
    pub roaming: bool,
    /// When false, clicks, doubles and peer greetings produce no reaction.
    pub reactions: bool,
    /// When true the pets keep animating but make no interface sound.
    pub muted: bool,
    /// Chosen colourway per pet id. A pet with no entry uses its first skin.
    pub skins: BTreeMap<String, String>,
}

impl Default for PetsTuning {
    fn default() -> Self {
        Self {
            enabled: true,
            chosen: vec![PetId::Snowman, PetId::BlockBot],
            speed: 1.0,
            roaming: true,
            reactions: true,
            muted: false,
            skins: BTreeMap::new(),
        }
    }
}

/// The pet tuning with its numbers clamped and its roster reduced to real, distinct ids in roster
/// order.
pub fn clamp_pets(pets: &PetsTuning) -> PetsTuning {
    let [low, high] = PET_SPEED;
    PetsTuning {
        chosen: PET_IDS.into_iter().filter(|id| pets.chosen.contains(id)).take(PET_MAX).collect(),
        speed: if pets.speed.is_finite() { pets.speed.clamp(low, high) } else { 1.0 },
        ..pets.clone()
    }
}

/// Whether a pet is one of the chosen companions.
pub fn is_chosen(pets: &PetsTuning, id: PetId) -> bool {
    pets.chosen.contains(&id)
}

/// Adds or removes a companion, keeping the roster order and refusing to go past the limit.
///
/// A full line-up ignores a new pick rather than dropping someone the user already chose, so a click
/// never silently removes a pet from the rim.
pub fn toggle_chosen(pets: &PetsTuning, id: PetId) -> Vec<PetId> {
    if pets.chosen.contains(&id) {
        return pets.chosen.iter().copied().filter(|current| *current != id).collect();
    }
    if pets.chosen.len() >= PET_MAX {
        return pets.chosen.clone();
    }
    PET_IDS.into_iter().filter(|current| *current == id || pets.chosen.contains(current)).collect()
}

/// The tactile layer: keystroke ripples, generation glow, completion bursts and the glass/blur/accent
/// dials (`EffectTuning`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EffectTuning {
    pub ripples: bool,
    pub glow: bool,
    pub bursts: bool,
    /// Glass panel transparency, 0 none to 1 full.
    pub glass: f64,
    /// Backdrop blur in points.
    pub blur: f64,
    /// Accent tint strength, 0 none to 1 full.
    pub accent: f64,
}

impl Default for EffectTuning {
    fn default() -> Self {
        Self { ripples: true, glow: true, bursts: true, glass: 0.35, blur: 12.0, accent: 0.7 }
    }
}

pub const GLASS: [f64; 2] = [0.0, 1.0];
pub const BLUR: [f64; 2] = [0.0, 40.0];
pub const ACCENT: [f64; 2] = [0.0, 1.0];

/// The effect tuning with every dial clamped, ready for the renderer.
pub fn clamp_effects(effects: &EffectTuning) -> EffectTuning {
    let dial = |[low, high]: [f64; 2], value: f64| if value.is_finite() { value.clamp(low, high) } else { low };
    EffectTuning {
        ripples: effects.ripples,
        glow: effects.glow,
        bursts: effects.bursts,
        glass: dial(GLASS, effects.glass),
        blur: dial(BLUR, effects.blur),
        accent: dial(ACCENT, effects.accent),
    }
}

/// Scene layer kinds. `Gradient` and `Scene` are drawn by the renderer, `Gif` and `Video` from
/// stored bytes (`LAYER_KINDS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayerKind {
    Image,
    Gif,
    Video,
    Gradient,
    Scene,
    Particles,
}

pub const LAYER_KINDS: [LayerKind; 6] =
    [LayerKind::Image, LayerKind::Gif, LayerKind::Video, LayerKind::Gradient, LayerKind::Scene, LayerKind::Particles];

impl LayerKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Gif => "gif",
            Self::Video => "video",
            Self::Gradient => "gradient",
            Self::Scene => "scene",
            Self::Particles => "particles",
        }
    }
}

/// A prop is a small decoration the user drags onto the scene. `Sticker` and `Glyph` carry an emoji
/// or short text (`PROP_KINDS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PropKind {
    Sticker,
    Glyph,
    Shape,
}

pub const PROP_KINDS: [PropKind; 3] = [PropKind::Sticker, PropKind::Glyph, PropKind::Shape];

impl PropKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Sticker => "sticker",
            Self::Glyph => "glyph",
            Self::Shape => "shape",
        }
    }
}

/// The optional small readouts that float on the scene (`HUD_WIDGETS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HudWidget {
    Cost,
    Tokens,
    Subagents,
    Jobs,
    Persona,
}

pub const HUD_WIDGETS: [HudWidget; 5] =
    [HudWidget::Cost, HudWidget::Tokens, HudWidget::Subagents, HudWidget::Jobs, HudWidget::Persona];

impl HudWidget {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cost => "cost",
            Self::Tokens => "tokens",
            Self::Subagents => "subagents",
            Self::Jobs => "jobs",
            Self::Persona => "persona",
        }
    }
}

/// Narrows a stored widget name, so a document written by an older build cannot smuggle an unknown
/// one through.
pub fn hud_widget(name: &str) -> Option<HudWidget> {
    HUD_WIDGETS.into_iter().find(|widget| widget.name() == name)
}

/// Snap grid, in points.
pub const SNAP: [f64; 4] = [4.0, 8.0, 16.0, 32.0];

pub const DEFAULT_SNAP: f64 = 8.0;

pub const OPACITY: [f64; 2] = [0.0, 1.0];

/// Parallax multiplier range: 0 pins a layer to the window, 1 moves with it.
pub const DEPTH: [f64; 2] = [-1.0, 2.0];
