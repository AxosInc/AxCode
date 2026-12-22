
use rune::{Drag, El, Phase, PointerButton, Tx};

use super::PopupHost;

#[derive(Debug, Default, PartialEq, Eq)]
pub enum Press {
    #[default]
    Idle,
    Down { anchor: String },
}

pub enum Event<'a> {
    Down { anchor: &'a str },
    Up { on_trigger: bool },
    Cancel,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    Armed,
    PickUnder { anchor: String },
    Nothing,
}

pub fn step(state: &mut Press, event: Event<'_>) -> Effect {
    match event {
        Event::Down { anchor } => {
            *state = Press::Down { anchor: anchor.to_owned() };
            Effect::Armed
        }
        Event::Up { on_trigger: true } | Event::Cancel => {
            *state = Press::Idle;
            Effect::Nothing
        }
        Event::Up { on_trigger: false } => match std::mem::take(state) {
            Press::Down { anchor } => Effect::PickUnder { anchor },
            Press::Idle => Effect::Nothing,
        },
    }
}

pub fn menu_button<S: PopupHost + 'static>(el: El, anchor: impl Into<String>, open: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let anchor: String = anchor.into();
    let (pressed, clicked) = (anchor.clone(), anchor);
    let el = if super::PRESS_ON_DOWN { el.press_on_down() } else { el };
    el.on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| {
        let event = match d.phase {
            Phase::Down
                if super::PRESS_ON_DOWN
                    && tx.button() == PointerButton::Primary
                    && !crate::style::touch_controls()
                    && !s.popup().open_at(&pressed) =>
            {
                Event::Down { anchor: &pressed }
            }
            Phase::Up if d.cancelled() => Event::Cancel,
            Phase::Up => Event::Up { on_trigger: (0.0..=d.w).contains(&d.x) && (0.0..=d.h).contains(&d.y) },
            _ => return tx.live_only(),
        };
        if matches!(s.popup().press, Press::Idle) && !matches!(event, Event::Down { .. }) {
            return tx.live_only();
        }
        let at = d.window_point();
        match step(&mut s.popup_mut().press, event) {
            Effect::Armed => {}
            Effect::PickUnder { anchor } => {
                if !s.popup().open_at(&anchor) || !super::state::pick_at(s, at, tx) {
                    tx.live_only();
                }
            }
            Effect::Nothing => tx.live_only(),
        }
    })
    .on_press_tx(move |s: &mut S, tx: &mut Tx| {
        if !tx.by_keys() && s.popup().open_at(&clicked) {
            super::dismiss(s, tx);
        } else {
            open(s, tx);
        }
    })
}

pub trait MenuButton {
    fn menu_button<S: PopupHost + 'static>(self, anchor: impl Into<String>, open: impl Fn(&mut S, &mut Tx) + 'static) -> El;
}

impl MenuButton for El {
    fn menu_button<S: PopupHost + 'static>(self, anchor: impl Into<String>, open: impl Fn(&mut S, &mut Tx) + 'static) -> El {
        menu_button(self, anchor, open)
    }
}