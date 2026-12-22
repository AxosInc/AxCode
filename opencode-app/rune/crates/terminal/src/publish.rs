
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use rune::time::Instant;

pub(crate) const RENDER_HOLD_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(crate) struct Handoff(AtomicU8);

const READ: u8 = 0;
const UNREAD: u8 = 1;
const WANTED: u8 = 2;

pub(crate) enum Claim {
    Publish,
    Wait,
}

impl Handoff {
    pub(crate) fn claim(&self) -> Claim {
        loop {
            match self.0.compare_exchange(READ, UNREAD, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return Claim::Publish,
                Err(WANTED) => return Claim::Wait,
                Err(_) => {
                    if self.0.compare_exchange(UNREAD, WANTED, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                        return Claim::Wait;
                    }
                }
            }
        }
    }

    pub(crate) fn published(&self) {
        self.0.store(UNREAD, Ordering::Release);
    }

    pub(crate) fn read(&self) -> bool {
        self.0.swap(READ, Ordering::AcqRel) == WANTED
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Publish {
    Current,
    Behind,
    Held { since: Instant },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Nothing,
    Publish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Changed { held: bool },
    Woke { held: bool },
}

impl Publish {
    pub(crate) fn deadline(self) -> Option<Instant> {
        match self {
            Publish::Held { since } => Some(since + RENDER_HOLD_TIMEOUT),
            Publish::Current | Publish::Behind => None,
        }
    }

    pub(crate) fn step(self, event: Event, now: Instant, handoff: &Handoff) -> (Publish, Action) {
        let show = || match handoff.claim() {
            Claim::Publish => (Publish::Current, Action::Publish),
            Claim::Wait => (Publish::Behind, Action::Nothing),
        };
        match (self, event) {
            (Publish::Held { since }, Event::Changed { held: true } | Event::Woke { held: true })
                if now.duration_since(since) < RENDER_HOLD_TIMEOUT =>
            {
                (self, Action::Nothing)
            }
            (Publish::Held { .. }, _) => show(),
            (_, Event::Changed { held: true }) | (Publish::Behind, Event::Woke { held: true }) => (Publish::Held { since: now }, Action::Nothing),
            (_, Event::Changed { held: false }) => show(),
            (Publish::Behind, Event::Woke { held: false }) => show(),
            (Publish::Current, Event::Woke { .. }) => (self, Action::Nothing),
        }
    }
}