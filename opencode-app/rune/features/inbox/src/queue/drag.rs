
pub const PITCH: f32 = 33.0;
const SLOP: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Pointer,
    Keys,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Drag {
    #[default]
    Idle,
    Pressed { session: String, id: String },
    Lifted { session: String, id: String, ids: Vec<String>, from: usize, to: usize, dy: f32, by: By },
}

pub enum Event<'a> {
    Down { session: &'a str, id: &'a str },
    Move { dx: f32, dy: f32, ids: &'a [String] },
    Up { cancelled: bool },
    Pick { session: &'a str, id: &'a str, ids: &'a [String] },
    Step(i32),
    Drop,
    Cancel,
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    Reorder { session: String, ids: Vec<String> },
}

impl Drag {
    pub fn lifted(&self, session: &str, id: &str) -> bool {
        matches!(self, Drag::Lifted { session: s, id: i, .. } if s == session && i == id)
    }

    pub fn active(&self, session: &str) -> bool {
        matches!(self, Drag::Lifted { session: s, .. } if s == session)
    }

    pub fn offset(&self, session: &str, index: usize) -> f32 {
        let Drag::Lifted { session: s, from, to, dy, .. } = self else { return 0.0 };
        if s != session {
            return 0.0;
        }
        if index == *from {
            *dy
        } else if *from < index && index <= *to {
            -PITCH
        } else if *to <= index && index < *from {
            PITCH
        } else {
            0.0
        }
    }

    pub fn step(&mut self, event: Event<'_>) -> Option<Effect> {
        match (std::mem::take(self), event) {
            (Drag::Idle | Drag::Pressed { .. }, Event::Down { session, id }) => {
                *self = Drag::Pressed { session: session.to_owned(), id: id.to_owned() };
                None
            }
            (Drag::Pressed { session, id }, Event::Move { dx, dy, ids }) => {
                let from = ids.iter().position(|i| *i == id)?;
                if dx.hypot(dy) < SLOP {
                    *self = Drag::Pressed { session, id };
                    return None;
                }
                *self = Drag::Lifted { session, id, ids: ids.to_vec(), from, to: from, dy: 0.0, by: By::Pointer };
                self.step(Event::Move { dx, dy, ids })
            }
            (Drag::Lifted { session, id, ids, from, by: By::Pointer, .. }, Event::Move { dy, .. }) => {
                let last = ids.len().saturating_sub(1);
                let dy = dy.clamp(-(from as f32) * PITCH, (last - from) as f32 * PITCH);
                let to = (from as f32 + dy / PITCH).round().clamp(0.0, last as f32) as usize;
                *self = Drag::Lifted { session, id, ids, from, to, dy, by: By::Pointer };
                None
            }
            (Drag::Lifted { session, id, ids, from, to, by: By::Pointer, .. }, Event::Up { cancelled }) => drop_row(session, id, ids, from, to, cancelled),
            (Drag::Pressed { .. }, Event::Up { .. }) => None,
            (Drag::Idle, Event::Pick { session, id, ids }) => {
                let from = ids.iter().position(|i| i == id)?;
                *self = Drag::Lifted { session: session.to_owned(), id: id.to_owned(), ids: ids.to_vec(), from, to: from, dy: 0.0, by: By::Keys };
                None
            }
            (Drag::Lifted { session, id, ids, from, to, by: By::Keys, .. }, Event::Step(d)) => {
                let to = (to as i64 + d as i64).clamp(0, ids.len() as i64 - 1) as usize;
                let dy = (to as f32 - from as f32) * PITCH;
                *self = Drag::Lifted { session, id, ids, from, to, dy, by: By::Keys };
                None
            }
            (Drag::Lifted { session, id, ids, from, to, by: By::Keys, .. }, Event::Drop) => drop_row(session, id, ids, from, to, false),
            (Drag::Lifted { .. }, Event::Cancel) => None,
            (state, _) => {
                *self = state;
                None
            }
        }
    }
}

fn drop_row(session: String, id: String, mut ids: Vec<String>, from: usize, to: usize, cancelled: bool) -> Option<Effect> {
    if cancelled || from == to || ids.get(from) != Some(&id) {
        return None;
    }
    let moved = ids.remove(from);
    ids.insert(to, moved);
    Some(Effect::Reorder { session, ids })
}