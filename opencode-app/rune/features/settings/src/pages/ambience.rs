use std::path::Path;

use opencode_ambience::{
    Ambience, DEFAULT_SNAP, Layer, LayerKind, LimitKey, PARTICLE_MODES, PRESET_IDS, Prop, PropKind,
    SNAP, SceneDoc, CursorMode,
};
use opencode_i18n::t;
use opencode_ui::focus::FocusExt;
use opencode_ui::palette::Pal;
use opencode_ui::popup::PopupHost;
use rune::{Drag, El, Key, KeyEvent, Phase, TextStyle, Tx, col, el, row, text};
use rune_theme_opencode::icons as ic;

use super::{BODY, NAME, ghost_button, header, page_with, rows};
use crate::host::SettingsHost;
use rune::FileDialogOptions;
use crate::{list, setting, switch};

const CHIP: TextStyle = TextStyle::new(12.5, 520.0).lh(16.0).tracking(-0.04);
const VALUE: TextStyle = TextStyle::new(12.5, 440.0).lh(16.0).features("\"tnum\"");
const DIAL_W: f32 = 132.0;

#[derive(Default)]
pub struct State {
    pub loaded: bool,
    pub data: Ambience,
    pub editing: bool,
    pub failed: bool,
}

fn section(p: &Pal, key: &str, title: &str, description: &str, body: El) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .gap(8.0)
        .child(text(title.to_owned()).font(NAME).color(p.text))
        .children((!description.is_empty()).then(|| text(description.to_owned()).font(BODY).color(p.muted).wrap()))
        .child(body)
}

pub fn load(s: &mut dyn SettingsHost) {
    let page = &mut s.settings_pages_mut().ambience;
    if page.loaded {
        return;
    }
    page.data = opencode_ambience::load();
    page.loaded = true;
}

fn data(s: &dyn SettingsHost) -> Ambience {
    s.settings_pages().ambience.data.clone()
}

fn edit(s: &mut dyn SettingsHost, patch: impl FnOnce(&mut Ambience)) {
    let page = &mut s.settings_pages_mut().ambience;
    patch(&mut page.data);
    opencode_ambience::save(&page.data);
}

fn chip<H: SettingsHost + 'static>(
    p: &Pal,
    key: &str,
    label: impl Into<String>,
    on: bool,
    press: impl Fn(&mut H, &mut Tx) + 'static,
) -> El {
    let label = label.into();
    let b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.clone())
        .h(28.0)
        .px(11.0)
        .center_y()
        .radius(6.0)
        .focus_default(p)
        .child(text(label).font(CHIP).color(if on { p.text } else { p.muted }));
    let b = if on { b.fill(p.pressed) } else { b.hover(p.hover).press(p.pressed) };
    b.on_press_tx(move |s: &mut H, tx: &mut Tx| {
        tx.instant();
        press(s, tx);
    })
}

fn chips(elements: Vec<El>) -> El {
    row().key("chips").w_full().gap(6.0).wrap().children(elements)
}

fn dial<H: SettingsHost + 'static>(
    p: &Pal,
    key: &str,
    title: &str,
    description: &str,
    value: f64,
    range: [f64; 2],
    step: f64,
    apply: impl Fn(&mut H, f64) + 'static,
) -> El {
    let apply = std::rc::Rc::new(apply);
    let dragged = apply.clone();
    let keyed = apply.clone();
    let [low, high] = range;
    let frac = (((value - low) / (high - low).max(f64::MIN_POSITIVE)) as f32).clamp(0.0, 1.0);
    let quantize = move |raw: f64| {
        let steps = ((raw - low) / step).round();
        (low + steps * step).clamp(low, high)
    };
    let track = el()
        .key(format!("{key}-track"))
        .w(DIAL_W)
        .h(20.0)
        .center_y()
        .role("slider")
        .label(title.to_owned())
        .range_value(value, low, high)
        .range_step(step)
        .focus_default(p)
        .on_drag(move |s: &mut H, g: &mut Drag, tx: &mut Tx| {
            if !matches!(g.phase, Phase::Down | Phase::Move) {
                return;
            }
            let x = ((g.x - 8.0) / (g.w - 16.0).max(1.0)).clamp(0.0, 1.0);
            let x = if opencode_i18n::direction() == opencode_i18n::Direction::Rtl { 1.0 - x } else { x };
            tx.instant();
            dragged(s, quantize(low + (high - low) * x as f64));
        })
        .on_key(move |s: &mut H, ev: &KeyEvent, tx: &mut Tx| {
            let next = match ev.key {
                Key::Left | Key::Down => value - step,
                Key::Right | Key::Up => value + step,
                Key::Home => low,
                Key::End => high,
                _ => return false,
            };
            tx.instant();
            keyed(s, quantize(next));
            true
        })
        .child(
            el()
                .w_full()
                .h(4.0)
                .radius(2.0)
                .fill(p.layer2)
                .child(el().w_frac(frac).h(4.0).radius(2.0).fill(p.bg_accent)),
        );
    let control = row()
        .key(format!("{key}-dial"))
        .gap(10.0)
        .center_y()
        .child(track)
        .child(text(format!("{}", (value * 100.0).round() / 100.0)).font(VALUE).color(p.muted));
    setting(p, key, title, description, control)
}

fn weather_dials<H: SettingsHost + 'static>(s: &dyn SettingsHost, p: &Pal) -> Vec<El> {
    let weather = data(s).weather;
    let m = &weather;
    vec![
        dial::<H>(p, "settings-ambience-size", t!("settings.ambience.size.title"), t!("settings.ambience.size.description"), m.size, LimitKey::Size.range(), 0.1, |s, v| edit(s, |a| a.patch_weather(|w| w.size = v))),
        dial::<H>(p, "settings-ambience-density", t!("settings.ambience.density.title"), t!("settings.ambience.density.description"), m.density, LimitKey::Density.range(), 0.2, |s, v| edit(s, |a| a.patch_weather(|w| w.density = v))),
        dial::<H>(p, "settings-ambience-speed", t!("settings.ambience.speed.title"), t!("settings.ambience.speed.description"), m.speed, LimitKey::Speed.range(), 2.0, |s, v| edit(s, |a| a.patch_weather(|w| w.speed = v))),
        dial::<H>(p, "settings-ambience-wind", t!("settings.ambience.wind.title"), t!("settings.ambience.wind.description"), m.wind, LimitKey::Wind.range(), 4.0, |s, v| edit(s, |a| a.patch_weather(|w| w.wind = v))),
        dial::<H>(p, "settings-ambience-buildup", t!("settings.ambience.buildup.title"), t!("settings.ambience.buildup.description"), m.buildup, LimitKey::Buildup.range(), 1.0, |s, v| edit(s, |a| a.patch_weather(|w| w.buildup = v))),
        dial::<H>(p, "settings-ambience-band", t!("settings.ambience.band.title"), t!("settings.ambience.band.description"), m.band, LimitKey::Band.range(), 5.0, |s, v| edit(s, |a| a.patch_weather(|w| w.band = v))),
        dial::<H>(p, "settings-ambience-gust", t!("settings.ambience.gust.title"), t!("settings.ambience.gust.description"), m.gust, [0.0, 200.0], 4.0, |s, v| edit(s, |a| a.patch_weather(|w| w.gust = v))),
        dial::<H>(p, "settings-ambience-cursor", t!("settings.ambience.cursor.title"), t!("settings.ambience.cursor.description"), m.cursor, [0.0, 240.0], 4.0, |s, v| edit(s, |a| a.patch_weather(|w| w.cursor = v))),
    ]
}

fn effect_dials<H: SettingsHost + 'static>(s: &dyn SettingsHost, p: &Pal) -> Vec<El> {
    let effects = data(s).effects;
    vec![
        dial::<H>(p, "settings-ambience-glass", t!("settings.ambience.glass.title"), t!("settings.ambience.glass.description"), effects.glass, [0.0, 1.0], 0.05, |s, v| edit(s, |a| a.patch_effects(|e| e.glass = v))),
        dial::<H>(p, "settings-ambience-blur", t!("settings.ambience.blur.title"), t!("settings.ambience.blur.description"), effects.blur, [0.0, 40.0], 1.0, |s, v| edit(s, |a| a.patch_effects(|e| e.blur = v))),
        dial::<H>(p, "settings-ambience-accent", t!("settings.ambience.accent.title"), t!("settings.ambience.accent.description"), effects.accent, [0.0, 1.0], 0.05, |s, v| edit(s, |a| a.patch_effects(|e| e.accent = v))),
    ]
}

struct ScenePreset {
    name: &'static str,
    scene: fn() -> SceneDoc,
}

const SCENE_PRESETS: [ScenePreset; 2] = [
    ScenePreset { name: "Midnight", scene: midnight },
    ScenePreset { name: "Frost", scene: frost },
];

fn midnight() -> SceneDoc {
    SceneDoc {
        version: 1,
        snap: DEFAULT_SNAP,
        hud: vec![opencode_ambience::HudWidget::Cost, opencode_ambience::HudWidget::Tokens],
        props: Vec::new(),
        layers: vec![
            Layer {
                gradient: Some(vec!["#070b18".to_owned(), "#101a33".to_owned(), "#1b2745".to_owned()]),
                locked: true,
                ..Layer::new("sky", LayerKind::Gradient)
            },
            Layer { depth: 0.3, z: 1.0, opacity: 0.8, locked: true, ..Layer::new("stars", LayerKind::Particles) },
        ],
    }
}

fn frost() -> SceneDoc {
    SceneDoc {
        version: 1,
        snap: DEFAULT_SNAP,
        hud: Vec::new(),
        props: vec![Prop {
            x: 0.18,
            y: 0.22,
            size: 64.0,
            text: Some("\u{2744}".to_owned()),
            ..Prop::new("flake", PropKind::Sticker)
        }],
        layers: vec![Layer {
            gradient: Some(vec!["#dfe9f5".to_owned(), "#b8cde3".to_owned(), "#8fb0cf".to_owned()]),
            locked: true,
            ..Layer::new("ice", LayerKind::Gradient)
        }],
    }
}

fn set_scene(s: &mut dyn SettingsHost, scene: SceneDoc) {
    let scene = opencode_ambience::normalize(&scene);
    edit(s, |a| a.set_scene(&scene));
}

fn scene_of(s: &dyn SettingsHost) -> SceneDoc {
    data(s).scene()
}

fn add_layer(s: &mut dyn SettingsHost, layer: Layer, tx: &mut Tx) {
    let scene = add_scene(s, |scene| opencode_ambience::add_layer(scene, layer));
    set_scene(s, scene);
    tx.instant();
}

fn add_scene(s: &dyn SettingsHost, patch: impl FnOnce(&SceneDoc) -> SceneDoc) -> SceneDoc {
    patch(&scene_of(s))
}

fn add_prop(s: &mut dyn SettingsHost, prop: Prop, tx: &mut Tx) {
    let scene = add_scene(s, |scene| opencode_ambience::add_prop(scene, prop));
    set_scene(s, scene);
    tx.instant();
}

fn export_ambience(s: &mut dyn SettingsHost, tx: &mut Tx) {
    let text = opencode_ambience::export_scene(&scene_of(s));
    let options = FileDialogOptions {
        title: t!("settings.ambience.scene.export").to_owned(),
        file_name: Some("axcode-scene.json".to_owned()),
        ..Default::default()
    }
    .filter("JSON", &["json"]);
    s.save_file_picker(
        options,
        tx,
        Box::new(move |s, answer, tx| {
            let Ok(Some(path)) = answer else { return };
            write_file(&path, &text);
            tx.instant();
            s.toast_succeed(t!("settings.ambience.section.scene").to_owned(), path.to_string_lossy().into_owned());
        }),
    );
}

fn import_ambience(s: &mut dyn SettingsHost, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: t!("settings.ambience.scene.import").to_owned(),
        ..Default::default()
    }
    .filter("JSON", &["json"]);
    s.open_file_picker(
        options,
        tx,
        Box::new(move |s, answer, tx| {
            let Ok(Some(path)) = answer else { return };
            let text = std::fs::read_to_string(&path).ok();
            let parsed = text.as_deref().and_then(opencode_ambience::import_scene);
            let page = &mut s.settings_pages_mut().ambience;
            match parsed {
                Some(scene) => {
                    page.failed = false;
                    let scene = opencode_ambience::normalize(&scene);
                    page.data.set_scene(&scene);
                    opencode_ambience::save(&page.data);
                }
                None => page.failed = true,
            }
            tx.instant();
        }),
    );
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, content);
}

fn scene_rows<H: SettingsHost + 'static>(s: &dyn SettingsHost, p: &Pal) -> Vec<El> {
    let scene = scene_of(s);
    let mut out = vec![setting(
        p,
        "settings-ambience-scene-edit",
        t!("settings.ambience.scene.edit.title"),
        t!("settings.ambience.scene.edit.description"),
        switch(p, "settings-ambience-edit", s.settings_pages().ambience.editing).on_press(|s: &mut H| {
            let page = &mut s.settings_pages_mut().ambience;
            page.editing = !page.editing;
        }),
    )];

    out.push(chips(
        SCENE_PRESETS
            .iter()
            .map(|preset| {
                let make = preset.scene;
                chip::<H>(p, &format!("settings-ambience-scene-preset-{}", preset.name.to_lowercase()), preset.name, false, move |s, tx| {
                    set_scene(s, make());
                    tx.instant();
                })
            })
            .collect(),
    ));

    let mut items = Vec::new();
    for layer in &scene.layers {
        let id = layer.id.clone();
        let title = format!("{} {}", t!("settings.ambience.scene.layer"), id);
        let opacity = dial::<H>(
            p,
            &format!("settings-ambience-layer-opacity-{id}"),
            t!("settings.ambience.scene.opacity"),
            "",
            layer.opacity,
            [0.0, 1.0],
            0.05,
            move |s, v| {
                let next = opencode_ambience::update_layer(&scene_of(s), &id, |layer| layer.opacity = v);
                set_scene(s, next);
            },
        );
        let remove_id = layer.id.clone();
        items.push(setting(
            p,
            &format!("settings-ambience-layer-{}-row", layer.id),
            &title,
            "",
            row()
                .gap(8.0)
                .center_y()
                .child(opacity)
                .child(ghost_button::<H>(p, &format!("settings-ambience-layer-remove-{}-row", layer.id), t!("settings.ambience.scene.remove"), Some(&ic::TRASH), true, true, move |s, tx| {
                    let next = opencode_ambience::remove_layer(&scene_of(s), &remove_id);
                    set_scene(s, next);
                    tx.instant();
                })),
        ));
    }
    for prop in &scene.props {
        let id = prop.id.clone();
        items.push(setting(
            p,
            &format!("settings-ambience-prop-{}-row", prop.id),
            &format!("{} {}", t!("settings.ambience.scene.prop"), prop.id),
            "",
            ghost_button::<H>(p, &format!("settings-ambience-prop-remove-{}-row", prop.id), t!("settings.ambience.scene.remove"), Some(&ic::TRASH), true, true, move |s, tx| {
                let next = opencode_ambience::remove_prop(&scene_of(s), &id);
                set_scene(s, next);
                tx.instant();
            }),
        ));
    }
    if !items.is_empty() {
        out.push(list(p, "settings-ambience-scene-list", items));
    }

    out.push(chips(vec![
        chip::<H>(p, "settings-ambience-add-stars", t!("settings.ambience.scene.addStars"), false, |s, tx| {
            let next = opencode_ambience::stars_layer(&scene_of(s));
            add_layer(s, next, tx);
        }),
        chip::<H>(p, "settings-ambience-add-wash", t!("settings.ambience.scene.addWash"), false, |s, tx| {
            let next = opencode_ambience::wash_layer(&scene_of(s));
            add_layer(s, next, tx);
        }),
        chip::<H>(p, "settings-ambience-add-prop", t!("settings.ambience.scene.addProp"), false, |s, tx| {
            let next = opencode_ambience::glyph_prop(&scene_of(s));
            add_prop(s, next, tx);
        }),
        chip::<H>(p, "settings-ambience-clear", t!("settings.ambience.scene.clear"), false, |s, tx| {
            set_scene(s, SceneDoc::default());
            tx.instant();
        }),
    ]));

    out.push(chips(
        SNAP.iter()
            .map(|grid| {
                let grid = *grid;
                chip::<H>(p, &format!("settings-ambience-snap-{}", grid as i64), t!("settings.ambience.scene.snap", grid = grid as i64), scene.snap == grid, move |s, tx| {
                    let next = SceneDoc { snap: grid, ..scene_of(s) };
                    set_scene(s, next);
                    tx.instant();
                })
            })
            .collect(),
    ));

    out.push(chips(
        opencode_ambience::hud_widgets()
            .into_iter()
            .map(|widget| {
                let on = scene.hud.contains(&widget);
                let label = opencode_i18n::lookup(&format!("settings.ambience.scene.hud.{}", widget.name())).unwrap_or_default();
                chip::<H>(p, &format!("settings-ambience-hud-{}", widget.name()), label, on, move |s, tx| {
                    let mut next = scene_of(s);
                    if let Some(at) = next.hud.iter().position(|entry| *entry == widget) {
                        next.hud.remove(at);
                    } else {
                        next.hud.push(widget);
                    }
                    set_scene(s, next);
                    tx.instant();
                })
            })
            .collect(),
    ));

    out.push(chips(vec![
        chip::<H>(p, "settings-ambience-export", t!("settings.ambience.scene.export"), false, |s, tx| export_ambience(s, tx)),
        chip::<H>(p, "settings-ambience-import", t!("settings.ambience.scene.import"), false, |s, tx| import_ambience(s, tx)),
        chip::<H>(p, "settings-ambience-scene-reset", t!("settings.ambience.scene.reset"), false, |s, tx| {
            edit(s, |a| a.scene = None);
            s.settings_pages_mut().ambience.failed = false;
            tx.instant();
        }),
    ]));

    if s.settings_pages().ambience.failed {
        out.push(
            text(t!("settings.ambience.scene.importFailed").to_owned())
                .key("settings-ambience-import-failed")
                .font(BODY)
                .color(p.danger)
                .wrap(),
        );
    }
    out
}

fn mode_chips<H: SettingsHost + 'static>(s: &dyn SettingsHost, p: &Pal) -> El {
    let current = data(s).weather.mode;
    chips(
        PARTICLE_MODES
            .into_iter()
            .map(|mode| {
                let label = opencode_i18n::lookup(&format!("settings.ambience.mode.{}", mode.name())).unwrap_or_default();
                chip::<H>(p, &format!("settings-ambience-mode-{}", mode.name()), label, current == mode, move |s, tx| {
                    edit(s, |a| a.patch_weather(|w| w.mode = mode));
                    tx.instant();
                })
            })
            .collect(),
    )
}

fn preset_chips<H: SettingsHost + 'static>(s: &dyn SettingsHost, p: &Pal) -> El {
    let current = data(s).preset;
    chips(
        PRESET_IDS
            .into_iter()
            .map(|id| {
                let label = opencode_i18n::lookup(&format!("settings.ambience.preset.{}", id.name())).unwrap_or_default();
                chip::<H>(p, &format!("settings-ambience-preset-{}", id.name()), label, current == Some(id), move |s, tx| {
                    edit(s, |a| a.apply_preset(id));
                    tx.instant();
                })
            })
            .collect(),
    )
}

fn cursor_chips<H: SettingsHost + 'static>(s: &dyn SettingsHost, p: &Pal) -> El {
    let current = data(s).weather.cursor_mode;
    chips(
        [CursorMode::Repel, CursorMode::Attract]
            .into_iter()
            .map(|mode| {
                let label = opencode_i18n::lookup(&format!("settings.ambience.cursorMode.{}", mode.name())).unwrap_or_default();
                chip::<H>(p, &format!("settings-ambience-cursor-{}", mode.name()), label, current == mode, move |s, tx| {
                    edit(s, |a| a.patch_weather(|w| w.cursor_mode = mode));
                    tx.instant();
                })
            })
            .collect(),
    )
}

fn rows_of<H: SettingsHost + 'static>(s: &dyn SettingsHost, p: &Pal) -> Vec<(&'static str, El)> {
    let ambience = data(s);
    let weather = ambience.weather.clone();
    let effects = ambience.effects.clone();
    let mut out = Vec::new();

    out.push((
        "settings-ambience-general",
        section(
            p,
            "settings-ambience-general-section",
            t!("settings.ambience.section.general"),
            "",
            list(
                p,
                "settings-ambience-general-list",
                vec![
                    setting(
                        p,
                        "settings-ambience-enabled",
                        t!("settings.ambience.enabled.title"),
                        t!("settings.ambience.enabled.description"),
                        switch(p, "settings-ambience-enabled", ambience.enabled).on_press(|s: &mut H| {
            let on = !data(s).enabled;
            edit(s, |a| a.enabled = on);
        }),
                    ),
                    setting(
                        p,
                        "settings-ambience-calm",
                        t!("settings.ambience.calm.title"),
                        t!("settings.ambience.calm.description"),
                        switch(p, "settings-ambience-calm", ambience.calm).on_press(|s: &mut H| {
            let on = !data(s).calm;
            edit(s, |a| a.calm = on);
        }),
                    ),
                ],
            ),
        ),
    ));

    out.push((
        "settings-ambience-presets",
        section(
            p,
            "settings-ambience-presets-section",
            t!("settings.ambience.section.presets"),
            "",
            preset_chips::<H>(s, p),
        ),
    ));

    let mut particles = vec![mode_chips::<H>(s, p)];
    let mut items = weather_dials::<H>(s, p);
    items.push(setting(
        p,
        "settings-ambience-cursor-mode",
        t!("settings.ambience.cursorMode.title"),
        t!("settings.ambience.cursorMode.description"),
        cursor_chips::<H>(s, p),
    ));
    items.push(setting(
        p,
        "settings-ambience-collapse",
        t!("settings.ambience.collapse.title"),
        t!("settings.ambience.collapse.description"),
        switch(p, "settings-ambience-collapse", weather.collapse_on_focus).on_press(|s: &mut H| {
            let on = !data(s).weather.collapse_on_focus;
            edit(s, |a| a.patch_weather(|w| w.collapse_on_focus = on));
        }),
    ));
    items.push(setting(
        p,
        "settings-ambience-lightning",
        t!("settings.ambience.lightning.title"),
        t!("settings.ambience.lightning.description"),
        switch(p, "settings-ambience-lightning", weather.lightning).on_press(|s: &mut H| {
            let on = !data(s).weather.lightning;
            edit(s, |a| a.patch_weather(|w| w.lightning = on));
        }),
    ));
    particles.push(list(p, "settings-ambience-particles-list", items));
    out.push((
        "settings-ambience-particles",
        section(
            p,
            "settings-ambience-particles-section",
            t!("settings.ambience.section.particles"),
            "",
            col().w_full().gap(12.0).children(particles),
        ),
    ));

    let mut effects_rows = vec![
        setting(
            p,
            "settings-ambience-ripples",
            t!("settings.ambience.ripples.title"),
            t!("settings.ambience.ripples.description"),
            switch(p, "settings-ambience-ripples", effects.ripples).on_press(|s: &mut H| {
            let on = !data(s).effects.ripples;
            edit(s, |a| a.patch_effects(|e| e.ripples = on));
        }),
        ),
        setting(
            p,
            "settings-ambience-glow",
            t!("settings.ambience.glow.title"),
            t!("settings.ambience.glow.description"),
            switch(p, "settings-ambience-glow", effects.glow).on_press(|s: &mut H| {
            let on = !data(s).effects.glow;
            edit(s, |a| a.patch_effects(|e| e.glow = on));
        }),
        ),
        setting(
            p,
            "settings-ambience-bursts",
            t!("settings.ambience.bursts.title"),
            t!("settings.ambience.bursts.description"),
            switch(p, "settings-ambience-bursts", effects.bursts).on_press(|s: &mut H| {
            let on = !data(s).effects.bursts;
            edit(s, |a| a.patch_effects(|e| e.bursts = on));
        }),
        ),
    ];
    effects_rows.extend(effect_dials::<H>(s, p));
    effects_rows.push(setting(
        p,
        "settings-ambience-effects-reset",
        t!("settings.ambience.effectsReset.title"),
        t!("settings.ambience.effectsReset.description"),
        ghost_button::<H>(p, "settings-ambience-effects-reset-button", t!("settings.ambience.effectsReset.action"), None, false, true, |s, tx| {
            edit(s, |a| a.effects = opencode_ambience::EffectTuning::default());
            tx.instant();
        }),
    ));
    effects_rows.push(setting(
        p,
        "settings-ambience-weather-reset",
        t!("settings.ambience.weatherReset.title"),
        t!("settings.ambience.weatherReset.description"),
        ghost_button::<H>(p, "settings-ambience-weather-reset-button", t!("settings.ambience.weatherReset.action"), None, false, true, |s, tx| {
            edit(s, |a| a.set_weather(opencode_ambience::WeatherTuning::default()));
            tx.instant();
        }),
    ));
    out.push((
        "settings-ambience-effects",
        section(
            p,
            "settings-ambience-effects-section",
            t!("settings.ambience.section.effects"),
            "",
            list(p, "settings-ambience-effects-list", effects_rows),
        ),
    ));

    let scene = vec![col().w_full().gap(12.0).children(scene_rows::<H>(s, p))];
    out.push((
        "settings-ambience-scene",
        section(
            p,
            "settings-ambience-scene-section",
            t!("settings.ambience.section.scene"),
            "",
            col().w_full().gap(12.0).children(scene),
        ),
    ));

    out
}

fn body<H: SettingsHost + 'static>(s: &dyn SettingsHost, p: &Pal) -> El {
    let targets = rows_of::<H>(s, p);
    let items = rows(s, p, 20.0, targets);
    col().key("ambience-body").w_full().gap(20.0).children(items)
}

pub fn view<H: SettingsHost + PopupHost + 'static>(s: &H, p: &Pal) -> El {
    page_with(
        p,
        "settings-ambience-page",
        header(p, t!("settings.tab.ambience"), t!("settings.ambience.description")),
        body::<H>(s, p),
        true,
    )
}
