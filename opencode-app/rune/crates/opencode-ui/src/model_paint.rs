
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Idle { suppress_click: bool },
    Painting { visible: bool, last: String },
}

impl Default for State {
    fn default() -> Self {
        Self::Idle { suppress_click: false }
    }
}

pub enum Event<'a> {
    RowPressed { key: &'a str, visible: bool },
    RowEntered { key: &'a str },
    PointerReleased,
    PointerCancelled,
    PointerIgnored,
    ClickConsumed,
    Disposed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effect {
    pub key: String,
    pub visible: bool,
}

pub fn step(state: &mut State, event: Event<'_>) -> Option<Effect> {
    match event {
        Event::Disposed => {
            *state = State::Idle { suppress_click: false };
            None
        }
        Event::PointerIgnored | Event::ClickConsumed => {
            if matches!(state, State::Idle { suppress_click: true }) {
                *state = State::Idle { suppress_click: false };
            }
            None
        }
        Event::RowPressed { key, visible } => {
            if matches!(state, State::Painting { .. }) {
                return None;
            }
            let next = !visible;
            *state = State::Painting { visible: next, last: key.to_owned() };
            Some(Effect { key: key.to_owned(), visible: next })
        }
        Event::PointerCancelled => {
            if matches!(state, State::Painting { .. }) {
                *state = State::Idle { suppress_click: false };
            }
            None
        }
        Event::PointerReleased => {
            if matches!(state, State::Painting { .. }) {
                *state = State::Idle { suppress_click: true };
            }
            None
        }
        Event::RowEntered { key } => {
            let State::Painting { visible, last } = state else { return None };
            if last == key {
                return None;
            }
            *last = key.to_owned();
            Some(Effect { key: key.to_owned(), visible: *visible })
        }
    }
}

#[derive(Default)]
pub struct PaintTracker {
    pub state: State,
    rects: RefCell<HashMap<String, [f32; 4]>>,
}

impl PaintTracker {
    pub fn record_rect(&self, key: &str, rect: [f32; 4]) {
        self.rects.borrow_mut().insert(key.to_owned(), rect);
    }

    pub fn hit(&self, pt: [f32; 2]) -> Option<String> {
        let [px, py] = pt;
        self.rects.borrow().iter().find_map(|(k, &[x, y, w, h])| {
            (px >= x && px <= x + w && py >= y && py <= y + h).then(|| k.clone())
        })
    }

    pub fn painting(&self) -> bool {
        matches!(self.state, State::Painting { .. })
    }

    pub fn suppresses_click(&self) -> bool {
        matches!(self.state, State::Painting { .. } | State::Idle { suppress_click: true })
    }

    pub fn step(&mut self, event: Event<'_>) -> Option<Effect> {
        step(&mut self.state, event)
    }

    pub fn reset(&mut self) {
        let _ = self.step(Event::Disposed);
        self.rects.borrow_mut().clear();
    }
}