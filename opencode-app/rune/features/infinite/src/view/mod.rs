use rune::{Color, Cx, Drag, El, TextStyle, Transition, Tx, col, el, icon, row, text};

use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::{Elevate as _, Pal};
use opencode_ui::scroller::{Bar, scroller};
use opencode_ui::widgets::{BODY, DIALOG_CLOSE, dialog_window};
use crate::{DialogKind, InfiniteHost};

use opencode_ui::focus::FocusExt;
pub(crate) fn scale_alpha(c: Color, pct: u8) -> Color {
    Color {
        a: c.a * (pct as f32 / 100.0),
        ..c
    }
}

pub fn faded_pal(p: &Pal, pct: u8, accent: Option<Color>) -> Pal {
    let mut f = *p;
    if let Some(c) = accent {
        f.accent = c;
        f.accent_hover = c;
    }
    for c in [
        &mut f.bg_base,
        &mut f.bg_deep,
        &mut f.layer1,
        &mut f.layer2,
        &mut f.layer3,
        &mut f.hover,
        &mut f.pressed,
        &mut f.bg_accent,
        &mut f.row_active,
        &mut f.frost,
        &mut f.search_bg,
        &mut f.inline_code_bg,
        &mut f.border,
        &mut f.border_muted,
        &mut f.code_bg,
        &mut f.danger_bg,
        &mut f.danger_border,
        &mut f.lift,
        &mut f.shadow,
        &mut f.shadow_far,
    ] {
        *c = scale_alpha(*c, pct);
    }
    for s in f.raised.iter_mut().chain(f.floating.iter_mut()).chain(f.overlay.iter_mut()) {
        s.color = scale_alpha(s.color, pct);
    }
    f
}

pub fn faded_pal_static(p: &'static Pal, pct: u8, accent: Option<Color>) -> &'static Pal {
    use std::collections::HashMap;
    thread_local! {
        static CACHE: std::cell::RefCell<HashMap<(usize, u64, u8, String), &'static Pal>> = Default::default();
    }
    if pct >= 100 && accent.is_none() {
        return p;
    }
    CACHE.with(|cache| {
        *cache
            .borrow_mut()
            .entry((p as *const Pal as usize, p.generation, pct, format!("{accent:?}")))
            .or_insert_with(|| Box::leak(Box::new(faded_pal(p, pct, accent))))
    })
}

pub(crate) fn percent_slider<H: InfiniteHost + 'static>(
    p: &Pal,
    key: &str,
    label: &str,
    value: u8,
    min: u8,
    current: fn(&crate::LookSettings) -> u8,
    step: fn(&mut dyn InfiniteHost, i16),
) -> El {
    let span = (100 - min).max(1) as f32;
    let frac = (value.saturating_sub(min) as f32 / span).clamp(0.0, 1.0);
    let track = el()
        .key(format!("{key}-track"))
        .role("slider")
        .label(label.to_owned())
        .grow(1.0)
        .min_w(80.0)
        .h(22.0)
        .center_y()
        .child(
            el().w_full()
                .h(6.0)
                .radius(3.0)
                .fill(p.layer3)
                .child(el().w_frac(frac).h_full().radius(3.0).fill(p.accent)),
        )
        .drag_threshold(0.0)
        .on_drag(move |s: &mut H, d: &mut Drag, tx: &mut Tx| {
            if d.w > 0.0 {
                let target = (min as f32 + (d.x / d.w).clamp(0.0, 1.0) * span).round() as i16;
                let now = current(&s.infinite().look) as i16;
                if target != now {
                    step(s, target - now);
                }
            }
            tx.instant();
        });
    row()
        .key(key.to_owned())
        .w_full()
        .gap(12.0)
        .center_y()
        .child(text(label.to_owned()).font(SMALL).color(p.muted).w(140.0))
        .child(track)
        .child(text(format!("{value}%")).font(SMALL).color(p.text).w(40.0))
}

pub(crate) const TITLE: TextStyle = TextStyle::new(15.0, 530.0).lh(20.0).tracking(-0.13);
pub(crate) const SMALL: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0).tracking(-0.02);
pub(crate) const PILL_TEXT: TextStyle = TextStyle::new(11.5, 450.0).lh(16.0);

pub(crate) fn chip<H: InfiniteHost + 'static>(
    p: &Pal,
    key: &str,
    label: &str,
    active: bool,
    disabled: bool,
    help: &str,
) -> El {
    let fg = if active { p.text } else { p.muted };
    let mut b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .h(22.0)
        .px(8.0)
        .radius(6.0)
        .center_y()
        .focus_inset(p)
        .fill(if active { p.bg_accent } else { p.layer2 })
        .child(text(label.to_owned()).font(SMALL).color(fg));
    if !help.is_empty() {
        b = b.help(help.to_owned());
    }
    if disabled {
        b.opacity(0.5)
    } else {
        b.hover(if active { p.bg_accent } else { p.hover })
            .press(p.pressed)
    }
}

pub(crate) fn bar_btn(p: &Pal, key: &str, label: &str, disabled: bool) -> El {
    let b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .h(26.0)
        .px(10.0)
        .radius(6.0)
        .center_y()
        .focus_inset(p)
        .fill(p.layer2)
        .child(text(label.to_owned()).font(SMALL).color(p.text));
    if disabled {
        b.opacity(0.5)
    } else {
        b.hover(p.hover).press(p.pressed)
    }
}


pub fn dialog_layer<H: InfiniteHost + 'static>(s: &H, p: &Pal, cx: &Cx<H>) -> Vec<El> {
    let kind = s.infinite().dialog;
    if kind == DialogKind::Closed {
        return Vec::new();
    }
    let st = s.infinite();
    let faded = faded_pal(p, st.look.dialog_opacity, crate::parse_hex_color(&st.look.accent_color));
    let p = &faded;
    let win = dialog_window(cx, s.zoom());
    let is_settings = matches!(
        kind,
        DialogKind::SettingsBasic | DialogKind::SettingsAdvanced | DialogKind::Personalization
    );
    let max_w = (win[0] - 48.0).max(420.0);
    let max_h = (win[1] - 48.0).max(320.0);
    let w = if is_settings {
        st.look.modal_w.min(max_w).max(420.0)
    } else {
        DialogSize::Large.width(win[0]).min(max_w).max(480.0)
    };
    let h = if is_settings {
        st.look.modal_h.min(max_h).max(320.0)
    } else {
        DialogSize::Large.height(win[1]).min(max_h).max(420.0)
    };

    let (title, subtitle) = match kind {
        DialogKind::Status => (
            "Connection",
            "What works on this computer. Fix connection tries them in order and leaves the best one in place.",
        ),
        DialogKind::Providers => (
            "Providers",
            "DeepAI signs in with your DeepAI account. OmniRoute accepts a local or remote OpenAI-compatible URL and its API key. Both stay on this computer.",
        ),
        DialogKind::SettingsBasic | DialogKind::SettingsAdvanced | DialogKind::Personalization => (
            "Settings",
            "Connection and appearance. Basic has what most people need.",
        ),
        DialogKind::Closed => ("", ""),
    };

    let header = row()
        .key("inf-dialog-head")
        .w_full()
        .px(24.0)
        .pt(20.0)
        .pb(12.0)
        .gap(12.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(text(title.to_owned()).font(TITLE).color(p.text))
                .child(text(subtitle.to_owned()).font(SMALL).color(p.faint).w_full().wrap()),
        )
        .child(
            row()
                .key("inf-dialog-close")
                .role("button")
                .label("Close")
                .size(28.0, 28.0)
                .radius(6.0)
                .center()
                .hover(p.hover)
                .press(p.pressed)
                .on_press_tx(|s: &mut H, tx: &mut Tx| crate::close_dialog(s, tx))
                .child(icon(&DIALOG_CLOSE, 16.0).color(p.icon_muted)),
        );

    let tab_btn = |id: DialogKind, label: &str| {
        let active = st.dialog == id;
        row()
            .key(format!("inf-tab-{label}"))
            .role("button")
            .h(32.0)
            .px(18.0)
            .radius(10.0)
            .center_y()
            .fill(if active { p.bg_accent } else { Color::TRANSPARENT })
            .hover(if active { p.bg_accent } else { p.hover })
            .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                tx.instant();
                crate::open_dialog(s, id);
            })
            .child(text(label.to_owned()).font(BODY).color(if active { p.text } else { p.muted }))
    };

    let mut card = col()
        .key("infinite-dialog-card")
        .w(w)
        .h(h)
        .radius(14.0)
        .fill(p.bg_base)
        .elevate(p.overlay)
        .border(0.5, p.border_muted)
        .clip_soft(0.0)
        .modal(true, |s: &mut H| crate::close_dialog(s, &mut Tx::default()))
        .child(header);

    if is_settings {
        let mut pill = row()
            .key("inf-settings-tabs")
            .padding(4.0)
            .gap(4.0)
            .radius(14.0)
            .fill(p.layer1)
            .border(0.5, p.border_muted)
            .child(tab_btn(DialogKind::SettingsBasic, "Basic"));
        if st.show_all_modes {
            pill = pill.child(tab_btn(DialogKind::SettingsAdvanced, "Advanced"));
        }
        pill = pill.child(tab_btn(DialogKind::Personalization, "Personalization"));
        card = card.child(row().w_full().px(24.0).pb(12.0).pt(4.0).child(pill));
    }

    let body_content = match kind {
        DialogKind::Status => status_body(s, p),
        DialogKind::SettingsBasic => basic_settings_body(s, p),
        DialogKind::SettingsAdvanced => advanced_settings_body(s, p),
        DialogKind::Providers => providers_body(s, p),
        DialogKind::Personalization => personalization_body(s, p),
        DialogKind::Closed => col(),
    };
    let scroll = scroller("inf-dialog-scroll")
        .bar(Bar::MenuScroll)
        .build::<H>(
            p,
            col().w_full().grow(1.0).shrink().min_h(0.0),
            col().w_full().px(24.0).pb(24.0).pt(4.0).child(body_content),
        );

    card = card.child(scroll);

    let scrim = el()
        .key("infinite-dialog-scrim")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(p.scrim)
        .transition(Transition::none());
    let modal = col()
        .key("infinite-dialog-modal")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .transition(Transition::none())
        .child(card)
        .raise();
    vec![scrim, modal]
}


mod advanced;
mod basic;
mod chrome;
mod overlays;
mod personalization;
mod providers;
mod status;
mod widgets;

pub use chrome::{bottom_bar, header_tokens};
pub use overlays::{dictate_button, recovery_banner};
pub(crate) use advanced::advanced_settings_body;
pub(crate) use basic::basic_settings_body;
pub(crate) use personalization::personalization_body;
pub(crate) use providers::providers_body;
pub(crate) use status::status_body;