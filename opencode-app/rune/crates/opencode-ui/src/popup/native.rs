
use std::time::Duration;

const REPOST_WINDOW_S: f64 = 0.20;

#[derive(Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Closed,
    Open { anchor: Option<String> },
    JustClosed { anchor: String },
    Dismissing { anchor: String, due: f64 },
}

pub enum Event<'a> {
    OpenRequested { anchor: Option<&'a str>, by_keys: bool },
    MenuClosed { picked: bool },
    Tick { now: f64 },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    Show,
    SwallowReposted,
    WakeAfter(Duration),
    None,
}

pub fn step(state: &mut State, event: Event<'_>) -> Effect {
    match event {
        Event::OpenRequested { anchor: Some(a), by_keys: false }
            if matches!(
                state,
                State::Open { anchor: Some(open) }
                    | State::JustClosed { anchor: open }
                    | State::Dismissing { anchor: open, .. }
                    if open == a
            ) =>
        {
            *state = State::Closed;
            Effect::SwallowReposted
        }
        Event::OpenRequested { anchor, .. } => {
            *state = State::Open { anchor: anchor.map(str::to_owned) };
            Effect::Show
        }
        Event::MenuClosed { picked: false } => match std::mem::take(state) {
            State::Open { anchor: Some(anchor) } => {
                *state = State::JustClosed { anchor };
                Effect::WakeAfter(Duration::ZERO)
            }
            _ => Effect::None,
        },
        Event::MenuClosed { picked: true } => {
            *state = State::Closed;
            Effect::None
        }
        Event::Tick { now } => match state {
            State::JustClosed { anchor } => {
                let anchor = std::mem::take(anchor);
                *state = State::Dismissing { anchor, due: now + REPOST_WINDOW_S };
                Effect::WakeAfter(Duration::from_secs_f64(REPOST_WINDOW_S))
            }
            State::Dismissing { due, .. } if now >= *due => {
                *state = State::Closed;
                Effect::None
            }
            _ => Effect::None,
        },
    }
}