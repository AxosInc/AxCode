
use rune::machine::Effects;
use rune::{Live, Spring};
use rune_knobs::{Group, Knob};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Card,
    Above,
    Below,
    Pinned,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Placing {
    #[default]
    Unplaced,
    Riding { place: Place, at: [f32; 2] },
    Gliding { place: Place, at: [f32; 2] },
}

impl Placing {
    pub fn place(self) -> Option<Place> {
        match self {
            Placing::Unplaced => None,
            Placing::Riding { place, .. } | Placing::Gliding { place, .. } => Some(place),
        }
    }

    pub fn at(self) -> Option<[f32; 2]> {
        match self {
            Placing::Unplaced => None,
            Placing::Riding { at, .. } | Placing::Gliding { at, .. } => Some(at),
        }
    }
}

pub enum Event {
    Placed { place: Place, at: [f32; 2], glide: bool },
    Rested,
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    Land([f32; 2]),
    Glide([f32; 2]),
}

pub fn step(state: &mut Placing, event: Event) -> Effects<Effect> {
    match (*state, event) {
        (Placing::Riding { place: was, .. }, Event::Placed { place, at, glide: true }) if crosses(was, place) => {
            *state = Placing::Gliding { place, at };
            Effects::one(Effect::Glide(at))
        }
        (Placing::Gliding { .. }, Event::Placed { place, at, glide: true }) => {
            *state = Placing::Gliding { place, at };
            Effects::one(Effect::Glide(at))
        }
        (_, Event::Placed { place, at, .. }) => {
            *state = Placing::Riding { place, at };
            Effects::one(Effect::Land(at))
        }
        (Placing::Gliding { place, at }, Event::Rested) => {
            *state = Placing::Riding { place, at };
            Effects::none()
        }
        (_, Event::Rested) => Effects::none(),
    }
}

fn crosses(was: Place, now: Place) -> bool {
    matches!((was, now), (Place::Above, Place::Below) | (Place::Below, Place::Above))
}

pub const GLIDE: Knob = Knob::new("Comment glide", 0.1, 0.8, 0.32).step(0.01).label("Changes side in").about("Seconds the comment takes to change side");
pub const BOUNCE: Knob = Knob::new("Comment bounce", 0.0, 0.5, 0.0).step(0.01).label("Bounce").about("How far it overshoots its new side");

pub const GROUP: Group = Group::new("Quote comment", "quote-comment", &[GLIDE, BOUNCE]).under("Timeline");

pub fn spring(knobs: &rune_knobs::Knobs) -> Spring {
    Spring::new(knobs.get(&GLIDE), knobs.get(&BOUNCE))
}

thread_local! {
    pub static AT: Live<[f32; 2]> = Live::new([0.0, 0.0]);
}