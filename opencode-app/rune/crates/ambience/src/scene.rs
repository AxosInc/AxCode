//! The multi-layer background as data: a stack of layers, the decorative props the user drags
//! around, the optional HUD widgets and the snap grid they all obey.
//!
//! The document is plain JSON so it can be exported, imported and stored as-is. Every mutator
//! returns a new document and leaves the old one alone, and every reader tolerates a document
//! written by an older build (`packages/app/src/ambience/scene/layers.ts`).

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::contract::{DEPTH, DEFAULT_SNAP, HudWidget, LayerKind, OPACITY, PropKind, SNAP, hud_widget};

/// One painted layer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layer {
    pub id: String,
    pub kind: LayerKind,
    /// Paint order, lowest first. Always renumbered to `0..n-1` by [`normalize`].
    pub z: f64,
    pub opacity: f64,
    /// Parallax multiplier: 0 pins the layer to the window, 1 tracks the scroll.
    pub depth: f64,
    /// `layer://<id>` for stored bytes, a URL, or a named generated scene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Stops for a `Gradient` layer, top to bottom.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<Vec<String>>,
    pub blur: f64,
    pub locked: bool,
    pub visible: bool,
}

impl Layer {
    /// A layer with the page's defaults, before [`normalize`] clamps and renumbers it.
    pub fn new(id: impl Into<String>, kind: LayerKind) -> Self {
        Self {
            id: id.into(),
            kind,
            z: 0.0,
            opacity: 1.0,
            depth: 0.2,
            source: None,
            gradient: None,
            blur: 0.0,
            locked: false,
            visible: true,
        }
    }
}

/// One decoration the user drags onto the scene.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prop {
    pub id: String,
    pub kind: PropKind,
    /// Position across the scene, 0 at the start edge and 1 at the end edge.
    pub x: f64,
    pub y: f64,
    /// Size in points, so a prop keeps its look across window sizes.
    pub size: f64,
    pub rotation: f64,
    pub z: f64,
    pub locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl Prop {
    pub fn new(id: impl Into<String>, kind: PropKind) -> Self {
        Self { id: id.into(), kind, x: 0.5, y: 0.5, size: 48.0, rotation: 0.0, z: 0.0, locked: false, text: None }
    }
}

/// The whole stored layout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneDoc {
    pub version: u32,
    pub layers: Vec<Layer>,
    pub props: Vec<Prop>,
    /// Widget names are read as strings and filtered, so one stale name in a saved document cannot
    /// discard the whole scene.
    #[serde(deserialize_with = "read_hud", serialize_with = "write_hud")]
    pub hud: Vec<HudWidget>,
    pub snap: f64,
}

fn read_hud<'de, D: Deserializer<'de>>(reader: D) -> Result<Vec<HudWidget>, D::Error> {
    let names = Vec::<String>::deserialize(reader)?;
    Ok(names.iter().filter_map(|name| hud_widget(name)).collect())
}

fn write_hud<S: Serializer>(hud: &[HudWidget], writer: S) -> Result<S::Ok, S::Error> {
    writer.collect_seq(hud.iter().map(|widget| widget.name()))
}

impl Default for SceneDoc {
    fn default() -> Self {
        Self { version: 1, layers: Vec::new(), props: Vec::new(), hud: Vec::new(), snap: DEFAULT_SNAP }
    }
}

/// An empty layout.
pub fn empty_scene() -> SceneDoc {
    SceneDoc::default()
}

/// Renumbers layers and props so their `z` is a dense `0..n-1` in the order they paint, and clamps
/// every number a hand-edited document could have pushed out of range.
pub fn normalize(scene: &SceneDoc) -> SceneDoc {
    SceneDoc {
        version: 1,
        layers: ordered(&scene.layers)
            .into_iter()
            .map(|layer| Layer {
                opacity: in_range(OPACITY, layer.opacity),
                depth: in_range(DEPTH, layer.depth),
                blur: layer.blur.max(0.0),
                ..layer
            })
            .collect(),
        props: ordered(&scene.props)
            .into_iter()
            .map(|prop| Prop { x: in_range(OPACITY, prop.x), y: in_range(OPACITY, prop.y), size: prop.size.max(8.0), ..prop })
            .collect(),
        hud: dedup(&scene.hud),
        snap: scene.snap,
    }
}

/// Sorted by paint order, then renumbered. A stable sort, so equal `z` keeps the document's order.
fn ordered<T: Clone + Z>(items: &[T]) -> Vec<T> {
    let mut indexed: Vec<(usize, &T)> = items.iter().enumerate().collect();
    indexed.sort_by(|(left_index, left), (right_index, right)| {
        left.z().partial_cmp(&right.z()).unwrap_or(std::cmp::Ordering::Equal).then(left_index.cmp(right_index))
    });
    indexed.into_iter().enumerate().map(|(position, (_, item))| item.clone().with_z(position as f64)).collect()
}

fn dedup(widgets: &[HudWidget]) -> Vec<HudWidget> {
    let mut seen: Vec<HudWidget> = Vec::with_capacity(widgets.len());
    for widget in widgets {
        if !seen.contains(widget) {
            seen.push(*widget);
        }
    }
    seen
}

/// The `z` a paint-order sort reads and the renumber writes.
trait Z {
    fn z(&self) -> f64;
    fn with_z(self, z: f64) -> Self;
}

impl Z for Layer {
    fn z(&self) -> f64 {
        self.z
    }
    fn with_z(mut self, z: f64) -> Self {
        self.z = z;
        self
    }
}

impl Z for Prop {
    fn z(&self) -> f64 {
        self.z
    }
    fn with_z(mut self, z: f64) -> Self {
        self.z = z;
        self
    }
}

/// Adds a layer at the front and renumbers.
pub fn add_layer(scene: &SceneDoc, next: Layer) -> SceneDoc {
    let mut layers = scene.layers.clone();
    layers.push(Layer { z: layers.len() as f64, ..next });
    normalize(&SceneDoc { layers, ..scene.clone() })
}

/// Adds a prop at the front and renumbers.
pub fn add_prop(scene: &SceneDoc, next: Prop) -> SceneDoc {
    let mut props = scene.props.clone();
    props.push(Prop { z: props.len() as f64, ..next });
    normalize(&SceneDoc { props, ..scene.clone() })
}

pub fn remove_layer(scene: &SceneDoc, id: &str) -> SceneDoc {
    let layers = scene.layers.iter().filter(|layer| layer.id != id).cloned().collect();
    normalize(&SceneDoc { layers, ..scene.clone() })
}

pub fn remove_prop(scene: &SceneDoc, id: &str) -> SceneDoc {
    let props = scene.props.iter().filter(|prop| prop.id != id).cloned().collect();
    normalize(&SceneDoc { props, ..scene.clone() })
}

/// Changes one layer in place, then clamps and renumbers the whole document.
pub fn update_layer(scene: &SceneDoc, id: &str, patch: impl FnOnce(&mut Layer)) -> SceneDoc {
    let mut patch = Some(patch);
    let layers = scene
        .layers
        .iter()
        .cloned()
        .map(|mut layer| {
            if layer.id == id
                && let Some(run) = patch.take()
            {
                run(&mut layer);
            }
            layer
        })
        .collect();
    normalize(&SceneDoc { layers, ..scene.clone() })
}

/// Changes one prop in place, then clamps and renumbers the whole document.
pub fn update_prop(scene: &SceneDoc, id: &str, patch: impl FnOnce(&mut Prop)) -> SceneDoc {
    let mut patch = Some(patch);
    let props = scene
        .props
        .iter()
        .cloned()
        .map(|mut prop| {
            if prop.id == id
                && let Some(run) = patch.take()
            {
                run(&mut prop);
            }
            prop
        })
        .collect();
    normalize(&SceneDoc { props, ..scene.clone() })
}

/// Moves a layer one step toward the front (`up`) or the back. A locked layer stays where it is.
pub fn move_layer(scene: &SceneDoc, id: &str, up: bool) -> SceneDoc {
    let Some(current) = scene.layers.iter().find(|layer| layer.id == id) else { return scene.clone() };
    if current.locked {
        return scene.clone();
    }
    let sorted = ordered(&scene.layers);
    let Some(index) = sorted.iter().position(|layer| layer.id == id) else { return scene.clone() };
    let Some(target) = (if up { index.checked_add(1) } else { index.checked_sub(1) }) else { return scene.clone() };
    if target >= sorted.len() {
        return scene.clone();
    }
    let mut swapped = sorted;
    swapped.swap(index, target);
    normalize(&SceneDoc { layers: swapped, ..scene.clone() })
}

/// Rounds a scene-relative position to the grid, expressed as a fraction so the grid stays square on
/// any width.
pub fn snap_position(x: f64, y: f64, grid: f64, width: f64, height: f64) -> (f64, f64) {
    if grid <= 0.0 || width <= 0.0 || height <= 0.0 {
        return (in_range(OPACITY, x), in_range(OPACITY, y));
    }
    (
        in_range(OPACITY, (x * width / grid).round() * grid / width),
        in_range(OPACITY, (y * height / grid).round() * grid / height),
    )
}

/// The document as the page writes it out.
pub fn export_scene(scene: &SceneDoc) -> String {
    serde_json::to_string_pretty(&normalize(scene)).unwrap_or_else(|_| "{}".to_owned())
}

/// Reads a document written by [`export_scene`], or by a user's hand.
///
/// `None` means the document could not be read at all, so the caller keeps the scene it already has.
/// A readable document has every number clamped, so a hand-edited value cannot reach the renderer as
/// an infinite position or a negative opacity.
pub fn import_scene(text: &str) -> Option<SceneDoc> {
    let parsed: Value = serde_json::from_str(text).ok()?;
    if parsed.get("version").and_then(Value::as_u64) != Some(1) {
        return None;
    }
    let mut scene: SceneDoc = serde_json::from_value(parsed).ok()?;
    // A grid that is not one of the four the page offers is the document's own business; the stored
    // one was never checked, so it falls back rather than failing the import.
    if !SNAP.contains(&scene.snap) {
        scene.snap = DEFAULT_SNAP;
    }
    Some(normalize(&scene))
}

/// The layers the renderer paints this frame, back to front, skipping hidden ones.
pub fn painted(scene: &SceneDoc) -> Vec<Layer> {
    ordered(&scene.layers).into_iter().filter(|layer| layer.visible && layer.opacity > 0.0).collect()
}

fn in_range(range: [f64; 2], value: f64) -> f64 {
    let [low, high] = range;
    if value.is_finite() { value.clamp(low, high) } else { low }
}
