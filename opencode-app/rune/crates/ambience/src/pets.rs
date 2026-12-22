//! Companion behaviour: one pure machine per pet, plus the group pass that lets them react to each other.
//!
//! Ported from §packages/app/src/ambience/pets/machine.ts§. Movement sits on a 0..1 rail across the composer band
//! rather than in pixels, so the same state replays at any window width and a resize never moves a pet's mood.

use crate::contract::{PET_IDS, PetId, PetState};

/// Seconds a pet spends in a mode before it may choose another.
pub fn dwell(state: PetState) -> f64 {
    match state {
        PetState::Idle => 3.2,
        PetState::Walk => 2.4,
        PetState::Hop => 0.55,
        PetState::Rest => 6.0,
        PetState::Perch => 12.0,
        PetState::TypingReactive => 0.9,
        PetState::Working => 60.0,
        PetState::Error => 4.0,
        PetState::Celebrate => 1.6,
        PetState::Sleep => 30.0,
        PetState::Clicked => 1.1,
    }
}

/// The modes a pet picks from once its dwell elapses.
const IDLE_CHOICES: [PetState; 6] = [
    PetState::Idle,
    PetState::Walk,
    PetState::Rest,
    PetState::Perch,
    PetState::Idle,
    PetState::Sleep,
];

/// How high above the rim a companion can be carried, in points.
pub const MAX_LIFT: f64 = 130.0;

/// Downward pull on a thrown companion, in points per second squared.
pub const GRAVITY: f64 = 1100.0;

/// The fastest a companion can be thrown sideways, in rail lengths per second.
pub const MAX_DRIFT: f64 = 1.1;

/// The fastest a companion can leave the hand, in points per second.
pub const MAX_THROW: f64 = 900.0;

/// Every pet is pushed this far in from either end of the rail.
pub const RAIL_MARGIN: f64 = 0.04;

/// Where a companion is: standing on the rail, held by the pointer, or flying after a throw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Ground,
    Held,
    Air { vy: f64 },
}

/// One companion's whole state. Named `Critter` so it does not collide with the roster's `Pet` drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Critter {
    pub id: PetId,
    pub mode: PetState,
    /// Position on the rail, 0 at the start edge and 1 at the end edge.
    pub x: f64,
    pub facing: i8,
    /// Seconds spent in the current mode.
    pub since: f64,
    /// Increments on every external interaction, so a driver can drop a stale reaction timer.
    pub attempt: u32,
    pub phase: Phase,
    /// Points above the rim while held or flying.
    pub lift: f64,
    /// Rail lengths per second while flying.
    pub drift: f64,
}

/// The tunables a pet answers to, already multiplied by the user's animation speed.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub speed: f64,
    pub roaming: bool,
    pub reactions: bool,
}

/// What the host feeds in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// `roll` is a uniform sample the caller drew; the machine never draws its own.
    Tick { dt: f64, roll: f64 },
    Pet,
    Hop,
    Trick,
    Typing,
    Work { running: bool },
    Fail,
    Succeed,
    Grab,
    Carry { x: f64, lift: f64 },
    Throw { vx: f64, vy: f64 },
    Drag { x: f64 },
    Peer { mode: PetState },
}

impl Event {
    /// Carrying, throwing, catching and the clock are the only events that apply off the rail.
    fn off_rail(self) -> bool {
        matches!(self, Event::Tick { .. } | Event::Grab | Event::Carry { .. } | Event::Throw { .. })
    }
}

/// Clamps a rail position so a pet never walks off the end of the bar.
pub fn rail(x: f64) -> f64 {
    x.clamp(RAIL_MARGIN, 1.0 - RAIL_MARGIN)
}

/// Clamps a carry height so a companion cannot be lifted past the top of the weather band.
pub fn lift(amount: f64) -> f64 {
    amount.clamp(0.0, MAX_LIFT)
}

/// A fresh line-up spread evenly across the rail, so startup never stacks them in one place.
pub fn create(chosen: &[PetId]) -> Vec<Critter> {
    let line: Vec<PetId> = PET_IDS.into_iter().filter(|id| chosen.contains(id)).collect();
    let count = line.len();
    line.into_iter()
        .enumerate()
        .map(|(index, id)| {
            let x = if count == 1 {
                0.5
            } else {
                RAIL_MARGIN + ((1.0 - RAIL_MARGIN * 2.0) * index as f64) / (count as f64 - 1.0)
            };
            Critter {
                id,
                mode: PetState::Idle,
                x,
                facing: if index % 2 == 0 { 1 } else { -1 },
                since: 0.0,
                attempt: 0,
                phase: Phase::Ground,
                lift: 0.0,
                drift: 0.0,
            }
        })
        .collect()
}

/// One event against one companion.
pub fn transition(pet: &Critter, event: Event, options: Options) -> Critter {
    if pet.phase != Phase::Ground && !event.off_rail() {
        return pet.clone();
    }
    match event {
        Event::Tick { dt, roll } => tick(pet, dt, roll, options),
        Event::Pet => {
            if options.reactions {
                react(pet, PetState::Clicked)
            } else {
                pet.clone()
            }
        }
        Event::Hop => {
            if options.reactions && pet.phase == Phase::Ground {
                react(pet, PetState::Hop)
            } else {
                pet.clone()
            }
        }
        Event::Trick => {
            if options.reactions && pet.phase == Phase::Ground {
                react(pet, PetState::Celebrate)
            } else {
                pet.clone()
            }
        }
        Event::Grab => {
            if pet.phase == Phase::Held {
                pet.clone()
            } else {
                let mut next = react(pet, PetState::Clicked);
                next.phase = Phase::Held;
                next.drift = 0.0;
                next
            }
        }
        Event::Carry { x, lift: height } => {
            if pet.phase != Phase::Held {
                return pet.clone();
            }
            let mut next = pet.clone();
            next.x = rail(x);
            next.lift = lift(height);
            next
        }
        Event::Throw { vx, vy } => {
            if pet.phase != Phase::Held {
                return pet.clone();
            }
            let mut next = pet.clone();
            next.phase = Phase::Air {
                vy: vy.clamp(-MAX_THROW, MAX_THROW),
            };
            next.drift = vx.clamp(-MAX_DRIFT, MAX_DRIFT);
            next.attempt = pet.attempt.wrapping_add(1);
            next
        }
        Event::Typing => {
            if matches!(pet.mode, PetState::Sleep | PetState::Working) {
                pet.clone()
            } else {
                react(pet, PetState::TypingReactive)
            }
        }
        Event::Work { running } => {
            if running {
                react(pet, PetState::Working)
            } else if pet.mode == PetState::Working {
                react(pet, PetState::Idle)
            } else {
                pet.clone()
            }
        }
        Event::Fail => react(pet, PetState::Error),
        Event::Succeed => react(pet, PetState::Celebrate),
        Event::Drag { x } => {
            let mut next = pet.clone();
            next.x = rail(x);
            next.mode = PetState::Walk;
            next.since = 0.0;
            next
        }
        Event::Peer { mode } => {
            if !options.reactions || matches!(pet.mode, PetState::Working | PetState::Error) {
                pet.clone()
            } else {
                react(pet, mode)
            }
        }
    }
}

fn tick(pet: &Critter, dt: f64, roll: f64, options: Options) -> Critter {
    if dt <= 0.0 {
        return pet.clone();
    }
    match pet.phase {
        Phase::Held => pet.clone(),
        Phase::Air { vy } => fly(pet, vy, dt),
        Phase::Ground => {
            let since = pet.since + dt;
            let mut walked = pet.clone();
            if pet.mode == PetState::Walk {
                walked.x = rail(pet.x + pet.facing as f64 * options.speed * dt);
            }
            let next_facing = if walked.facing == 1 { -1 } else { 1 };
            if pet.mode == PetState::Walk && (walked.x <= RAIL_MARGIN || walked.x >= 1.0 - RAIL_MARGIN) {
                walked.facing = next_facing;
            }
            walked.since = since;
            if since < dwell(pet.mode) {
                return walked;
            }
            walked.mode = choose(pet.mode, roll, options);
            walked.since = 0.0;
            walked
        }
    }
}

/// The mode a pet picks when its dwell elapses. `roll` is a uniform sample the caller drew.
fn choose(current: PetState, roll: f64, options: Options) -> PetState {
    let mut choices: Vec<PetState> = IDLE_CHOICES.to_vec();
    if !options.roaming {
        choices.retain(|state| *state != PetState::Walk);
    }
    let index = (roll.clamp(0.0, 0.999_999) * choices.len() as f64) as usize;
    let picked = choices.get(index).copied().unwrap_or(PetState::Idle);
    if picked == current {
        return choices.get((index + 1) % choices.len()).copied().unwrap_or(PetState::Idle);
    }
    picked
}

/// One frame of a thrown companion: gravity on the lift, drift along the rail, and a landing that reads as a hop.
fn fly(pet: &Critter, vy: f64, dt: f64) -> Critter {
    let next_lift = pet.lift + vy * dt;
    if next_lift <= 0.0 {
        let mut next = pet.clone();
        next.phase = Phase::Ground;
        next.lift = 0.0;
        next.drift = 0.0;
        next.mode = PetState::Hop;
        next.since = 0.0;
        next.attempt = pet.attempt.wrapping_add(1);
        return next;
    }
    let mut next = pet.clone();
    next.phase = Phase::Air {
        vy: vy - GRAVITY * dt,
    };
    next.lift = next_lift.min(MAX_LIFT);
    next.x = rail(pet.x + pet.drift * dt);
    next.since = pet.since + dt;
    next
}

fn react(pet: &Critter, mode: PetState) -> Critter {
    let mut next = pet.clone();
    next.mode = mode;
    next.since = 0.0;
    next.attempt = pet.attempt.wrapping_add(1);
    next
}

/// One tick over the whole line-up, including their reactions to each other.
pub fn step(pets: &[Critter], dt: f64, roll: &[f64], options: Options) -> Vec<Critter> {
    let moved: Vec<Critter> = pets
        .iter()
        .enumerate()
        .map(|(index, pet)| {
            let sample = roll.get(index).copied().unwrap_or(0.5);
            transition(pet, Event::Tick { dt, roll: sample }, options)
        })
        .collect();
    if !options.reactions {
        return moved;
    }
    meet(&moved)
}

/// Pets that ended up in the same place notice each other: one waves, the other hops, and two that have both been
/// still for a while nap beside each other instead.
pub fn meet(pets: &[Critter]) -> Vec<Critter> {
    const THRESHOLD: f64 = 0.06;
    let mut changed = false;
    let next: Vec<Critter> = pets
        .iter()
        .map(|pet| {
            if pet.phase != Phase::Ground {
                return pet.clone();
            }
            let neighbour = pets
                .iter()
                .find(|other| other.id != pet.id && (other.x - pet.x).abs() < THRESHOLD);
            let Some(neighbour) = neighbour else {
                return pet.clone();
            };
            if pet.mode == PetState::Sleep && neighbour.mode == PetState::Sleep {
                return pet.clone();
            }
            if matches!(pet.mode, PetState::Working | PetState::Error) {
                return pet.clone();
            }
            if pet.mode == PetState::Idle && neighbour.mode == PetState::Walk {
                changed = true;
                return react(pet, PetState::Hop);
            }
            if pet.mode == PetState::Rest && neighbour.mode == PetState::Rest {
                changed = true;
                return react(pet, PetState::Sleep);
            }
            pet.clone()
        })
        .collect();
    if changed { next } else { pets.to_vec() }
}
