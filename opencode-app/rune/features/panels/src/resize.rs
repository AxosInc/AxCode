
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Resize {
    #[default]
    Idle,
    Dragging { from: f32, was: Option<f32> },
}

#[derive(Clone, Copy, Debug)]
pub enum ResizeEvent {
    Down { size: f32, stored: Option<f32>, clicks: u32 },
    Move { by: f32 },
    Up { cancelled: bool },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ResizeEffect {
    None,
    Size(f32),
    Restore(Option<f32>),
}

impl Resize {
    pub fn dragging(self) -> bool {
        self != Self::Idle
    }

    pub fn step(&mut self, event: ResizeEvent) -> ResizeEffect {
        let (next, effect) = match (*self, event) {
            (_, ResizeEvent::Down { size, stored, clicks: ..=1 }) => (Self::Dragging { from: size, was: stored }, ResizeEffect::None),
            (Self::Dragging { from, was }, ResizeEvent::Move { by }) => (Self::Dragging { from, was }, ResizeEffect::Size(from + by)),
            (Self::Dragging { was, .. }, ResizeEvent::Up { cancelled: true }) => (Self::Idle, ResizeEffect::Restore(was)),
            (_, ResizeEvent::Up { .. }) => (Self::Idle, ResizeEffect::None),
            (state, ResizeEvent::Down { .. } | ResizeEvent::Move { .. }) => (state, ResizeEffect::None),
        };
        *self = next;
        effect
    }
}