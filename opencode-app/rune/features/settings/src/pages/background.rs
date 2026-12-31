use std::time::Duration;

use opencode_ambience::{QUALITIES, RATES, RESOLUTIONS, Wall, PRESET_NAMES, PRESETS, grouped, mode_name, palette_for};
use opencode_i18n::t;
use opencode_ui::focus::FocusExt;
use opencode_ui::palette::Pal;
use opencode_ui::popup::PopupHost;
use rune::{Drag, El, ElementShader, Phase, ShaderSpec, TextStyle, Tx, col, el, row, text};

use super::{BODY, NAME, Page, ghost_button, page_with, rows, select};
use crate::host::SettingsHost;
use crate::{list, setting, switch};
use rune_kit::TextInput;

const CHIP: TextStyle = TextStyle::new(12.5, 520.0).lh(16.0).tracking(-0.04);
const VALUE: TextStyle = TextStyle::new(12.5, 440.0).lh(16.0).features("\"tnum\"");
const DIAL_W: f32 = 132.0;

#[derive(Default)]
pub struct State {
    pub loaded: bool,
    pub applied: Wall,
    pub draft: Wall,
    pub stops: Vec<rune::TextEdit>,
}

pub fn load(s: &mut dyn SettingsHost) {
    let page = &mut s.settings_pages_mut().background;
    let fresh = opencode_ambience::load_wall();
    if !page.loaded {
        page.applied = fresh.clone();
        page.draft = fresh;
        page.sync_stops();
        page.loaded = true;
        return;
    }
    if fresh != page.applied {
        if page.draft == page.applied {
            page.draft = fresh.clone();
        }
        page.applied = fresh;
        page.sync_stops();
    }
}

fn applied(_s: &dyn SettingsHost) -> Wall {
    opencode_ambience::load_wall()
}

fn draft(s: &dyn SettingsHost) -> Wall {
    let page = &s.settings_pages().background;
    if page.draft != page.applied {
        return page.draft.clone();
    }
    let fresh = opencode_ambience::load_wall();
    if fresh == page.applied {
        page.draft.clone()
    } else {
        fresh
    }
}

fn edit(s: &mut dyn SettingsHost, patch: impl FnOnce(&mut Wall)) {
    let page = &mut s.settings_pages_mut().background;
    if page.draft.cycle {
        let fresh = opencode_ambience::load_wall();
        if fresh != page.applied {
            page.applied = fresh.clone();
            page.draft = fresh;
        }
    }
    let mut next = page.draft.clone();
    patch(&mut next);
    page.draft = next;
    page.sync_stops();
}

impl State {
    /// Keeps the five hex fields showing the draft's own stops, so a preset lands in the fields too.
    pub fn sync_stops(&mut self) {
        self.stops.resize_with(5, rune::TextEdit::default);
        for (index, field) in self.stops.iter_mut().enumerate() {
            field.text = self.draft.colors[index].clone();
        }
    }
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

fn chip<H: SettingsHost + 'static>(p: &Pal, key: &str, label: impl Into<String>, on: bool, press: impl Fn(&mut H) + 'static) -> El {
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
    b.on_press(move |s: &mut H| press(s))
}

fn chips(elements: Vec<El>) -> El {
    row().key("settings-background-chips").w_full().gap(6.0).wrap().children(elements)
}

fn apply_wall(s: &mut dyn SettingsHost, _tx: &mut Tx) {
    let next = draft(s);
    opencode_ambience::save_wall(&next);
    let page = &mut s.settings_pages_mut().background;
    page.applied = next.clone();
    page.draft = next;
}

fn revert_wall(s: &mut dyn SettingsHost, _tx: &mut Tx) {
    let current = applied(s);
    s.settings_pages_mut().background.draft = current;
}

fn pick_mode(s: &mut dyn SettingsHost, id: &str, tx: &mut Tx) {
    let preset = draft(s).preset;
    edit(s, |wall| {
        wall.mode = id.to_owned();
        if preset == "Default" {
            wall.colors = palette_for(id).map(str::to_owned);
        }
    });
    tx.instant();
}

fn pick_preset(s: &mut dyn SettingsHost, id: &str, tx: &mut Tx) {
    let mode = draft(s).mode;
    edit(s, |wall| match id {
        "Default" => {
            wall.preset = "Default".to_owned();
            wall.colors = palette_for(&mode).map(str::to_owned);
        }
        "Custom" => wall.preset = "Custom".to_owned(),
        other => {
            if let Some(stops) = opencode_ambience::wall::preset(other) {
                wall.preset = other.to_owned();
                wall.colors = stops.map(str::to_owned);
            }
        }
    });
    tx.instant();
}

fn pick_resolution(s: &mut dyn SettingsHost, id: &str, tx: &mut Tx) {
    edit(s, |wall| wall.resolution = id.to_owned());
    tx.instant();
}

fn pick_quality(s: &mut dyn SettingsHost, id: &str, tx: &mut Tx) {
    edit(s, |wall| wall.quality = id.parse().unwrap_or(540));
    tx.instant();
}

fn pick_rate(s: &mut dyn SettingsHost, id: &str, tx: &mut Tx) {
    edit(s, |wall| wall.fps = id.parse().unwrap_or(30));
    tx.instant();
}

fn dial<H: SettingsHost + 'static>(
    p: &Pal,
    key: &str,
    title: &str,
    description: &str,
    value: f64,
    range: [f64; 2],
    step: f64,
    apply: fn(&mut H, f64),
) -> El {
    let dragged = apply;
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
        .hit()
        .on_drag(move |s: &mut H, g: &mut Drag, tx: &mut Tx| {
            if !matches!(g.phase, Phase::Down | Phase::Move) {
                return;
            }
            let x = ((g.x - 8.0) / (g.w - 16.0).max(1.0)).clamp(0.0, 1.0);
            let x = if opencode_i18n::direction() == opencode_i18n::Direction::Rtl { 1.0 - x } else { x };
            tx.instant();
            dragged(s, quantize(low + (high - low) * x as f64));
        })
        .child(
            el()
                .w_full()
                .h(4.0)
                .radius(2.0)
                .fill(p.layer2)
                .child(el().w((frac * DIAL_W).max(2.0)).h(4.0).radius(2.0).fill(p.bg_accent)),
        );
    let control = row()
        .key(format!("{key}-dial"))
        .gap(10.0)
        .center_y()
        .child(track)
        .child(text(format!("{}", (value * 100.0).round() / 100.0)).font(VALUE).color(p.muted));
    setting(p, key, title, description, control)
}

/// The five colour stops, each one typed as a hex value, the way the reference's colour wells are.
/// A valid hex turns the palette into Custom and paints on the next frame; anything else leaves the
/// draft's stop alone, so a half-typed value never blanks the wall.
fn stop_fields<H: SettingsHost + 'static>(s: &dyn SettingsHost, p: &Pal) -> El {
    let fields = s.settings_pages().background.stops.clone();
    let stops: Vec<El> = (0..5)
        .map(|index| {
            let field = TextInput::new(&fields[index])
                .placeholder("#rrggbb".to_owned())
                .label(t!("settings.background.colors.stop", count = index + 1).to_string())
                .width(Some(96.0))
                .height(28.0)
                .text_style(VALUE)
                .on_edit(move |s: &mut H| {
                    let stops = &mut s.settings_pages_mut().background.stops;
                    stops.resize_with(5, rune::TextEdit::default);
                    &mut stops[index]
                })
                .on_change(move |s: &mut H, tx: &mut Tx| {
                    let text = s.settings_pages().background.stops.get(index).map(|field| field.text.clone()).unwrap_or_default();
                    if !opencode_ambience::wall::is_hex(&text) {
                        return;
                    }
                    edit(s, |next| {
                        next.colors = opencode_ambience::with_stop(&next.colors, index, &text);
                        next.preset = "Custom".to_owned();
                    });
                    tx.instant();
                })
                .build(opencode_ui::palette::kit(p))
                .key(format!("settings-background-stop-{index}"));
            field
        })
        .collect();
    row().key("settings-background-stops").gap(8.0).children(stops)
}

fn preview(p: &Pal, wall: &Wall) -> Option<El> {
    let shader = opencode_ambience::wall::shaders::shader_for(&wall.mode)?;
    let source = opencode_ambience::wall::shaders::source(shader)?;
    let z = opencode_ambience::mode(&wall.mode).map(|item| item.z).unwrap_or([0.0; 4]);
    let mut element = ElementShader::new(ShaderSpec::new(source)).clock(true);
    let mut slots = vec![[1.0, 1.0, 0.0, 0.0]];
    for stop in &wall.colors {
        let c = rune::color::hex(stop).unwrap_or(rune::Color::BLACK);
        slots.push([c.r, c.g, c.b, 1.0]);
    }
    slots.push(z);
    slots.push([0.0, 1.0, 0.0, 0.0]);
    slots.push([wall.seed as f32, wall.intensity as f32, wall.soft as f32, wall.detail as f32]);
    slots.push([wall.contrast as f32, wall.glow as f32, 0.0, 0.0]);
    for value in slots {
        element = element.uniform_vec4(value);
    }
    Some(
        el()
            .key("settings-background-preview")
            .w_full()
            .aspect_ratio(16.0 / 9.0)
            .radius(16.0)
            .outline(1.0, 0.0, p.border_muted)
            .a11y_hidden()
            .shader(element),
    )
}

/// Keeps the settings preview clock moving while the background page shows a running draft wall.
pub fn poll(s: &mut dyn SettingsHost, now: f64, tx: &mut Tx) -> bool {
    let _ = now;
    if !s.settings_open() || s.settings_pages().page != Page::Background {
        return false;
    }
    let wall = draft(s);
    if !opencode_ambience::wall::wall_on(&wall) || wall.paused {
        return false;
    }
    tx.wake_after(Duration::from_millis(16));
    false
}

fn mode_options() -> Vec<(String, String)> {
    let mut options = vec![("brushed-light".to_owned(), "Built-in · Brushed Light".to_owned())];
    for (group, items) in grouped() {
        for item in items {
            options.push((item.id.to_owned(), format!("{group} · {}", item.name)));
        }
    }
    options
}

fn preset_options() -> Vec<(String, String)> {
    let mut options = vec![("Default".to_owned(), t!("settings.background.colors.default").to_string())];
    for name in PRESET_NAMES {
        options.push(((*name).to_owned(), preset_label(name)));
    }
    options.push(("Custom".to_owned(), t!("settings.background.colors.custom").to_string()));
    options
}

fn preset_label(name: &str) -> String {
    match name {
        "Original" => t!("settings.background.preset.original").to_string(),
        "Sunset" => t!("settings.background.preset.sunset").to_string(),
        "Aurora" => t!("settings.background.preset.aurora").to_string(),
        "Ocean" => t!("settings.background.preset.ocean").to_string(),
        "Mono" => t!("settings.background.preset.mono").to_string(),
        _ => t!("settings.background.preset.ember").to_string(),
    }
}

fn quality_label(value: u32) -> String {
    match value {
        360 => t!("settings.background.render.quality.light").to_string(),
        540 => t!("settings.background.render.quality.balanced").to_string(),
        _ => t!("settings.background.render.quality.fine").to_string(),
    }
}

fn patch_speed<H: SettingsHost + 'static>(s: &mut H, value: f64) {
    edit(s, |wall| wall.speed = value);
}

fn patch_intensity<H: SettingsHost + 'static>(s: &mut H, value: f64) {
    edit(s, |wall| wall.intensity = value);
}

fn patch_soft<H: SettingsHost + 'static>(s: &mut H, value: f64) {
    edit(s, |wall| wall.soft = value);
}

fn patch_detail<H: SettingsHost + 'static>(s: &mut H, value: f64) {
    edit(s, |wall| wall.detail = value);
}

fn patch_contrast<H: SettingsHost + 'static>(s: &mut H, value: f64) {
    edit(s, |wall| wall.contrast = value);
}

fn patch_glow<H: SettingsHost + 'static>(s: &mut H, value: f64) {
    edit(s, |wall| wall.glow = value);
}

fn shuffle<H: SettingsHost + 'static>(s: &mut H, tx: &mut Tx) {
    let seed = seed_next(&draft(s));
    edit(s, |wall| wall.seed = seed);
    tx.instant();
}

fn shuffle_for(s: &mut dyn SettingsHost, tx: &mut Tx) {
    let seed = seed_next(&draft(s));
    edit(s, |wall| wall.seed = seed);
    tx.instant();
}

fn seed_next(wall: &Wall) -> u32 {
    (wall.seed.wrapping_mul(1103515245).wrapping_add(12345) / 65536) % 1000
}

fn rows_of<H: SettingsHost + PopupHost + 'static>(s: &H, p: &Pal) -> Vec<(&'static str, El)> {
    let wall = draft(s);
    let brushed = wall.mode == "brushed-light";
    let mut out: Vec<(&'static str, El)> = Vec::new();

    let kind = chips(vec![
        chip::<H>(p, "settings-background-kind-picture", t!("settings.background.kind.picture").to_string(), wall.mode == "none", |s| {
            edit(s, |wall| wall.mode = "none".to_owned());
        }),
        chip::<H>(p, "settings-background-kind-animation", t!("settings.background.kind.animation").to_string(), wall.mode != "none", |s| {
            if draft(s).mode == "none" {
                let mode = if applied(s).mode == "none" { "brushed-light".to_owned() } else { applied(s).mode };
                let colors = opencode_ambience::colors_for(&Wall { mode: mode.clone(), ..draft(s) });
                edit(s, |wall| {
                    wall.mode = mode;
                    wall.colors = colors;
                });
            }
        }),
    ]);
    out.push(("kind", section(p, "settings-background-kind", t!("settings.background.kind.title"), t!("settings.background.kind.description"), list(p, "settings-background-kind-list", vec![setting(p, "settings-background-kind", "", "", kind)]))));

    if wall.mode == "none" {
        out.push((
            "picture",
            row()
                .key("settings-background-picture")
                .w_full()
                .padding(16.0)
                .radius(10.0)
                .fill(p.layer1)
                .outline(1.0, 0.0, p.border_muted)
                .child(text(t!("settings.background.picture.where").to_string()).font(BODY).color(p.muted).wrap()),
        ));
    }

    if wall.mode != "none" {
        if let Some(view) = preview(p, &wall) {
            out.push((
                "preview",
                col()
                    .key("settings-background-preview-block")
                    .w_full()
                    .gap(6.0)
                    .child(view)
                    .child(text(t!("settings.background.preview.hint").to_string()).font(BODY).color(p.muted).wrap()),
            ));
        }
    }

    if wall.mode != "none" {
        let picker = select::<H>(s, p, "settings-background-mode", t!("settings.background.mode.pick.title"), mode_options(), &wall.mode, pick_mode);
        out.push(("mode", section(
            p,
            "settings-background-mode-section",
            t!("settings.background.mode.title"),
            t!("settings.background.mode.description"),
            list(p, "settings-background-mode-list", vec![setting(p, "settings-background-mode", t!("settings.background.mode.pick.title"), t!("settings.background.mode.pick.description"), picker)]),
        )));

        let preset = select::<H>(s, p, "settings-background-preset", t!("settings.background.colors.preset.title"), preset_options(), &wall.preset, pick_preset);
        let stops = stop_fields::<H>(s, p);
        let cycle = switch(p, "settings-background-cycle", wall.cycle).on_press_tx(|s: &mut H, tx: &mut Tx| {
            let on = draft(s).cycle;
            edit(s, |wall| wall.cycle = !on);
            tx.instant();
        });
        out.push(("colors", section(
            p,
            "settings-background-colors",
            t!("settings.background.colors.title"),
            t!("settings.background.colors.description"),
            list(p, "settings-background-colors-list", vec![
                setting(p, "settings-background-preset", t!("settings.background.colors.preset.title"), t!("settings.background.colors.preset.description"), preset),
                setting(p, "settings-background-stops", t!("settings.background.colors.stops.title"), t!("settings.background.colors.stops.description"), stops),
                setting(p, "settings-background-cycle", t!("settings.background.colors.cycle.title"), t!("settings.background.colors.cycle.description"), cycle),
            ]),
        )));

        let mut flow = vec![dial::<H>(p, "settings-background-speed", t!("settings.background.speed.title"), t!("settings.background.speed.description"), wall.speed, [0.0, 3.0], 0.05, patch_speed::<H>)];
        if brushed {
            flow.push(dial::<H>(p, "settings-background-intensity", t!("settings.background.streaks.title"), t!("settings.background.streaks.description"), wall.intensity, [0.0, 2.0], 0.05, patch_intensity::<H>));
            flow.push(dial::<H>(p, "settings-background-soft", t!("settings.background.softness.title"), t!("settings.background.softness.description"), wall.soft, [0.4, 1.8], 0.05, patch_soft::<H>));
            flow.push(dial::<H>(p, "settings-background-detail", t!("settings.background.detail.title"), t!("settings.background.detail.description"), wall.detail, [10.0, 60.0], 1.0, patch_detail::<H>));
            flow.push(dial::<H>(p, "settings-background-contrast", t!("settings.background.contrast.title"), t!("settings.background.contrast.description"), wall.contrast, [0.6, 1.6], 0.05, patch_contrast::<H>));
            flow.push(dial::<H>(p, "settings-background-glow", t!("settings.background.glow.title"), t!("settings.background.glow.description"), wall.glow, [0.3, 1.7], 0.05, patch_glow::<H>));
            let shuffle_button = ghost_button::<H>(p, "settings-background-shuffle", &t!("settings.background.seed.shuffle"), None, false, true, shuffle_for);
            flow.push(setting(p, "settings-background-seed", t!("settings.background.seed.title"), t!("settings.background.seed.description"), row().key("settings-background-seed-row").gap(8.0).center_y().child(text(format!("{}", wall.seed)).font(VALUE).color(p.muted)).child(shuffle_button)));
        }
        let paused = switch(p, "settings-background-pause", wall.paused).on_press_tx(|s: &mut H, tx: &mut Tx| {
            let on = draft(s).paused;
            edit(s, |wall| wall.paused = !on);
            tx.instant();
        });
        flow.push(setting(p, "settings-background-pause", t!("settings.background.pause.title"), t!("settings.background.pause.description"), paused));
        out.push(("flow", section(p, "settings-background-flow", t!("settings.background.flow.title"), t!("settings.background.flow.description"), list(p, "settings-background-flow-list", flow))));

        let resolution_options = RESOLUTIONS.iter().map(|id| {
            let label = if *id == "native" { t!("settings.background.render.native").to_string() } else { id.replace('x', " × ") };
            ((*id).to_owned(), label)
        }).collect();
        let resolution = select::<H>(s, p, "settings-background-resolution", t!("settings.background.render.resolution.title"), resolution_options, &wall.resolution, pick_resolution);
        let mut render = vec![setting(p, "settings-background-resolution", t!("settings.background.render.resolution.title"), t!("settings.background.render.resolution.description"), resolution)];
        if brushed {
            let quality_options = QUALITIES.iter().map(|value| (value.to_string(), quality_label(*value))).collect();
            let quality = select::<H>(s, p, "settings-background-quality", t!("settings.background.render.quality.title"), quality_options, &wall.quality.to_string(), pick_quality);
            render.push(setting(p, "settings-background-quality", t!("settings.background.render.quality.title"), t!("settings.background.render.quality.description"), quality));
        }
        let rate_options = RATES.iter().map(|value| {
            let label = if *value == 0 { t!("settings.background.render.uncapped").to_string() } else { value.to_string() };
            (value.to_string(), label)
        }).collect();
        let rate = select::<H>(s, p, "settings-background-fps", t!("settings.background.render.fps.title"), rate_options, &wall.fps.to_string(), pick_rate);
        render.push(setting(p, "settings-background-fps", t!("settings.background.render.fps.title"), t!("settings.background.render.fps.description"), rate));
        out.push(("render", section(p, "settings-background-render", t!("settings.background.render.title"), t!("settings.background.render.description"), list(p, "settings-background-render-list", render))));
    }

    out
}

fn header_row<H: SettingsHost + PopupHost + 'static>(s: &H, p: &Pal) -> El {
    let wall = draft(s);
    let applied_wall = applied(s);
    let same = wall == applied_wall;
    let status = if same { t!("settings.background.applied") } else { t!("settings.background.draft") };
    let mut controls = row().key("settings-background-actions").gap(8.0).center_y().child(text(status.to_string()).font(CHIP).color(p.muted));
    if !same {
        controls = controls
            .child(ghost_button::<H>(p, "settings-background-revert", &t!("settings.background.revert"), None, false, true, revert_wall))
            .child(ghost_button::<H>(p, "settings-background-apply", &t!("settings.background.apply"), None, false, true, apply_wall));
    }
    el()
        .key("settings-background-header-row")
        .w_full()
        .gap(16.0)
        .center_y()
        .child(
            col()
                .key("settings-background-titles")
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(text(t!("settings.background.title").to_string()).font(NAME).color(p.text))
                .child(text(t!("settings.background.description").to_string()).font(BODY).color(p.muted).wrap()),
        )
        .child(controls)
}

fn body<H: SettingsHost + PopupHost + 'static>(s: &H, p: &Pal) -> El {
    let targets = rows_of::<H>(s, p);
    let items = rows(s, p, 20.0, targets);
    col().key("settings-background-body").w_full().gap(20.0).children(items)
}

pub fn view<H: SettingsHost + PopupHost + 'static>(s: &H, p: &Pal) -> El {
    page_with(
        p,
        "settings-background-page",
        header_row::<H>(s, p),
        body::<H>(s, p),
        true,
    )
}
