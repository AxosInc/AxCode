
pub mod event_row;
pub mod events;
pub mod label;
pub mod rules;

use rune::{El, row, text};

use crate::palette::Pal;

pub fn tag(p: &Pal, label: &str, danger: bool) -> El {
    let (fill, border, ink) = if danger {
        (p.danger_bg, p.danger_border, p.danger)
    } else {
        (p.layer2, p.border, p.muted)
    };
    row()
        .key(format!("tag-{label}"))
        .h(16.0)
        .px(4.0)
        .center()
        .radius(2.0)
        .border(0.5, border)
        .border_layout()
        .fill(fill)
        .child(text(label.to_owned()).font(TAG).color(ink).offset(0.0, 1.0))
}

const TAG: rune::TextStyle = rune::TextStyle::new(11.0, 530.0).lh(11.0).tracking(0.05);