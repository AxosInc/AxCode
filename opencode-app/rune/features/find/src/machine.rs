
use std::sync::Arc;

use rune::machine::Effects;

use crate::scan::{Answer, CopyKey, Copying, Indexing, Matching, Target};
use crate::transcript_index::{Index, Source};

pub struct OpenFind {
    pub session: String,
    pub active: usize,
    pub(crate) checked: Option<(CopyKey, u64)>,
    pub(crate) copying: Copying,
    pub(crate) source: Option<Arc<Source>>,
    pub(crate) index: Option<Arc<Index>>,
    pub(crate) answer: Answer,
    pub(crate) indexing: Indexing,
    pub(crate) matching: Matching,
    pub(crate) target: Target,
    pub(crate) reveal_on_land: bool,
}

impl OpenFind {
    pub(crate) fn new(session: String) -> Self {
        Self {
            session,
            active: 0,
            checked: None,
            copying: Copying::Idle,
            source: None,
            index: None,
            answer: Answer::None,
            indexing: Indexing::Idle,
            matching: Matching::Idle,
            target: Target::First,
            reveal_on_land: false,
        }
    }
}

#[derive(Default)]
pub enum State {
    #[default]
    Closed,
    Open(Box<OpenFind>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event<'a> {
    Open { session: &'a str },
    Close,
    QueryChanged,
    Move { delta: i32, count: usize },
    SessionChanged { session: &'a str },
    MatchesSynced { kept: Option<usize> },
    Left,
}

pub struct RetiredAnswer(#[allow(dead_code)] Answer);

pub enum Effect {
    FocusInput,
    BlurInput,
    Reveal,
    Release(Box<OpenFind>),
    RetireAnswer(RetiredAnswer),
}

impl State {
    pub fn step(&mut self, event: Event<'_>) -> Effects<Effect> {
        transition(self, event)
    }
}

pub fn transition(state: &mut State, event: Event<'_>) -> Effects<Effect> {
    match (&mut *state, event) {
        (State::Closed, Event::Open { session }) => {
            *state = State::Open(Box::new(OpenFind::new(session.to_owned())));
            Effects::one(Effect::FocusInput)
        }
        (State::Closed, _) => Effects::none(),
        (State::Open(_), Event::Open { .. }) => Effects::one(Effect::FocusInput),
        (State::Open(_), Event::Close) => {
            let State::Open(open) = std::mem::replace(state, State::Closed) else { unreachable!() };
            Effects::two(Effect::Release(open), Effect::BlurInput)
        }
        (State::Open(_), Event::Left) => {
            let State::Open(open) = std::mem::replace(state, State::Closed) else { unreachable!() };
            Effects::one(Effect::Release(open))
        }
        (State::Open(open), Event::QueryChanged) => {
            open.active = 0;
            open.reveal_on_land = true;
            Effects::one(Effect::Reveal)
        }
        (State::Open(open), Event::Move { delta, count }) => {
            if delta == 0 || count == 0 {
                return Effects::none();
            }
            open.active = (open.active as i64 + i64::from(delta)).rem_euclid(count as i64) as usize;
            open.reveal_on_land = false;
            Effects::one(Effect::Reveal)
        }
        (State::Open(open), Event::SessionChanged { session: next }) => {
            if open.session != next {
                open.session = next.to_owned();
                open.active = 0;
                open.target = Target::First;
                open.reveal_on_land = false;
                open.matching = Matching::Idle;
                let old = std::mem::take(&mut open.answer);
                if !matches!(old, Answer::None) {
                    return Effects::one(Effect::RetireAnswer(RetiredAnswer(old)));
                }
            }
            Effects::none()
        }
        (State::Open(open), Event::MatchesSynced { kept }) => {
            open.active = kept.unwrap_or(0);
            Effects::none()
        }
    }
}