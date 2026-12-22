use std::collections::BTreeMap;
use std::f32::consts::FRAC_PI_2;
use std::sync::{Arc, Mutex, OnceLock};

use opencode_ambience::{Layer, LayerKind, Prop, PropKind, SceneDoc, painted};
use rune::{Color, El, ElementShader, ShaderSpec, SurfaceFit, TextStyle, col, el, row, text};

const PARALLAX: f32 = 26.0;
const STAR_DOTS: u32 = 160;
const STAR_ALPHA: u8 = 190;

/// What the scene needs from the window: its size, the pointer shift the shell tracked, and the two
/// colours the HUD chips draw in.
pub struct Look {
    pub size: [f32; 2],
    pub shift: [f32; 2],
    pub ink: Color,
    pub chip: Color,
}

/// The multi-layer background: painted layers back to front, the decorative props above them, and
/// the HUD readouts on top. Nothing here touches the pointer, so the window keeps every press.
pub fn layer(scene: &SceneDoc, hud: &[(String, String)], look: &Look) -> Option<El> {
    let layers = painted(scene);
    if layers.is_empty() && scene.props.is_empty() && hud.is_empty() {
        return None;
    }

    let mut root = el().key("scene-root").absolute(0.0, 0.0).w_full().h_full().a11y_hidden();
    for entry in &layers {
        root = root.child(paint(entry, look));
    }
    for entry in &scene.props {
        root = root.child(prop(entry, look));
    }
    if !hud.is_empty() {
        root = root.child(hud_row(hud, look));
    }
    Some(root)
}

fn paint(entry: &Layer, look: &Look) -> El {
    let dx = look.shift[0] * entry.depth as f32 * PARALLAX;
    let dy = look.shift[1] * entry.depth as f32 * PARALLAX;
    let w = look.size[0].max(1.0);
    let h = look.size[1].max(1.0);
    let mut box_ = el()
        .key(format!("scene-layer-{}", entry.id))
        .absolute(dx, dy)
        .w_full()
        .h_full()
        .opacity(entry.opacity as f32)
        .blur(entry.blur as f32);
    if entry.kind == LayerKind::Gradient {
        box_ = box_.linear_gradient(FRAC_PI_2, ramp(entry));
    }
    let mut fill = el()
        .key(format!("scene-fill-{}", entry.id))
        .absolute(-w * 0.02, -h * 0.02)
        .w(w * 1.04)
        .h(h * 1.04);
    fill = match entry.kind {
        LayerKind::Particles => fill.pixels_fit(&stars(entry, w, h), SurfaceFit::Fill),
        LayerKind::Scene => match shader_body(entry) {
            Some(body) => fill.shader(
                ElementShader::new(ShaderSpec::new(body))
                    .clock(true)
                    .uniform_vec4([1.0, 1.0, 0.0, 0.0])
                    .uniform_vec4(stop4(0))
                    .uniform_vec4(stop4(1))
                    .uniform_vec4(stop4(2))
                    .uniform_vec4(stop4(3))
                    .uniform_vec4(stop4(4))
                    .uniform_vec4([0.0; 4])
                    .uniform_vec4([0.0, 0.0, 0.0, 0.0]),
            ),
            None => fill.linear_gradient(FRAC_PI_2, ramp(entry)),
        },
        _ => fill.linear_gradient(FRAC_PI_2, ramp(entry)),
    };
    box_.child(fill)
}

/// The five stops the shader ramp reads, spread across the layer's own gradient.
fn stop4(slot: usize) -> [f32; 4] {
    let stops = ATMOSPHERE[slot];
    [stops.0, stops.1, stops.2, 1.0]
}

const ATMOSPHERE: [(f32, f32, f32); 5] =
    [(0.03, 0.04, 0.09), (0.06, 0.10, 0.20), (0.11, 0.15, 0.27), (0.16, 0.22, 0.37), (0.24, 0.32, 0.50)];

fn shader_body(entry: &Layer) -> Option<&'static str> {
    let _ = entry;
    opencode_ambience::wall::shaders::source("s1")
}

fn ramp(entry: &Layer) -> Vec<(f32, Color)> {
    let stops = entry.gradient.clone().unwrap_or_default();
    let parsed: Vec<Color> = stops.iter().filter_map(|value| rune::color::hex(value)).collect();
    if parsed.is_empty() {
        return vec![(0.0, Color::BLACK), (1.0, Color::BLACK)];
    }
    if parsed.len() == 1 {
        return vec![(0.0, parsed[0]), (1.0, parsed[0])];
    }
    let last = (parsed.len() - 1) as f32;
    parsed.into_iter().enumerate().map(|(index, color)| (index as f32 / last, color)).collect()
}

fn prop(entry: &Prop, look: &Look) -> El {
    let size = entry.size.max(8.0) as f32;
    let style = TextStyle::new(size, 460.0);
    let glyph = match entry.kind {
        PropKind::Shape => "◆".to_owned(),
        _ => entry.text.clone().unwrap_or_else(|| "✦".to_owned()),
    };
    el()
        .key(format!("scene-prop-{}", entry.id))
        .absolute(look.size[0] * entry.x as f32 - size / 2.0, look.size[1] * entry.y as f32 - size / 2.0)
        .w(size * 1.4)
        .h(size * 1.4)
        .center()
        .opacity(1.0)
        .child(text(glyph).font(style).color(look.ink))
}

fn hud_row(hud: &[(String, String)], look: &Look) -> El {
    row()
        .key("scene-hud")
        .absolute(16.0, (look.size[1] - 44.0).max(0.0))
        .gap(8.0)
        .children(hud.iter().map(|(label, value)| {
            let label = label.clone();
            let value = value.clone();
            row()
                .key(format!("scene-hud-{label}"))
                .h(22.0)
                .padding(6.0)
                .gap(6.0)
                .center_y()
                .radius(11.0)
                .fill(look.chip)
                .child(text(label).font(TextStyle::new(11.0, 480.0)).color(look.ink.alpha(0.72)))
                .child(text(value).font(TextStyle::new(11.0, 620.0).features("\"tnum\"")).color(look.ink))
        }))
}

/// The generated star field, one per seed and size: a small RGBA sheet stretched over the window.
fn stars(entry: &Layer, w: f32, h: f32) -> Arc<rune::Pixels> {
    let width = (w / 6.0).clamp(120.0, 420.0) as u32;
    let height = (h / 6.0).clamp(68.0, 260.0) as u32;
    let key = (width as u64) << 40 | (height as u64) << 8 | (entry.opacity * 255.0) as u64;
    let cache = STARS.get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(found) = map.get(&key) {
            return found.clone();
        }
    }
    let made = Arc::new(star_sheet(width, height));
    if let Ok(mut map) = cache.lock() {
        map.insert(key, made.clone());
    }
    made
}

static STARS: OnceLock<Mutex<BTreeMap<u64, Arc<rune::Pixels>>>> = OnceLock::new();

fn star_sheet(width: u32, height: u32) -> rune::Pixels {
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    let mut state: u32 = 0x9e37_79b9;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    };
    let count = STAR_DOTS.min(width * height / 24);
    for _ in 0..count {
        let x = next() % width.max(1);
        let y = next() % height.max(1);
        let bright = 90 + (next() % 150) as u8;
        for (ox, oy, alpha) in [(0i32, 0i32, bright.min(STAR_ALPHA)), (1, 0, bright / 3), (0, 1, bright / 3)] {
            let px = x as i32 + ox;
            let py = y as i32 + oy;
            if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                continue;
            }
            let at = ((py as u32 * width + px as u32) * 4) as usize;
            rgba[at] = 255;
            rgba[at + 1] = 255;
            rgba[at + 2] = 255;
            rgba[at + 3] = alpha;
        }
    }
    rune::Pixels::from_shared(width, height, Arc::from(rgba))
}
