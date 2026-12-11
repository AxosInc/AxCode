
use rune::machine::{Attempt, Effects, Seq};

pub const RETRIES: u8 = 2;
pub const RETRY_DELAY: f64 = 0.5;
pub const TIMEOUT: f64 = 30.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub server: String,
    pub directory: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Idle,
    Syncing { attempt: Attempt, retries: u8, missing: bool, deadline: f64 },
    WaitingRetry { attempt: Attempt, retries: u8, missing: bool, due: f64 },
    Synced,
    Missing,
    Failed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub location: Location,
    issued: Seq,
    pub state: State,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Target { location: Location, connected: bool, known_missing: bool, now: f64 },
    Found { attempt: Attempt },
    Missing { attempt: Attempt },
    Failed { attempt: Attempt, now: f64 },
    Tick { now: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Ask { attempt: Attempt, location: Location },
    WakeAt(f64),
}

impl Check {
    pub fn new(location: Location, known_missing: bool) -> Check {
        Check { location, issued: Seq::default(), state: if known_missing { State::Missing } else { State::Idle } }
    }

    pub fn missing(&self, current: &Location) -> bool {
        self.location == *current
            && matches!(self.state, State::Missing | State::Syncing { missing: true, .. } | State::WaitingRetry { missing: true, .. })
    }

    pub fn due(&self, now: f64) -> bool {
        match self.state {
            State::Syncing { deadline: at, .. } | State::WaitingRetry { due: at, .. } => now >= at,
            _ => false,
        }
    }
}

pub fn step(sync: &mut Check, event: Event) -> Effects<Effect> {
    match (sync.state, event) {
        (_, Event::Target { location, connected, known_missing, now }) => target(sync, location, connected, known_missing, now),
        (State::Syncing { attempt, .. }, Event::Found { attempt: of }) if attempt == of => {
            sync.state = State::Synced;
            Effects::none()
        }
        (State::Syncing { attempt, .. }, Event::Missing { attempt: of }) if attempt == of => {
            sync.state = State::Missing;
            Effects::none()
        }
        (State::Syncing { attempt, retries, missing, .. }, Event::Failed { attempt: of, now }) if attempt == of => retry(sync, retries, missing, now),
        (State::Syncing { retries, missing, deadline, .. }, Event::Tick { now }) if now >= deadline => retry(sync, retries, missing, now),
        (State::WaitingRetry { attempt, retries, missing, due }, Event::Tick { now }) if now >= due => {
            sync.state = State::Syncing { attempt, retries, missing, deadline: now + TIMEOUT };
            Effects::two(Effect::Ask { attempt, location: sync.location.clone() }, Effect::WakeAt(now + TIMEOUT))
        }
        _ => Effects::none(),
    }
}

fn target(sync: &mut Check, location: Location, connected: bool, known_missing: bool, now: f64) -> Effects<Effect> {
    if sync.location != location {
        sync.location = location;
        if !connected {
            sync.state = if known_missing { State::Missing } else { State::Idle };
            return Effects::none();
        }
        return ask(sync, known_missing, now);
    }
    if connected {
        return match sync.state {
            State::Idle => ask(sync, false, now),
            State::Missing => ask(sync, true, now),
            _ => Effects::none(),
        };
    }
    sync.state = match sync.state {
        State::Idle | State::Missing => return Effects::none(),
        State::Syncing { missing: true, .. } | State::WaitingRetry { missing: true, .. } => State::Missing,
        _ => State::Idle,
    };
    Effects::none()
}

fn ask(sync: &mut Check, missing: bool, now: f64) -> Effects<Effect> {
    let attempt = sync.issued.next();
    sync.state = State::Syncing { attempt, retries: 0, missing, deadline: now + TIMEOUT };
    Effects::two(Effect::Ask { attempt, location: sync.location.clone() }, Effect::WakeAt(now + TIMEOUT))
}

fn retry(sync: &mut Check, retries: u8, missing: bool, now: f64) -> Effects<Effect> {
    if retries < RETRIES {
        let due = now + RETRY_DELAY * f64::from(1u32 << retries);
        sync.state = State::WaitingRetry { attempt: sync.issued.next(), retries: retries + 1, missing, due };
        return Effects::one(Effect::WakeAt(due));
    }
    sync.state = if missing { State::Missing } else { State::Failed };
    Effects::none()
}