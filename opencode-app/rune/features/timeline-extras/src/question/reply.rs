
use rune::machine::{Attempt, Effects};
use serde_json::Value;

pub const TIMEOUT_S: f64 = 30.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Reply(Value),
    Dismiss,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Answering { attempt: Attempt },
    Sending { attempt: Attempt, action: Action },
    Replied { attempt: Attempt },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event<'a> {
    Send(Action),
    Succeeded { attempt: Attempt },
    Failed { attempt: Attempt, error: &'a str },
    TimedOut { attempt: Attempt },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Send { attempt: Attempt, action: Action },
    Abort,
    ToastFailed(Option<String>),
}

pub fn step(state: &mut Reply, event: Event<'_>) -> Effects<Effect> {
    match (&*state, event) {
        (Reply::Answering { attempt }, Event::Send(action)) => {
            let attempt = Attempt(attempt.0 + 1);
            *state = Reply::Sending { attempt, action: action.clone() };
            Effects::one(Effect::Send { attempt, action })
        }
        (Reply::Sending { attempt, .. }, Event::Succeeded { attempt: due }) if *attempt == due => {
            *state = Reply::Replied { attempt: due };
            Effects::none()
        }
        (Reply::Sending { attempt, .. }, Event::Failed { attempt: due, error }) if *attempt == due => {
            *state = Reply::Answering { attempt: due };
            Effects::one(Effect::ToastFailed(Some(error.to_owned())))
        }
        (Reply::Sending { attempt, .. }, Event::TimedOut { attempt: due }) if *attempt == due => {
            *state = Reply::Answering { attempt: due };
            Effects::two(Effect::Abort, Effect::ToastFailed(None))
        }
        _ => Effects::none(),
    }
}

pub fn busy(state: &Reply) -> bool {
    !matches!(state, Reply::Answering { .. })
}