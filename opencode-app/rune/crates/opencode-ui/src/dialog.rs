
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialogSize {
    #[default]
    Normal,
    Tall,
    Large,
    XLarge,
    Fullscreen,
}

impl DialogSize {
    pub fn width(self, win_w: f32) -> f32 {
        let w = match self {
            DialogSize::Normal | DialogSize::Tall => 480.0,
            DialogSize::Large => 680.0,
            DialogSize::XLarge => 880.0,
            DialogSize::Fullscreen => return (win_w - 32.0).max(0.0),
        };
        (win_w - 32.0).min(w).max(0.0)
    }

    pub fn height(self, win_h: f32) -> f32 {
        match self {
            DialogSize::Normal => (win_h - 32.0).min(368.0),
            DialogSize::Tall | DialogSize::Large => (win_h - 96.0).min(600.0),
            DialogSize::XLarge => (win_h - 96.0).min(680.0),
            DialogSize::Fullscreen => win_h - 32.0,
        }
        .max(0.0)
    }

    pub fn max_height(self, win_h: f32, anchored: bool) -> f32 {
        if anchored || self != DialogSize::Normal { self.height(win_h) } else { (win_h - 32.0).max(0.0) }
    }

    pub fn top(self, win_h: f32) -> f32 {
        ((win_h - self.height(win_h)) / 2.0).max(0.0)
    }
}