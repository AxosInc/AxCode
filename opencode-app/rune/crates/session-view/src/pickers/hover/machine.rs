
use rune::machine::{Attempt, Effects};

pub const OPEN_DELAY: f64 = 0.1;
pub const AIM_TIMEOUT: f64 = 0.3;
pub const WARM: f64 = 0.3;

pub type Point = [f32; 2];
pub type Rect = [f32; 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Keyboard,
    Pointer,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Closed { attempt: Attempt, input: Input, warm: bool },
    Opening { attempt: Attempt, id: String, apex: Point },
    Open { attempt: Attempt, id: String, apex: Point },
    Keyed { attempt: Attempt, id: String, option: Option<usize> },
    Aiming { attempt: Attempt, id: String, apex: Point, target: String },
}

impl Default for State {
    fn default() -> State {
        State::Closed { attempt: Attempt(0), input: Input::Keyboard, warm: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Onto {
    Row,
    Flyout,
    Outside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timer {
    Open,
    Aim,
    Warm,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event<'a> {
    Keyboard { id: Option<&'a str> },
    Wheel,
    Highlight { id: &'a str, option: Option<usize> },
    RowMoved { id: &'a str, active: Option<&'a str>, point: Point, flyout: Option<Rect> },
    RowLeft { onto: Onto, point: Point, flyout: Option<Rect> },
    PointerOutside { point: Point, flyout: Option<Rect> },
    FlyoutEntered,
    Dismissed,
    Scrolled { target: Option<(&'a str, Point)> },
    OpenDue { attempt: Attempt },
    AimDue { attempt: Attempt, point: Option<Point> },
    WarmExpired { attempt: Attempt },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Activate(String),
    Schedule { kind: Timer, attempt: Attempt, delay: f64 },
    Cancel,
}

pub fn step(state: &mut State, event: Event<'_>) -> Effects<Effect> {
    let was_timed = timed(state);
    let cancel = move || if was_timed { Effects::one(Effect::Cancel) } else { Effects::none() };
    let next = if was_timed { following(attempt(state)) } else { attempt(state) };
    match event {
        Event::Highlight { id, option } => {
            *state = State::Keyed { attempt: next, id: id.to_owned(), option };
            cancel()
        }
        Event::Keyboard { id: None } => {
            if matches!(state, State::Closed { input: Input::Keyboard, warm: false, .. }) {
                return Effects::none();
            }
            let effects = cancel();
            *state = State::Closed { attempt: next, input: Input::Keyboard, warm: false };
            effects
        }
        Event::Keyboard { id: Some(id) } => {
            if matches!(state, State::Keyed { id: k, option: None, .. } if k == id) {
                return Effects::none();
            }
            let effects = cancel();
            *state = State::Keyed { attempt: next, id: id.to_owned(), option: None };
            effects
        }
        Event::Wheel => {
            if let State::Closed { input, .. } = state {
                *input = Input::Pointer;
            }
            Effects::none()
        }
        Event::RowMoved { id, active, point, flyout } => moved(state, id, active, point, flyout),
        Event::RowLeft { onto, point, flyout } => match state {
            State::Opening { .. } => {
                let effects = cancel();
                *state = State::Closed { attempt: next, input: Input::Pointer, warm: false };
                effects
            }
            State::Open { .. } | State::Aiming { .. } => match onto {
                Onto::Row => Effects::none(),
                Onto::Flyout => settle(state),
                Onto::Outside if inside(point, apex(state), flyout) => settle(state),
                Onto::Outside => cool(state),
            },
            State::Closed { .. } | State::Keyed { .. } => Effects::none(),
        },
        Event::PointerOutside { point, flyout } => match state {
            State::Open { .. } | State::Aiming { .. } if !inside(point, apex(state), flyout) => cool(state),
            _ => Effects::none(),
        },
        Event::FlyoutEntered => settle(state),
        Event::Dismissed => {
            if matches!(state, State::Closed { warm: false, .. }) {
                return Effects::none();
            }
            let input = match state {
                State::Closed { input, .. } => *input,
                _ => Input::Pointer,
            };
            let effects = cancel();
            *state = State::Closed { attempt: next, input, warm: false };
            effects
        }
        Event::Scrolled { target } => {
            if !follows_pointer(state) {
                return Effects::none();
            }
            match target {
                None => step(state, Event::Dismissed),
                Some((id, _)) if matches!(state, State::Open { id: open, .. } if open.as_str() == id) => Effects::none(),
                Some((id, point)) => show(state, id, point),
            }
        }
        Event::OpenDue { attempt: due } => {
            let State::Opening { attempt, id, apex } = state else { return Effects::none() };
            if *attempt != due {
                return Effects::none();
            }
            *state = State::Open { attempt: *attempt, id: std::mem::take(id), apex: *apex };
            Effects::none()
        }
        Event::AimDue { attempt: due, point } => {
            let State::Aiming { attempt, apex, target, .. } = state else { return Effects::none() };
            if *attempt != due {
                return Effects::none();
            }
            let apex = point.unwrap_or(*apex);
            let target = std::mem::take(target);
            *state = State::Open { attempt: following(*attempt), id: target.clone(), apex };
            Effects::one(Effect::Activate(target))
        }
        Event::WarmExpired { attempt: due } => {
            if let State::Closed { attempt, warm, .. } = state
                && *warm
                && *attempt == due
            {
                *warm = false;
            }
            Effects::none()
        }
    }
}

fn moved(state: &mut State, id: &str, active: Option<&str>, point: Point, flyout: Option<Rect>) -> Effects<Effect> {
    let open = matches!(state, State::Open { .. } | State::Aiming { .. });
    if open && flyout_id(state) != Some(id) && inside(point, apex(state), flyout) {
        if let State::Aiming { attempt, target, .. } = state
            && target.as_str() == id
        {
            return Effects::one(Effect::Schedule { kind: Timer::Aim, attempt: *attempt, delay: AIM_TIMEOUT });
        }
        let attempt = following(attempt(state));
        let (from, apex) = (flyout_id(state).unwrap_or_default().to_owned(), apex(state));
        *state = State::Aiming { attempt, id: from, apex, target: id.to_owned() };
        return Effects::one(Effect::Schedule { kind: Timer::Aim, attempt, delay: AIM_TIMEOUT });
    }
    if let State::Open { id: on, apex, .. } | State::Opening { id: on, apex, .. } = state
        && on.as_str() == id
        && active == Some(id)
    {
        *apex = point;
        return Effects::none();
    }
    if let State::Aiming { attempt, id: on, .. } = state
        && on.as_str() == id
    {
        let attempt = following(*attempt);
        *state = State::Open { attempt, id: id.to_owned(), apex: point };
        return if active == Some(id) { Effects::one(Effect::Cancel) } else { Effects::two(Effect::Cancel, Effect::Activate(id.to_owned())) };
    }
    if warm(state) {
        return show(state, id, point);
    }
    let attempt = following(attempt(state));
    let mut effects = if timed(state) { Effects::one(Effect::Cancel) } else { Effects::none() };
    *state = State::Opening { attempt, id: id.to_owned(), apex: point };
    effects.push(Effect::Activate(id.to_owned()));
    effects.push(Effect::Schedule { kind: Timer::Open, attempt, delay: OPEN_DELAY });
    effects
}

fn show(state: &mut State, id: &str, point: Point) -> Effects<Effect> {
    let attempt = following(attempt(state));
    let mut effects = if timed(state) { Effects::one(Effect::Cancel) } else { Effects::none() };
    *state = State::Open { attempt, id: id.to_owned(), apex: point };
    effects.push(Effect::Activate(id.to_owned()));
    effects
}

fn settle(state: &mut State) -> Effects<Effect> {
    let State::Aiming { attempt, id, apex, .. } = state else { return Effects::none() };
    *state = State::Open { attempt: following(*attempt), id: std::mem::take(id), apex: *apex };
    Effects::one(Effect::Cancel)
}

fn cool(state: &mut State) -> Effects<Effect> {
    let attempt = following(attempt(state));
    *state = State::Closed { attempt, input: Input::Pointer, warm: true };
    Effects::one(Effect::Schedule { kind: Timer::Warm, attempt, delay: WARM })
}

fn following(a: Attempt) -> Attempt {
    Attempt(a.0 + 1)
}

fn attempt(state: &State) -> Attempt {
    match state {
        State::Closed { attempt, .. } | State::Opening { attempt, .. } | State::Open { attempt, .. } | State::Keyed { attempt, .. } | State::Aiming { attempt, .. } => *attempt,
    }
}

fn apex(state: &State) -> Point {
    match state {
        State::Opening { apex, .. } | State::Open { apex, .. } | State::Aiming { apex, .. } => *apex,
        State::Closed { .. } | State::Keyed { .. } => [0.0, 0.0],
    }
}

fn timed(state: &State) -> bool {
    matches!(state, State::Opening { .. } | State::Aiming { .. } | State::Closed { warm: true, .. })
}

fn warm(state: &State) -> bool {
    matches!(state, State::Open { .. } | State::Aiming { .. } | State::Closed { warm: true, .. })
}

pub fn keyboard_driven(state: &State) -> bool {
    matches!(state, State::Closed { input: Input::Keyboard, .. } | State::Keyed { .. })
}

pub fn flyout_id(state: &State) -> Option<&str> {
    match state {
        State::Open { id, .. } | State::Keyed { id, .. } | State::Aiming { id, .. } => Some(id),
        _ => None,
    }
}

pub fn follows_pointer(state: &State) -> bool {
    !matches!(state, State::Closed { input: Input::Keyboard, .. } | State::Keyed { .. })
}

pub fn inside(p: Point, apex: Point, flyout: Option<Rect>) -> bool {
    let Some(f) = flyout else { return false };
    let x = if f[0] > apex[0] { f[0] } else { f[0] + f[2] };
    let side = |a: Point, b: Point| (p[0] - b[0]) * (a[1] - b[1]) - (a[0] - b[0]) * (p[1] - b[1]);
    let t = [apex, [x, f[1]], [x, f[1] + f[3]]];
    let s = [side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0])];
    !(s.iter().any(|v| *v < 0.0) && s.iter().any(|v| *v > 0.0))
}