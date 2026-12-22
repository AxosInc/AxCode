
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use rune::{ScrollPos, Waker};

const MARGIN: f32 = 2.0 * 32.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Seen { offset: f32, height: f32 },
    Built { offset: f32, height: f32, built: (f32, f32) },
    Moved { offset: f32, height: f32 },
}

impl Default for State {
    fn default() -> Self {
        State::Seen { offset: 0.0, height: 0.0 }
    }
}

enum Event {
    Scrolled { offset: f32, height: f32 },
    Built((f32, f32)),
    Taken,
}

impl State {
    fn at(self) -> (f32, f32) {
        match self {
            State::Seen { offset, height } | State::Built { offset, height, .. } | State::Moved { offset, height } => (offset, height),
        }
    }

    fn step(&mut self, event: Event) -> bool {
        match (*self, event) {
            (State::Built { built, .. }, Event::Scrolled { offset, height }) => {
                let inside = offset >= built.0 && offset + height <= built.1;
                *self = if inside { State::Built { offset, height, built } } else { State::Moved { offset, height } };
                !inside
            }
            (State::Moved { .. }, Event::Scrolled { offset, height }) => {
                *self = State::Moved { offset, height };
                false
            }
            (State::Seen { .. }, Event::Scrolled { offset, height }) => {
                *self = State::Seen { offset, height };
                false
            }
            (state, Event::Built(built)) => {
                let (offset, height) = state.at();
                *self = State::Built { offset, height, built };
                false
            }
            (State::Moved { offset, height }, Event::Taken) => {
                *self = State::Seen { offset, height };
                true
            }
            (_, Event::Taken) => false,
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Band(Rc<Cell<State>>);

impl Band {
    pub fn window(&self, fallback_height: f32) -> Range<f32> {
        let (offset, _) = self.0.get().at();
        let height = fallback_height;
        (offset - MARGIN).max(0.0)..offset + height + MARGIN
    }

    pub fn built(&self, window: &Range<f32>) {
        let mut s = self.0.get();
        s.step(Event::Built((window.start, window.end)));
        self.0.set(s);
    }

    pub fn watch(&self, waker: Option<Waker>) -> impl Fn(ScrollPos) + 'static {
        let cell = self.0.clone();
        move |at: ScrollPos| {
            let mut s = cell.get();
            let wake = s.step(Event::Scrolled { offset: at.offset[1], height: at.viewport[1] });
            cell.set(s);
            if wake && let Some(w) = &waker {
                w();
            }
        }
    }

    pub fn moved(&self) -> bool {
        let mut s = self.0.get();
        let moved = s.step(Event::Taken);
        self.0.set(s);
        moved
    }
}