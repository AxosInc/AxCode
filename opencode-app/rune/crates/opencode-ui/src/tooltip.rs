
use rune::{Color, El, TextStyle, text};

use crate::palette::Pal;

pub const COMPACT_PADDING: (f32, f32) = (6.0, 4.0);

pub const COMPACT_LINE_HEIGHT: f32 = 16.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TooltipTextVariant {
    #[default]
    Base,
    Muted,
    Faint,
    Accent,
    Warning,
}

impl TooltipTextVariant {
    pub fn color(self, p: &Pal) -> Color {
        match self {
            TooltipTextVariant::Base => p.text,
            TooltipTextVariant::Muted => p.muted,
            TooltipTextVariant::Faint => p.faint,
            TooltipTextVariant::Accent => p.accent,
            TooltipTextVariant::Warning => p.warning,
        }
    }
}

pub fn compact_text_style(base: TextStyle) -> TextStyle {
    base.lh(COMPACT_LINE_HEIGHT)
}

pub fn tooltip_text(p: &Pal, variant: TooltipTextVariant, label: impl Into<String>) -> El {
    let style = TextStyle::new(11.0, 530.0)
        .lh(COMPACT_LINE_HEIGHT)
        .tracking(0.05)
        .features("'tnum' 1");
    text(label).font(style).color(variant.color(p))
}