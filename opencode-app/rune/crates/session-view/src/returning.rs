
pub const WAIT: f64 = 3.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Returning {
    #[default]
    Idle,
    Due { session: String, row: String, at: f32 },
    Waiting { session: String, row: String, at: f32, since: f64 },
}

#[derive(Clone, Copy, Debug)]
pub enum Event<'a> {
    Reopen { session: &'a str, place: Option<(&'a str, f32)> },
    Here { session: &'a str },
    Missing { session: &'a str, now: f64 },
    Page { session: &'a str },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Land { row: String, at: f32 },
    ReadOn,
    GiveUp,
}

impl Returning {
    pub fn due(&self) -> Option<(&str, &str)> {
        match self {
            Returning::Idle => None,
            Returning::Due { session, row, .. } | Returning::Waiting { session, row, .. } => Some((session, row)),
        }
    }
}

pub fn step(state: &mut Returning, event: Event) -> Option<Effect> {
    let ours = |s: &str| state.due().is_some_and(|(due, _)| due == s);
    match event {
        Event::Reopen { session, place } => {
            *state = match place {
                Some((row, at)) => Returning::Due { session: session.to_owned(), row: row.to_owned(), at },
                None => Returning::Idle,
            };
            None
        }
        Event::Here { session } if ours(session) => match std::mem::take(state) {
            Returning::Due { row, at, .. } | Returning::Waiting { row, at, .. } => Some(Effect::Land { row, at }),
            Returning::Idle => None,
        },
        Event::Missing { session, now } if ours(session) => match std::mem::take(state) {
            Returning::Due { session, row, at } => {
                *state = Returning::Waiting { session, row, at, since: now };
                Some(Effect::ReadOn)
            }
            Returning::Waiting { since, .. } if now - since >= WAIT => Some(Effect::GiveUp),
            waiting => {
                *state = waiting;
                Some(Effect::ReadOn)
            }
        },
        Event::Page { session } if ours(session) => {
            if let Returning::Waiting { session, row, at, .. } = state {
                *state = Returning::Due { session: std::mem::take(session), row: std::mem::take(row), at: *at };
            }
            None
        }
        _ => None,
    }
}