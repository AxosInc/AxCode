
use std::ops::Range;

use rune::machine::{Attempt, Effects, Seq};

pub const SETTLE: f64 = 0.15;

pub type Ident = Vec<(String, Range<usize>)>;

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub session: String,
    pub text: String,
    pub truncated: bool,
    pub backward: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    Shown(Offer),
    Dismissed(Ident),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settle {
    pub attempt: Attempt,
    pub due: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Toolbar {
    pub phase: Phase,
    pub pressing: bool,
    pub settle: Option<Settle>,
}

pub enum Event<'a> {
    Changed { cleared: bool, dragging: bool, now: f64 },
    Due { now: f64 },
    Read { offer: Option<Offer>, ident: &'a Ident },
    Escape { ident: Option<Ident> },
    Reset,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    WakeAt(f64),
    Read,
}

pub fn step(seq: &mut Seq, t: &mut Toolbar, event: Event<'_>) -> Effects<Effect> {
    match event {
        Event::Changed { cleared: true, .. } | Event::Reset => {
            let pressing = t.pressing && !matches!(event, Event::Reset);
            *t = Toolbar { phase: Phase::Idle, pressing, settle: None };
            Effects::none()
        }
        Event::Changed { dragging: true, .. } => {
            *t = Toolbar { phase: Phase::Idle, pressing: true, settle: None };
            Effects::none()
        }
        Event::Changed { now, .. } => {
            let settle = Settle { attempt: seq.next(), due: now + SETTLE };
            t.pressing = false;
            t.settle = Some(settle);
            Effects::one(Effect::WakeAt(settle.due))
        }
        Event::Due { now } => match t.settle {
            Some(s) if !t.pressing && now + 1e-3 >= s.due => {
                t.settle = None;
                Effects::one(Effect::Read)
            }
            _ => Effects::none(),
        },
        Event::Read { offer, ident } => {
            if matches!(&t.phase, Phase::Dismissed(d) if d == ident) {
                return Effects::none();
            }
            t.phase = offer.map_or(Phase::Idle, Phase::Shown);
            Effects::none()
        }
        Event::Escape { ident } => {
            if !matches!(t.phase, Phase::Shown(_)) {
                return Effects::none();
            }
            t.settle = None;
            t.phase = ident.map_or(Phase::Idle, Phase::Dismissed);
            Effects::none()
        }
    }
}

pub use super::comment::Comment;