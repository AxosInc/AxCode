//! The Pets page: the general switches, the speed dial and the ten-card roster, ported from
//! §packages/app/src/settings/pets/pets.tsx§.
//!
//! Everything on the page is local state seeded from §opencode_ambience::load_pets()§ and written straight
//! back through §save_pets§, so the renderer sees an edit on its next read.

use opencode_ambience::contract::{PET_MAX, PET_SPEED, PetId, PetsTuning, toggle_chosen};
use opencode_ambience::roster::{PETS, Pet, columns, skin};
use opencode_i18n::t;
use opencode_ui::focus::FocusExt;
use opencode_ui::palette::Pal;
use opencode_ui::popup::PopupHost;
use rune::{Color, Drag, El, Key, KeyEvent, Phase, Shape, TextStyle, Tx, col, el, row, text};

use super::{BODY, NAME, header, page_with};
use crate::host::SettingsHost;
use crate::{list, setting, switch};

const CHIP: TextStyle = TextStyle::new(12.5, 520.0).lh(16.0).tracking(-0.04);
const VALUE: TextStyle = TextStyle::new(12.5, 440.0).lh(16.0).features("\"tnum\"");
const DIAL_W: f32 = 132.0;

/// The card's own height, and the drawing's cell size at the page's 2× the pet's width.
const CARD_MIN_H: f32 = 108.0;

/// The page's own copy of the pets section, seeded once from the store.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub data: PetsTuning,
    pub loaded: bool,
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

fn data(s: &dyn SettingsHost) -> PetsTuning {
    s.settings_pages().pets.data.clone()
}

fn edit(s: &mut dyn SettingsHost, patch: impl FnOnce(&mut PetsTuning)) {
    let page = &mut s.settings_pages_mut().pets;
    patch(&mut page.data);
    opencode_ambience::save_pets(&page.data);
}

pub fn load(s: &mut dyn SettingsHost) {
    let page = &mut s.settings_pages_mut().pets;
    if page.loaded {
        return;
    }
    page.data = opencode_ambience::load_pets();
    page.loaded = true;
}

/// The speed dial: 0.25 to 3 in quarter steps, dragged or stepped by the arrow keys.
fn speed<H: SettingsHost + 'static>(p: &Pal, value: f64) -> El {
    let [low, high] = PET_SPEED;
    let step = 0.25;
    let frac = (((value - low) / (high - low).max(f64::MIN_POSITIVE)) as f32).clamp(0.0, 1.0);
    let quantize = move |raw: f64| {
        let steps = ((raw - low) / step).round();
        (low + steps * step).clamp(low, high)
    };
    let track = el()
        .key("settings-pets-speed-track")
        .w(DIAL_W)
        .h(20.0)
        .center_y()
        .role("slider")
        .label(t!("settings.pets.speed.title").to_string())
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
            edit(s, |pets| pets.speed = quantize(low + (high - low) * x as f64));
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
            edit(s, |pets| pets.speed = quantize(next));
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
    setting(
        p,
        "settings-pets-speed",
        t!("settings.pets.speed.title"),
        t!("settings.pets.speed.description"),
        row()
            .key("settings-pets-speed-dial")
            .gap(10.0)
            .center_y()
            .child(track)
            .child(text(format!("{}×", (value * 100.0).round() / 100.0)).font(VALUE).color(p.muted)),
    )
}

/// One companion drawn from its grid: a filled rectangle per cell, the three colours of its skin.
fn glyph(pet: &Pet, colors: &opencode_ambience::roster::PetSkin) -> El {
    let cols = columns(pet);
    let rows_n = pet.grid.len();
    let cell = (pet.width * 2.0) / cols as f32;
    let mut shape = Shape::new();
    for (y, line) in pet.grid.iter().enumerate() {
        for (x, symbol) in line.chars().enumerate() {
            let color = match symbol {
                '.' => continue,
                'o' => pet_color(colors.accent),
                '-' => pet_color(colors.belly),
                _ => pet_color(colors.body),
            };
            shape = shape.rect([x as f32, y as f32, 1.0, 1.0], color);
        }
    }
    let shape = shape.view_box(cols as f32, rows_n as f32);
    el()
        .key(format!("settings-pets-glyph-{}", pet.id.name()))
        .size(cell * cols as f32, cell * rows_n as f32)
        .shape(shape)
        .a11y_hidden()
}

/// A roster colour. The tables are authored in sRGB hex and every one parses; the fallback is a colour
/// the palette always has so a typo cannot panic a page.
fn pet_color(value: &str) -> Color {
    rune::color::hex(value).unwrap_or(Color::WHITE)
}

/// One colourway swatch: the pet's body colour inside an accent ring.
fn swatch<H: SettingsHost + 'static>(p: &Pal, id: PetId, colors: &opencode_ambience::roster::PetSkin, picked: bool) -> El {
    let skin_id = colors.id;
    el()
        .key(format!("settings-pets-skin-{}-{skin_id}", id.name()))
        .size(18.0, 18.0)
        .radius(9.0)
        .fill(pet_color(colors.body))
        .outline(if picked { 2.0 } else { 1.0 }, 0.0, pet_color(colors.accent))
        .focus_default(p)
        .role("button")
        .label(colors.name.to_owned())
        .hit()
        .cursor(rune::Cursor::Pointer)
        .on_press(move |s: &mut H| {
            edit(s, |pets| {
                pets.skins.insert(id.name().to_owned(), skin_id.to_owned());
            });
        })
}

/// One roster card: the drawing, the name, the swatches, and the chosen state the click toggles.
fn card<H: SettingsHost + 'static>(s: &dyn SettingsHost, p: &Pal, pet: &Pet, full: bool) -> El {
    let pets = data(s);
    let picked = opencode_ambience::contract::is_chosen(&pets, pet.id);
    let id = pet.id;
    let blocked = full && !picked;
    let chosen_skin = skin(pet.id, pets.skins.get(pet.id.name()).map(String::as_str));
    let mut toggle = glyph(pet, chosen_skin).hit().cursor(rune::Cursor::Pointer);
    if !blocked {
        toggle = toggle.on_press(move |s: &mut H| {
            edit(s, |pets| pets.chosen = toggle_chosen(pets, id));
        });
    }
    let mut swatches = row().key(format!("settings-pets-skins-{}", id.name())).gap(6.0);
    for colors in pet.skins {
        swatches = swatches.child(swatch::<H>(p, id, colors, colors.id == chosen_skin.id));
    }
    col()
        .key(format!("settings-pets-card-{}", id.name()))
        .min_h(CARD_MIN_H)
        .w(120.0)
        .gap(6.0)
        .center()
        .px(10.0)
        .py(10.0)
        .radius(8.0)
        .fill(if picked { p.layer2 } else { p.layer1 })
        .outline(1.0, 0.0, if picked { p.bg_accent } else { p.border_muted })
        .opacity(if blocked { 0.45 } else { 1.0 })
        .role("group")
        .label(
            if picked {
                t!("settings.pets.unpick", name = id.name()).to_string()
            } else {
                t!("settings.pets.pick", name = id.name()).to_string()
            },
        )
        .child(toggle)
        .child({
            let label = text(pet.name.to_owned()).font(CHIP).color(if picked { p.text } else { p.muted });
            if blocked {
                label
            } else {
                label.hit().cursor(rune::Cursor::Pointer).on_press(move |s: &mut H| {
                    edit(s, |pets| pets.chosen = toggle_chosen(pets, id));
                })
            }
        })
        .child(swatches)
}

fn roster<H: SettingsHost + 'static>(s: &dyn SettingsHost, p: &Pal) -> El {
    let pets = data(s);
    let full = pets.chosen.len() >= PET_MAX;
    let mut grid = row().key("settings-pets-roster").w_full().gap(10.0).wrap();
    for entry in &PETS {
        grid = grid.child(card::<H>(s, p, entry, full));
    }
    col()
        .key("settings-pets-roster-block")
        .w_full()
        .gap(8.0)
        .children((full).then(|| text(t!("settings.pets.full").to_string()).font(BODY).color(p.muted).wrap()))
        .child(grid)
}

fn rows_of<H: SettingsHost + 'static>(s: &dyn SettingsHost, p: &Pal) -> Vec<(&'static str, El)> {
    let pets = data(s);
    let general = list(
        p,
        "settings-pets-general-list",
        vec![
            setting(
                p,
                "settings-pets-enabled",
                t!("settings.pets.enabled.title"),
                t!("settings.pets.enabled.description"),
                switch(p, "settings-pets-enabled-switch", pets.enabled).on_press(|s: &mut H| {
                    edit(s, |pets| pets.enabled = !pets.enabled);
                }),
            ),
            setting(
                p,
                "settings-pets-count",
                t!("settings.pets.count.title"),
                t!("settings.pets.count.description"),
                text(format!("{} / {}", pets.chosen.len(), PET_MAX)).font(VALUE).color(p.muted),
            ),
            speed::<H>(p, pets.speed),
            setting(
                p,
                "settings-pets-roaming",
                t!("settings.pets.roaming.title"),
                t!("settings.pets.roaming.description"),
                switch(p, "settings-pets-roaming-switch", pets.roaming).on_press(|s: &mut H| {
                    edit(s, |pets| pets.roaming = !pets.roaming);
                }),
            ),
            setting(
                p,
                "settings-pets-reactions",
                t!("settings.pets.reactions.title"),
                t!("settings.pets.reactions.description"),
                switch(p, "settings-pets-reactions-switch", pets.reactions).on_press(|s: &mut H| {
                    edit(s, |pets| pets.reactions = !pets.reactions);
                }),
            ),
            setting(
                p,
                "settings-pets-muted",
                t!("settings.pets.muted.title"),
                t!("settings.pets.muted.description"),
                switch(p, "settings-pets-muted-switch", pets.muted).on_press(|s: &mut H| {
                    edit(s, |pets| pets.muted = !pets.muted);
                }),
            ),
            setting(
                p,
                "settings-pets-reset",
                t!("settings.pets.reset.title"),
                t!("settings.pets.reset.description"),
                el()
                    .key("settings-pets-reset-chip")
                    .radius(6.0)
                    .px(10.0)
                    .h(24.0)
                    .center_y()
                    .fill(p.layer2)
                    .focus_default(p)
                    .hit()
                    .cursor(rune::Cursor::Pointer)
                    .on_press(|s: &mut H| {
                        edit(s, |pets| *pets = PetsTuning::default());
                    })
                    .child(text(t!("settings.pets.reset.action").to_string()).font(CHIP).color(p.text)),
            ),
        ],
    );

    vec![
        ("settings.pets.section.general", general),
        ("settings.pets.section.roster", roster::<H>(s, p)),
    ]
}

pub fn view<H: SettingsHost + PopupHost + 'static>(s: &H, p: &Pal) -> El {
    let mut body = col().key("settings-pets-body").w_full().gap(20.0);
    for (key, element) in rows_of::<H>(s, p) {
        let title = opencode_i18n::lookup(key).unwrap_or(key);
        body = body.child(section(p, key, title, "", element));
    }
    page_with(p, "settings-pets-page", header(p, t!("settings.tab.pets"), t!("settings.pets.description")), body, true)
}
