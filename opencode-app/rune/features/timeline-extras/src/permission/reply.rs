
pub const TIMEOUT_S: f64 = 15.0;

use rune::machine::{Attempt, Effects};

#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Idle { attempt: Attempt },
    Responding { attempt: Attempt, session: String, decision: String },
    Replied,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event<'a> {
    Decide { session: &'a str, decision: &'a str },
    Succeeded { attempt: Attempt },
    Failed { attempt: Attempt, error: &'a str },
    TimedOut { attempt: Attempt },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Send { attempt: Attempt, session: String, decision: String },
    Abort,
    ToastFailed(Option<String>),
}

pub fn step(state: &mut Reply, event: Event<'_>) -> Effects<Effect> {
    if let Event::Decide { session, decision } = event {
        let Reply::Idle { attempt } = state else { return Effects::none() };
        let attempt = Attempt(attempt.0 + 1);
        *state = Reply::Responding { attempt, session: session.to_owned(), decision: decision.to_owned() };
        return Effects::one(Effect::Send { attempt, session: session.to_owned(), decision: decision.to_owned() });
    }
    let Reply::Responding { attempt, .. } = *state else { return Effects::none() };
    let due = match event {
        Event::Succeeded { attempt } | Event::Failed { attempt, .. } | Event::TimedOut { attempt } => attempt,
        Event::Decide { .. } => return Effects::none(),
    };
    if due != attempt {
        return Effects::none();
    }
    match event {
        Event::Succeeded { .. } => {
            *state = Reply::Replied;
            Effects::none()
        }
        Event::Failed { error, .. } => {
            *state = Reply::Idle { attempt };
            Effects::one(Effect::ToastFailed(Some(error.to_owned())))
        }
        _ => {
            *state = Reply::Idle { attempt };
            Effects::two(Effect::Abort, Effect::ToastFailed(None))
        }
    }
}