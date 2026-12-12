#![forbid(unsafe_code)]
//! What a companion says, and for how long.
//!
//! Ported from the §say()§ helper and the §SAY§ table in §packages/app/src/ambience/pets/pets.tsx§. Each kind of
//! moment owns a small ring of lines; the interaction counter picks one, so a second click never repeats the first.

use opencode_ambience::contract::PetId;

/// How long a line stays up, in seconds.
pub const SAY_SECONDS: f64 = 2.6;

const HELLO: [&str; 2] = ["ambience.pets.say.hello", "ambience.pets.say.hello.two"];
const PETTED: [&str; 3] = ["ambience.pets.say.petted", "ambience.pets.say.petted.two", "ambience.pets.say.petted.three"];
const TRICK: [&str; 3] = ["ambience.pets.say.trick", "ambience.pets.say.trick.two", "ambience.pets.say.trick.three"];
const THROWN: [&str; 2] = ["ambience.pets.say.thrown", "ambience.pets.say.thrown.two"];
const LANDED: [&str; 2] = ["ambience.pets.say.landed", "ambience.pets.say.landed.two"];
const IDLE: [&str; 4] = [
    "ambience.pets.say.idle.one",
    "ambience.pets.say.idle.two",
    "ambience.pets.say.idle.three",
    "ambience.pets.say.idle.four",
];

/// The kinds of moment a companion talks about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Hello,
    Petted,
    Trick,
    Thrown,
    Landed,
    Idle,
}

impl Kind {
    fn lines(self) -> &'static [&'static str] {
        match self {
            Self::Hello => &HELLO,
            Self::Petted => &PETTED,
            Self::Trick => &TRICK,
            Self::Thrown => &THROWN,
            Self::Landed => &LANDED,
            Self::Idle => &IDLE,
        }
    }
}

/// The line a companion is saying, and when it started.
#[derive(Clone, Debug, PartialEq)]
pub struct Speech {
    pub id: PetId,
    pub key: &'static str,
    pub since: f64,
}

/// Picks the line for one moment out of its ring.
pub fn line(kind: Kind, attempt: u32) -> &'static str {
    let lines = kind.lines();
    lines[attempt as usize % lines.len()]
}
