use std::sync::atomic::{AtomicI32, Ordering};

use opencode_ambience::{HudWidget, hud_widgets};
use opencode_feature_ambience::scene::{Look, layer as draw};
use rune::{El, PointerEvent};

use crate::palette::Pal;

static SHIFT_X: AtomicI32 = AtomicI32::new(0);
static SHIFT_Y: AtomicI32 = AtomicI32::new(0);

/// Records where the pointer sits in the window, as the scene's parallax reads it on the next frame.
pub fn track_pointer(event: PointerEvent, width: f32, height: f32) {
    let x = (event.window_x / width.max(1.0) - 0.5) * 2.0;
    let y = (event.window_y / height.max(1.0) - 0.5) * 2.0;
    SHIFT_X.store((x.clamp(-1.0, 1.0) * 1000.0) as i32, Ordering::Relaxed);
    SHIFT_Y.store((y.clamp(-1.0, 1.0) * 1000.0) as i32, Ordering::Relaxed);
}

fn shift() -> [f32; 2] {
    [SHIFT_X.load(Ordering::Relaxed) as f32 / 1000.0, SHIFT_Y.load(Ordering::Relaxed) as f32 / 1000.0]
}

/// The scene the Ambience page edits, painted behind the window in place of the wall and the picture.
pub fn layer(p: &Pal, size: [f32; 2]) -> Option<El> {
    let scene = opencode_ambience::load().clamped().scene();
    let hud: Vec<(String, String)> = scene
        .hud
        .iter()
        .map(|widget| (hud_label(*widget), hud_value(*widget)))
        .collect();
    let look = Look { size, shift: shift(), ink: p.text, chip: p.layer1 };
    draw(&scene, &hud, &look)
}

fn hud_label(widget: HudWidget) -> String {
    let key = format!("settings.ambience.scene.hud.{}", widget.name());
    opencode_i18n::lookup(&key).map(str::to_owned).unwrap_or_else(|| widget.name().to_owned())
}

fn hud_value(widget: HudWidget) -> String {
    let _ = widget;
    "—".to_owned()
}

/// Whether the stored scene has anything to paint, so the shell can keep the wall or the picture.
pub fn active() -> bool {
    let scene = opencode_ambience::load().clamped().scene();
    !scene.layers.iter().all(|layer| !layer.visible || layer.opacity <= 0.0) && !scene.layers.is_empty()
        || !scene.props.is_empty()
        || !scene.hud.is_empty()
}

/// Every HUD widget the page offers, for the editor's own preview.
pub fn widgets() -> Vec<HudWidget> {
    hud_widgets().to_vec()
}
