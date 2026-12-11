
use rune::machine::{Attempt, Effects, Seq};

use crate::draft::SavedDraft;

pub const TIMEOUT_SECS: f64 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Dialog,
    Inline,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Full,
    Before(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Boundary<D = SavedDraft> {
    Full,
    Before { message: String, draft: D },
}

impl<D> Boundary<D> {
    pub fn target(&self) -> Target {
        match self {
            Boundary::Full => Target::Full,
            Boundary::Before { message, .. } => Target::Before(message.clone()),
        }
    }

    pub fn before_message(&self) -> Option<&str> {
        match self {
            Boundary::Full => None,
            Boundary::Before { message, .. } => Some(message.as_str()),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State<D = SavedDraft> {
    #[default]
    Idle,
    Forking { attempt: Attempt, surface: Surface, session: String, boundary: Boundary<D>, due: f64 },
}

#[derive(Clone, Debug)]
pub struct Fork<D = SavedDraft> {
    pub state: State<D>,
    seq: Seq,
}

impl<D> Default for Fork<D> {
    fn default() -> Self {
        Self { state: State::Idle, seq: Seq::default() }
    }
}

pub enum Event<D = SavedDraft> {
    Requested { surface: Surface, session: String, boundary: Boundary<D>, now: f64 },
    Succeeded { attempt: Attempt, forked: String },
    Failed { attempt: Attempt, why: String },
    Due { now: f64 },
    Left,
}

#[derive(Debug, PartialEq)]
pub enum Effect<D = SavedDraft> {
    Start { attempt: Attempt, session: String, before: Option<String> },
    Open { forked: String, draft: Option<D> },
    CloseDialog,
    Fail { why: String },
}

impl<D> Fork<D> {
    pub fn pending(&self) -> Option<Target> {
        match &self.state {
            State::Forking { boundary, .. } => Some(boundary.target()),
            State::Idle => None,
        }
    }
}

impl<D: Clone> Fork<D> {
    pub fn step(&mut self, event: Event<D>) -> Effects<Effect<D>> {
        match (&self.state, event) {
            (State::Idle, Event::Requested { surface, session, boundary, now }) => {
                let attempt = self.seq.next();
                let before = boundary.before_message().map(str::to_owned);
                self.state = State::Forking {
                    attempt,
                    surface,
                    session: session.clone(),
                    boundary,
                    due: now + TIMEOUT_SECS,
                };
                Effects::one(Effect::Start { attempt, session, before })
            }
            (State::Forking { attempt, surface, boundary, .. }, Event::Succeeded { attempt: a, forked }) if *attempt == a => {
                let surface = *surface;
                let draft = match boundary {
                    Boundary::Full => None,
                    Boundary::Before { draft, .. } => Some(draft.clone()),
                };
                self.state = State::Idle;
                let open = Effect::Open { forked, draft };
                if surface == Surface::Dialog { Effects::two(open, Effect::CloseDialog) } else { Effects::one(open) }
            }
            (State::Forking { attempt, .. }, Event::Failed { attempt: a, why }) if *attempt == a => {
                self.state = State::Idle;
                Effects::one(Effect::Fail { why })
            }
            (State::Forking { due, .. }, Event::Due { now }) if now + 1e-9 >= *due => {
                self.state = State::Idle;
                Effects::one(Effect::Fail { why: String::new() })
            }
            (State::Forking { .. }, Event::Left) => {
                self.state = State::Idle;
                Effects::none()
            }
            _ => Effects::none(),
        }
    }
}