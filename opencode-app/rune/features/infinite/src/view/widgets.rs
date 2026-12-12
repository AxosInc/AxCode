use rune::{El, Tx, col, el, row, text};
use rune_kit::{ButtonVariant, Switch, TextInput};

use opencode_ui::palette::{Pal, kit};
use opencode_ui::widgets::{BODY_MED, button};
use crate::InfiniteHost;
use super::{SMALL, chip};

pub(crate) fn card_box(p: &Pal, key: &str, title: &str, hint: &str, inner: El) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .padding(18.0)
        .gap(14.0)
        .radius(14.0)
        .fill(p.layer1)
        .border(0.5, p.border_muted)
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(text(title.to_owned()).font(BODY_MED).color(p.text))
                .children((!hint.is_empty()).then(|| text(hint.to_owned()).font(SMALL).color(p.faint).w_full().wrap())),
        )
        .child(inner)
}

pub(crate) fn toggle_row<H: InfiniteHost + 'static>(
    p: &Pal,
    key: &str,
    title: &str,
    hint: &str,
    checked: bool,
    on_toggle: impl Fn(&mut H, &mut Tx) + 'static,
) -> El {
    let sw = Switch::new(checked)
        .web()
        .label(title.to_owned())
        .hide_label()
        .on_toggle_tx(on_toggle)
        .build(kit(p));
    row()
        .key(key.to_owned())
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(16.0)
        .radius(10.0)
        .fill(p.layer2)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(title.to_owned()).font(BODY_MED).color(p.text))
                .children((!hint.is_empty()).then(|| text(hint.to_owned()).font(SMALL).color(p.faint).w_full().wrap())),
        )
        .child(sw)
}

pub(crate) fn status_dot_note(p: &Pal, ok: bool, msg: &str) -> El {
    row()
        .gap(8.0)
        .center_y()
        .child(
            el().size(8.0, 8.0)
                .radius(4.0)
                .fill(if ok { p.success } else { p.danger }),
        )
        .child(text(msg.to_owned()).font(SMALL).color(p.muted).wrap())
}


pub(crate) fn color_row<H: InfiniteHost + 'static>(
    p: &Pal,
    key: &str,
    label: &str,
    saved: &str,
    empty_desc: &str,
    filled_desc: &str,
    edit: &rune::TextEdit,
    on_edit: fn(&mut H) -> &mut rune::TextEdit,
    on_swatch: fn(&mut H, &str),
    on_apply: fn(&mut H),
    on_reset: fn(&mut H),
) -> El {
    let mut swatches = row().w_full().gap(6.0).wrap().center_y();
    for (name, hex) in [
        ("White", "#ffffff"),
        ("Gray", "#a1a1aa"),
        ("Red", "#ef4444"),
        ("Orange", "#f97316"),
        ("Amber", "#f59e0b"),
        ("Green", "#22c55e"),
        ("Blue", "#3b82f6"),
        ("Violet", "#8b5cf6"),
        ("Pink", "#ec4899"),
        ("Charcoal", "#18181b"),
    ] {
        let active = saved.eq_ignore_ascii_case(hex);
        let fill_c = crate::parse_hex_color(hex).unwrap_or(p.accent);
        swatches = swatches.child(
            el().key(format!("{key}-{hex}"))
                .role("button")
                .label(name)
                .size(22.0, 22.0)
                .radius(6.0)
                .fill(fill_c)
                .border(if active { 2.0 } else { 0.5 }, if active { p.accent } else { p.border_muted })
                .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                    tx.instant();
                    on_swatch(s, hex);
                }),
        );
    }
    let desc = if saved.is_empty() {
        empty_desc.to_string()
    } else {
        filled_desc.replace("{color}", saved)
    };
    col()
        .key(key.to_owned())
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    col().grow(1.0).min_w(0.0).child(
                        TextInput::new(edit)
                            .placeholder("#rrggbb")
                            .label(label.to_owned())
                            .width(None)
                            .height(34.0)
                            .on_edit(on_edit)
                            .build(kit(p)),
                    ),
                )
                .child(
                    button("Apply", ButtonVariant::Ghost)
                        .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                            tx.instant();
                            on_apply(s);
                        })
                        .build(kit(p)),
                )
                .child(
                    button("Use the theme's", ButtonVariant::Ghost)
                        .disabled(saved.is_empty())
                        .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                            tx.instant();
                            on_reset(s);
                        })
                        .build(kit(p)),
                ),
        )
        .child(row().w_full().gap(10.0).wrap().center_y().child(swatches).child(text(desc).font(SMALL).color(p.faint)))
}

pub(crate) fn sound_row<H: InfiniteHost + 'static>(s: &H, p: &Pal, id: &'static str, title: &str, hint: &str) -> El {
    let cur = s.appearance_sound_id(id);
    let enabled = cur != "none";
    let label = if !enabled {
        "None".to_string()
    } else {
        cur.replace('-', " ")
    };
    let sw = Switch::new(enabled)
        .web()
        .label(title.to_owned())
        .hide_label()
        .on_toggle_tx(move |s: &mut H, tx: &mut Tx| {
            tx.instant();
            s.toggle_appearance_sound_none(id);
        })
        .build(kit(p));

    col()
        .key(format!("inf-snd-{id}"))
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(10.0)
        .radius(10.0)
        .fill(p.layer2)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text(title.to_owned()).font(BODY_MED).color(p.text))
                        .child(text(hint.to_owned()).font(SMALL).color(p.faint).w_full().wrap()),
                )
                .child(sw),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .wrap()
                .center_y()
                .child(
                    chip::<H>(p, &format!("inf-snd-pick-{id}"), &format!("Sound: {label}"), false, false, "")
                        .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                            tx.instant();
                            s.cycle_appearance_sound(id);
                        }),
                )
                .child(
                    button("Test", ButtonVariant::Ghost)
                        .disabled(!enabled)
                        .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                            tx.instant();
                            s.test_appearance_sound(id);
                        })
                        .build(kit(p)),
                ),
        )
}

