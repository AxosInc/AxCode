use rune::{El, Icon, el, icon, row};
use rune_theme_opencode::icons as ic;

use crate::palette::{Elevate as _, Pal};
use opencode_kit::SessionMode;

pub static HAMMER: Icon = Icon {
    name: "hammer",
    view: 16.0,
    body: r#"<path d="M9.2 2.6l4.2 4.2-.1.1-1.6 1.6-.1-.1-1.1 1.1.1.1-4.6 4.6-2.3-.1-.1-2.3 4.6-4.6.1.1 1.1-1.1-.1-.1 1.6-1.6z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/><path d="M4.6 8.8l2.6 2.6" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#,
};

pub static BOLT: Icon = Icon {
    name: "bolt",
    view: 16.0,
    body: r#"<path d="M9.1 1.9L3.8 8.9h3.7l-.7 5.2 5.4-7.1H8.6l.5-5.1z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" stroke-linecap="round"/>"#,
};

pub fn glyph(mode: SessionMode, color: rune::Color) -> El {
    match mode {
        SessionMode::Build => icon(&HAMMER, 14.0).color(color),
        SessionMode::Plan => icon(&ic::MAGNIFYING_GLASS, 14.0).color(color),
        SessionMode::Auto => icon(&BOLT, 14.0).color(color),
    }
}

fn label(mode: SessionMode) -> String {
    match mode {
        SessionMode::Build => opencode_i18n::t!("composer.mode.build"),
        SessionMode::Plan => opencode_i18n::t!("composer.mode.plan"),
        SessionMode::Auto => opencode_i18n::t!("composer.mode.auto"),
    }
    .to_owned()
}

/// Three-detent Build/Plan/Auto lever: 88x24 track, 28x20 nub, 14px glyphs.
pub fn switch<H: 'static>(p: &Pal, key: &str, mode: SessionMode, on: impl Fn(&mut H, SessionMode, &mut rune::Tx) + Clone + 'static) -> El {
    let nub = el()
        .key(format!("{key}-nub"))
        .pin(Some(2.0 + mode.index() * 28.0), None, Some(2.0), None)
        .size(28.0, 20.0)
        .radius(6.0)
        .fill(p.bg_base)
        .elevate(p.raised);
    let seq = row()
        .key(format!("{key}-detents"))
        .pl(2.0)
        .h(24.0)
        .gap(0.0)
        .center_y();
    let buttons = SessionMode::ALL.into_iter().fold(seq, |r, m| {
        let active = m == mode;
        let color = if !active {
            p.faint
        } else {
            match m {
                SessionMode::Build => p.text,
                SessionMode::Plan => p.warning,
                SessionMode::Auto => p.accent,
            }
        };
        let handler = on.clone();
        let name = label(m);
        r.child(
            el()
                .key(format!("{key}-{}", m.name()))
                .role("radio")
                .label(name.clone())
                .help(name)
                .size(28.0, 20.0)
                .radius(6.0)
                .center()
                .hover(p.hover)
                .press(p.pressed)
                .child(glyph(m, color))
                .on_press_tx(move |s: &mut H, tx| handler(s, m, tx)),
        )
    });
    el()
        .key(key.to_owned())
        .role("radiogroup")
        .label(opencode_i18n::t!("composer.mode.label"))
        .size(88.0, 24.0)
        .radius(8.0)
        .fill(p.layer2)
        .box_shadow(Pal::ring_in(p.border_muted))
        .child(nub)
        .child(buttons)
}
