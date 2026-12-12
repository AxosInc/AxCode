use rune::{El, FileDialogOptions, Tx, col, el, row, text};
use rune_kit::{ButtonVariant, TextInput};

use opencode_ui::palette::{Pal, kit};
use opencode_ui::widgets::{BODY_MED, button};
use crate::InfiniteHost;
use super::{SMALL, chip, percent_slider, widgets::card_box, widgets::color_row, widgets::sound_row, widgets::toggle_row};

pub(crate) fn personalization_body<H: InfiniteHost + 'static>(s: &H, p: &Pal) -> El {
    let st = s.infinite();
    let look = &st.look;
    let cur_scheme = s.appearance_scheme();
    let cur_theme = s.appearance_theme();
    let cur_zoom = (s.appearance_zoom() * 100.0).round() as i32;
    let cur_motion = s.appearance_motion();

    let mut scheme_row = row().w_full().gap(8.0).flex_wrap();
    for (id, label) in [("system", "System"), ("light", "Light"), ("dark", "Dark")] {
        scheme_row = scheme_row.child(
            chip::<H>(p, &format!("inf-sch-{id}"), label, cur_scheme == id, false, "")
                .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                    tx.instant();
                    s.set_appearance_scheme(id, tx);
                }),
        );
    }

    let mut theme_col = col().w_full().gap(8.0);
    let all_themes = opencode_ui::themes::all();
    for chunk in all_themes.iter().collect::<Vec<_>>().chunks(3) {
        let mut r = row().w_full().gap(8.0);
        for tinfo in chunk {
            let tid = tinfo.id.clone();
            let tname = tinfo.name.clone();
            let active = cur_theme == tid;
            r = r.child(
                row()
                    .key(format!("inf-thm-{tid}"))
                    .role("button")
                    .grow(1.0)
                    .min_w(0.0)
                    .h(32.0)
                    .px(12.0)
                    .radius(10.0)
                    .center_y()
                    .fill(if active { p.bg_accent } else { p.layer2 })
                    .hover(if active { p.bg_accent } else { p.hover })
                    .press(p.pressed)
                    .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                        tx.instant();
                        s.set_appearance_theme(&tid, tx);
                    })
                    .child(text(tname).font(SMALL).color(if active { p.text } else { p.muted }).truncate().shrink()),
            );
        }
        theme_col = theme_col.child(r);
    }

    let rainbow_row = row()
        .w_full()
        .gap(8.0)
        .wrap()
        .child(
            chip::<H>(p, "inf-rb-text", "Text", look.rainbow_target == "text", false, "")
                .on_press_tx(|s: &mut H, tx: &mut Tx| {
                    tx.instant();
                    crate::set_rainbow_target(s, "text");
                }),
        )
        .child(
            chip::<H>(p, "inf-rb-bg", "Background", look.rainbow_target == "background", false, "")
                .on_press_tx(|s: &mut H, tx: &mut Tx| {
                    tx.instant();
                    crate::set_rainbow_target(s, "background");
                }),
        );

    let mut zoom_row = row().w_full().gap(8.0).wrap();
    for pct in [75, 80, 90, 100, 110, 125, 150] {
        let active = (cur_zoom - pct).abs() <= 2;
        zoom_row = zoom_row.child(
            chip::<H>(p, &format!("inf-zoom-{pct}"), &format!("{pct}%"), active, false, "")
                .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                    tx.instant();
                    s.set_appearance_zoom(pct as f32 / 100.0, tx);
                }),
        );
    }

    let mut motion_row = row().w_full().gap(8.0).wrap();
    for (id, label) in [("system", "System"), ("on", "Reduced"), ("off", "Full")] {
        motion_row = motion_row.child(
            chip::<H>(p, &format!("inf-mot-{id}"), label, cur_motion == id, false, "")
                .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                    tx.instant();
                    s.set_appearance_motion(id);
                }),
        );
    }

    let bg_pick_btn = button("Choose image or videoâ€¦", ButtonVariant::Ghost)
        .on_press_tx(|_s: &mut H, tx: &mut Tx| {
            let options = FileDialogOptions {
                title: "Choose background image or video".into(),
                ..Default::default()
            }
            .filter("Images and videos", &["png", "jpg", "jpeg", "gif", "webp", "bmp", "mp4", "m4v", "mov"]);
            tx.open_file(options, |s: &mut H, result, _| {
                if let Ok(Some(path)) = result {
                    crate::load_background_file(s, &path);
                }
            });
        })
        .build(kit(p));
    let bg_rm_btn = button("Remove", ButtonVariant::Ghost)
        .disabled(look.bg_path.is_empty())
        .on_press_tx(|s: &mut H, tx: &mut Tx| {
            tx.instant();
            crate::clear_background(s);
        })
        .build(kit(p));

    let bg_file_label = if look.bg_path.is_empty() {
        "PNG, JPG, GIF, WebP or an MP4/MOV video; GIFs and videos loop, videos play muted".to_string()
    } else {
        std::path::Path::new(&look.bg_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&look.bg_path)
            .to_string()
    };

    col()
        .key("inf-personalization-body")
        .w_full()
        .gap(18.0)
        .child(card_box(
            p,
            "inf-pers-theme",
            "Theme",
            "Applied at once, so you can judge it live.",
            col()
                .w_full()
                .gap(14.0)
                .child(text("Mode").font(BODY_MED).color(p.text))
                .child(scheme_row)
                .child(text("Theme").font(BODY_MED).color(p.text))
                .child(theme_col),
        ))
        .child(card_box(
            p,
            "inf-pers-rainbow",
            "Rainbow moves",
            "Only for the Rainbow theme: which part changes color.",
            col()
                .w_full()
                .gap(8.0)
                .child(rainbow_row)
                .child(text("Text: the letters change color. Background: the window changes color.").font(SMALL).color(p.faint)),
        ))
        .child(card_box(
            p,
            "inf-pers-fonts",
            "Font",
            "Any font installed on this computer. Empty means the default.",
            col()
                .w_full()
                .gap(10.0)
                .child(text("Interface font").font(BODY_MED).color(p.text))
                .child(
                    TextInput::new(&st.ui_font_input)
                        .placeholder("Inter")
                        .label("Interface font")
                        .width(None)
                        .height(34.0)
                        .on_edit(|s: &mut H| &mut s.infinite_mut().ui_font_input)
                        .build(kit(p)),
                )
                .child(text("Code font").font(BODY_MED).color(p.text))
                .child(
                    TextInput::new(&st.code_font_input)
                        .placeholder("OpenMono")
                        .label("Code font")
                        .width(None)
                        .height(34.0)
                        .on_edit(|s: &mut H| &mut s.infinite_mut().code_font_input)
                        .build(kit(p)),
                )
                .child(text("Terminal font").font(BODY_MED).color(p.text))
                .child(
                    TextInput::new(&st.terminal_font_input)
                        .placeholder("OpenMono")
                        .label("Terminal font")
                        .width(None)
                        .height(34.0)
                        .on_edit(|s: &mut H| &mut s.infinite_mut().terminal_font_input)
                        .build(kit(p)),
                )
                .child(
                    row().gap(8.0).child(
                        button("Apply fonts", ButtonVariant::Ghost)
                            .on_press_tx(|s: &mut H, tx: &mut Tx| {
                                tx.instant();
                                crate::apply_fonts(s, tx);
                            })
                            .build(kit(p)),
                    ),
                ),
        ))
        .child(card_box(
            p,
            "inf-pers-size",
            "Size",
            "Makes the whole app bigger or smaller.",
            zoom_row,
        ))
        .child(card_box(
            p,
            "inf-pers-motion",
            "Motion",
            "Turn off the moving parts of the interface.",
            motion_row,
        ))
        .child(card_box(
            p,
            "inf-pers-sounds",
            "Sound per event",
            "Each event has its own switch and its own sound. Everything stays on this computer.",
            col()
                .w_full()
                .gap(10.0)
                .child(sound_row(s, p, "agent", "Response ready", "The assistant finished answering."))
                .child(sound_row(s, p, "permissions", "Permission asked", "A tool needs your approval."))
                .child(sound_row(s, p, "questions", "Question asked", "The assistant is waiting for an answer."))
                .child(sound_row(s, p, "errors", "Error", "A turn ended in an error.")),
        ))
        .child(card_box(
            p,
            "inf-pers-iface-sound",
            "Interface sounds",
            "The small blips of the interface itself, separate from the notifications above.",
            toggle_row::<H>(
                p,
                "inf-t-iface-sound",
                "Interface sounds",
                "Clicks and confirmations inside the app.",
                s.appearance_interface_sounds(),
                |s, tx| {
                    tx.instant();
                    s.toggle_appearance_interface_sounds();
                },
            ),
        ))
        .child(card_box(
            p,
            "inf-pers-opacity",
            "Settings window",
            "How solid this window is. Lower shows more of what is behind it.",
            percent_slider::<H>(p, "inf-sl-dialog", "Window opacity", look.dialog_opacity, 0, |l| l.dialog_opacity, crate::step_dialog_opacity),
        ))
        .child(card_box(
            p,
            "inf-pers-dialog",
            "Window size",
            "Width and height in pixels. Dragging any edge or corner of this window does the same.",
            col()
                .w_full()
                .gap(8.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .wrap()
                        .center_y()
                        .child(
                            TextInput::new(&st.modal_w_input)
                                .placeholder("1120")
                                .label("Width")
                                .width(Some(96.0))
                                .height(34.0)
                                .on_edit(|s: &mut H| &mut s.infinite_mut().modal_w_input)
                                .build(kit(p)),
                        )
                        .child(
                            TextInput::new(&st.modal_h_input)
                                .placeholder("840")
                                .label("Height")
                                .width(Some(96.0))
                                .height(34.0)
                                .on_edit(|s: &mut H| &mut s.infinite_mut().modal_h_input)
                                .build(kit(p)),
                        )
                        .child(button("Apply", ButtonVariant::Ghost).on_press_tx(|s: &mut H, tx: &mut Tx| { tx.instant(); crate::apply_modal_size(s); }).build(kit(p)))
                        .child(button("Reset size", ButtonVariant::Ghost).on_press_tx(|s: &mut H, tx: &mut Tx| { tx.instant(); crate::reset_modal_size(s); }).build(kit(p))),
                )
                .child(text("Minimum 420 Ã— 320. Dragging the window's edges works too.").font(SMALL).color(p.faint)),
        ))
        .child(card_box(
            p,
            "inf-pers-bg",
            "Background",
            "Your own picture or video behind the window. It stays on this computer.",
            col()
                .w_full()
                .gap(8.0)
                .child(text("Background image").font(BODY_MED).color(p.text))
                .child(row().gap(10.0).wrap().center_y().child(bg_pick_btn).child(bg_rm_btn).child(text(bg_file_label).font(SMALL).color(p.faint)))
                .child(percent_slider::<H>(p, "inf-sl-bg", "Interface opacity", look.bg_opacity, 0, |l| l.bg_opacity, crate::step_bg_opacity))
                .child(text("Every panel, bar, card and field over the background follows this.").font(SMALL).color(p.faint))
                .child(percent_slider::<H>(p, "inf-sl-blur", "Background blur", look.bg_blur, 0, |l| l.bg_blur, crate::step_bg_blur))
                .child(
                    row()
                        .gap(8.0)
                        .wrap()
                        .center_y()
                        .child(text("Fit").font(SMALL).color(p.muted).w(140.0))
                        .child(chip::<H>(p, "inf-fit-fill", "Fill the window", look.bg_fit != "fit", false, "").on_press_tx(|s: &mut H, tx: &mut Tx| {
                            tx.instant();
                            crate::set_bg_fit(s, "fill");
                        }))
                        .child(chip::<H>(p, "inf-fit-fit", "Show all of it", look.bg_fit == "fit", false, "").on_press_tx(|s: &mut H, tx: &mut Tx| {
                            tx.instant();
                            crate::set_bg_fit(s, "fit");
                        }))
                        .child(if crate::is_video_path(&look.bg_path) {
                            chip::<H>(p, "inf-bg-pause", if look.bg_paused { "Play video" } else { "Pause video" }, false, false, "")
                                .on_press_tx(|s: &mut H, tx: &mut Tx| {
                                    tx.instant();
                                    crate::toggle_bg_paused(s);
                                })
                        } else {
                            el()
                        }),
                ),
        ))
        .child(card_box(
            p,
            "inf-pers-accent",
            "Accent color",
            "Links, sliders, switches and highlights, over any theme.",
            color_row::<H>(
                p,
                "inf-c-accent",
                "Accent color",
                &look.accent_color,
                "The theme's own accent",
                "{color} on every theme",
                &st.accent_color_input,
                |s| &mut s.infinite_mut().accent_color_input,
                |s, hex| crate::set_accent_color(s, hex),
                |s| {
                    let c = s.infinite().accent_color_input.text.clone();
                    crate::set_accent_color(s, &c);
                },
                |s| crate::set_accent_color(s, ""),
            ),
        ))
        .child(card_box(
            p,
            "inf-pers-look",
            "Your look",
            "Save every look setting to a file, load one, or go back to the defaults. The background file itself is not copied.",
            col()
                .w_full()
                .gap(8.0)
                .child(
                    row()
                        .gap(8.0)
                        .wrap()
                        .center_y()
                        .child(
                            button("Exportâ€¦", ButtonVariant::Ghost)
                                .on_press_tx(|_s: &mut H, tx: &mut Tx| {
                                    let options = FileDialogOptions {
                                        title: "Save look".into(),
                                        file_name: Some("opencode-look.json".into()),
                                        ..Default::default()
                                    }
                                    .filter("Look", &["json"]);
                                    tx.save_file(options, |s: &mut H, result, _| {
                                        if let Ok(Some(path)) = result {
                                            crate::export_look(s, &path);
                                        }
                                    });
                                })
                                .build(kit(p)),
                        )
                        .child(
                            button("Importâ€¦", ButtonVariant::Ghost)
                                .on_press_tx(|_s: &mut H, tx: &mut Tx| {
                                    let options = FileDialogOptions { title: "Load look".into(), ..Default::default() }.filter("Look", &["json"]);
                                    tx.open_file(options, |s: &mut H, result, _| {
                                        if let Ok(Some(path)) = result {
                                            crate::import_look(s, &path);
                                        }
                                    });
                                })
                                .build(kit(p)),
                        )
                        .child(
                            button("Reset look", ButtonVariant::Ghost)
                                .on_press_tx(|s: &mut H, tx: &mut Tx| {
                                    tx.instant();
                                    crate::reset_look(s);
                                })
                                .build(kit(p)),
                        ),
                )
                .child(match &st.look_note {
                    Some((ok, msg)) => text(msg.clone()).font(SMALL).color(if *ok { p.muted } else { p.danger }),
                    None => el(),
                }),
        ))
        .child(card_box(
            p,
            "inf-pers-text",
            "Text color",
            "One color for all the text, over any theme.",
            color_row::<H>(
                p,
                "inf-c-text",
                "Text color",
                &look.text_color,
                "The theme's own colors; the Rainbow theme changes them when its target is Text",
                "{color} on every theme",
                &st.text_color_input,
                |s| &mut s.infinite_mut().text_color_input,
                |s, hex| crate::set_look_colors(s, Some(hex), None, None),
                |s| {
                    let c = s.infinite().text_color_input.text.clone();
                    crate::set_look_colors(s, Some(&c), None, None);
                },
                |s| crate::set_look_colors(s, Some(""), None, None),
            ),
        ))
        .child(card_box(
            p,
            "inf-pers-composer",
            "Composer box",
            "Color, outline and transparency of the box where you write messages.",
            col()
                .w_full()
                .gap(8.0)
                .child(color_row::<H>(
                    p,
                    "inf-c-comp",
                    "Composer box color",
                    &look.composer_color,
                    "The theme's own color",
                    "{color} on the composer",
                    &st.composer_color_input,
                    |s| &mut s.infinite_mut().composer_color_input,
                    |s, hex| crate::set_look_colors(s, None, Some(hex), None),
                    |s| {
                        let c = s.infinite().composer_color_input.text.clone();
                        crate::set_look_colors(s, None, Some(&c), None);
                    },
                    |s| crate::set_look_colors(s, None, Some(""), None),
                ))
                .child(color_row::<H>(
                    p,
                    "inf-c-comp-border",
                    "Composer outline",
                    &look.composer_border,
                    "No outline",
                    "{color} outline around the composer",
                    &st.composer_border_input,
                    |s| &mut s.infinite_mut().composer_border_input,
                    |s, hex| crate::set_composer_border(s, hex),
                    |s| {
                        let c = s.infinite().composer_border_input.text.clone();
                        crate::set_composer_border(s, &c);
                    },
                    |s| crate::set_composer_border(s, ""),
                ))
                .child(percent_slider::<H>(p, "inf-sl-comp", "Box opacity", look.composer_opacity, 0, |l| l.composer_opacity, crate::step_composer_opacity)),
        ))
        .child(card_box(
            p,
            "inf-pers-recovery",
            "Changing-IP box",
            "Color and transparency of the notice shown while the exit IP is changing.",
            col()
                .w_full()
                .gap(8.0)
                .child(color_row::<H>(
                    p,
                    "inf-c-rec",
                    "Changing-IP box color",
                    &look.recovery_color,
                    "The theme's danger color",
                    "{color} on the notice",
                    &st.recovery_color_input,
                    |s| &mut s.infinite_mut().recovery_color_input,
                    |s, hex| crate::set_look_colors(s, None, None, Some(hex)),
                    |s| {
                        let c = s.infinite().recovery_color_input.text.clone();
                        crate::set_look_colors(s, None, None, Some(&c));
                    },
                    |s| crate::set_look_colors(s, None, None, Some("")),
                ))
                .child(percent_slider::<H>(p, "inf-sl-rec", "Box opacity", look.recovery_opacity, 0, |l| l.recovery_opacity, crate::step_recovery_opacity)),
        ))
}

