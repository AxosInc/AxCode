//! Where the ambience tuning and the scene live between restarts.
//!
//! Desktop keeps `ambience` and `pets` in its settings store (`packages/app/src/settings/model.tsx`,
//! the `settings.v3` section of `opencode.global.dat`), so Rune reads and writes the same section:
//! a profile seeded from Desktop arrives with its snow already falling, and Desktop sees what Rune
//! writes. Both write through `opencode_platform::storage::update_json`, which reads the whole
//! document first, so neither clobbers the other's keys.

use opencode_platform::storage;
use serde::{Deserialize, Serialize};

use crate::contract::{
    DEFAULT_SNAP, EffectTuning, HudWidget, LayerKind, PetsTuning, PresetId, PropKind, WeatherTuning, clamp_effects,
    clamp_pets, clamp_weather,
};
use crate::scene::{Layer, Prop, SceneDoc, export_scene, import_scene};

/// The document and section `features/settings/src/stored.rs` keeps the preferences in.
const GLOBAL: &str = "opencode.global.dat";
const V3: &str = "settings.v3";

/// The ambience section: whether anything draws, the calm switch that pauses movement without
/// turning it off, the weather and effect tunings, the last chosen preset, and the scene document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Ambience {
    pub enabled: bool,
    pub calm: bool,
    pub weather: WeatherTuning,
    pub effects: EffectTuning,
    /// The last chosen preset, so the page can show it as selected.
    pub preset: Option<PresetId>,
    /// The layout as [`export_scene`] wrote it; `None` until a scene is committed.
    pub scene: Option<String>,
}

impl Default for Ambience {
    fn default() -> Self {
        Self {
            enabled: true,
            calm: false,
            weather: WeatherTuning::default(),
            effects: EffectTuning::default(),
            preset: None,
            scene: None,
        }
    }
}

impl Ambience {
    /// The stored tuning with every number clamped, as the renderer and the page both read it.
    pub fn clamped(&self) -> Self {
        Self {
            weather: clamp_weather(&self.weather),
            effects: clamp_effects(&self.effects),
            ..self.clone()
        }
    }

    /// The stored layout, or an empty one, or an empty one when the stored text no longer decodes.
    pub fn scene(&self) -> SceneDoc {
        self.scene.as_deref().and_then(import_scene).unwrap_or_default()
    }

    /// Stores a layout as the exported text.
    pub fn set_scene(&mut self, scene: &SceneDoc) {
        self.scene = Some(export_scene(scene));
    }

    /// Replaces the whole tuning with a preset's, and remembers which preset it was.
    pub fn apply_preset(&mut self, id: PresetId) {
        self.weather = id.tuning();
        self.preset = Some(id);
    }

    /// Writes a whole tuning, and drops the selected preset: the dials no longer match it.
    pub fn set_weather(&mut self, weather: WeatherTuning) {
        self.weather = clamp_weather(&weather);
        if self.preset.is_some_and(|id| id.tuning() != self.weather) {
            self.preset = None;
        }
    }

    /// Changes the dials a page touched and leaves the rest alone.
    pub fn patch_weather(&mut self, patch: impl FnOnce(&mut WeatherTuning)) {
        let mut weather = self.weather.clone();
        patch(&mut weather);
        self.set_weather(weather);
    }

    pub fn patch_effects(&mut self, patch: impl FnOnce(&mut EffectTuning)) {
        let mut effects = self.effects.clone();
        patch(&mut effects);
        self.effects = clamp_effects(&effects);
    }
}

/// The page's scene chips: the layers and props the Scene section adds in one press.
pub fn stars_layer(scene: &SceneDoc) -> Layer {
    Layer { z: 0.0, opacity: 0.8, depth: 0.3, ..Layer::new(format!("stars-{}", scene.layers.len()), LayerKind::Particles) }
}

pub fn wash_layer(scene: &SceneDoc) -> Layer {
    Layer { z: 0.0, opacity: 0.9, depth: 0.1, ..Layer::new(format!("wash-{}", scene.layers.len()), LayerKind::Scene) }
}

pub fn glyph_prop(scene: &SceneDoc) -> Prop {
    Prop {
        x: 0.2,
        y: 0.2,
        size: 56.0,
        text: Some("✦".to_owned()),
        ..Prop::new(format!("glyph-{}", scene.props.len()), PropKind::Sticker)
    }
}

/// Every HUD widget, in the order the page's chips list them.
pub fn hud_widgets() -> [HudWidget; 5] {
    crate::contract::HUD_WIDGETS
}

/// The ambience section from the settings store, with its numbers clamped.
pub fn load() -> Ambience {
    let stored = storage::read_json(GLOBAL, V3)
        .and_then(|v3| v3.get("ambience").cloned())
        .and_then(|section| serde_json::from_value::<Ambience>(section).ok());
    match stored {
        Some(ambience) => ambience.clamped(),
        None => Ambience::default(),
    }
}

/// Writes the ambience section back, leaving every other section as it is.
pub fn save(ambience: &Ambience) {
    let Ok(value) = serde_json::to_value(ambience.clamped()) else { return };
    storage::update_json(GLOBAL, V3, |v3| {
        v3.insert("ambience".to_owned(), value);
    });
}

/// The pets section from the settings store, with its roster clamped to the real ids in roster order.
pub fn load_pets() -> PetsTuning {
    let stored = storage::read_json(GLOBAL, V3)
        .and_then(|v3| v3.get("pets").cloned())
        .and_then(|section| serde_json::from_value::<PetsTuning>(section).ok());
    match stored {
        Some(pets) => clamp_pets(&pets),
        None => PetsTuning::default(),
    }
}

/// Writes the pets section back, leaving every other section as it is.
pub fn save_pets(pets: &PetsTuning) {
    let Ok(value) = serde_json::to_value(clamp_pets(pets)) else { return };
    storage::update_json(GLOBAL, V3, |v3| {
        v3.insert("pets".to_owned(), value);
    });
}

/// The grid a scene snaps to, defaulted when the document has none.
pub fn snap_grid(scene: &SceneDoc) -> f64 {
    if crate::contract::SNAP.contains(&scene.snap) { scene.snap } else { DEFAULT_SNAP }
}
