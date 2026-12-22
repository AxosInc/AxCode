
use rune::{Color, El};

use crate::palette::Pal;

pub const WIDTH: f32 = 2.0;
pub const OFFSET: f32 = 2.0;
pub const INSET: f32 = -2.0;

pub fn color(p: &Pal) -> Color {
    p.v2.border_focus
}

pub fn split_half(half: El, p: &Pal, radius: f32, trailing: bool) -> El {
    let rtl = opencode_i18n::direction() == opencode_i18n::Direction::Rtl;
    let corners = if trailing == rtl { [radius, 0.0, 0.0, radius] } else { [0.0, radius, radius, 0.0] };
    half.corners(corners).focus_inset(p)
}

pub trait FocusExt {
    fn focus_default(self, p: &Pal) -> Self;
    fn focus_inset(self, p: &Pal) -> Self;
}

impl FocusExt for El {
    fn focus_default(self, p: &Pal) -> Self {
        self.focus_ring(WIDTH, OFFSET, color(p))
    }

    fn focus_inset(self, p: &Pal) -> Self {
        self.focus_ring(WIDTH, INSET, color(p))
    }
}