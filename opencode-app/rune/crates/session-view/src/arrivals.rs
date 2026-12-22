
use std::collections::HashMap;

use opencode_kit::model::{Message, Transcript};
use rune::Tx;
use rune::machine::Effects;
use rune_knobs::Knobs;

pub struct Seen {
    session: String,
    last: String,
}

impl Seen {
    pub fn of(t: &Transcript) -> Option<Seen> {
        t.messages.last().map(|m| Seen { session: t.session.clone(), last: m.id().to_owned() })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Arrivals {
    #[default]
    Idle,
    Tracking { session: String, growing: HashMap<String, f64>, landing: Landing },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Landing {
    #[default]
    Moving,
    Settling,
}

#[derive(Clone, Copy, Debug)]
pub enum Event<'a> {
    Synced { session: &'a str, first: bool },
    Arrived { id: &'a str, now: f64 },
    Gone(&'a [String]),
    Frame { now: f64, secs: f64 },
    Left,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Settle,
    Frame,
}

impl Arrivals {
    pub fn step(&mut self, event: Event) -> Effects<Effect> {
        match event {
            Event::Left => {
                *self = Arrivals::Idle;
                Effects::none()
            }
            Event::Synced { session, first } => {
                match self {
                    Arrivals::Tracking { session: s, landing, .. } if s == session => {
                        if first {
                            *landing = Landing::Settling;
                        }
                    }
                    _ => {
                        let landing = if first { Landing::Settling } else { Landing::Moving };
                        *self = Arrivals::Tracking { session: session.to_owned(), growing: HashMap::new(), landing };
                    }
                }
                Effects::none()
            }
            Event::Arrived { id, now } => {
                let Arrivals::Tracking { growing, .. } = self else { return Effects::none() };
                growing.insert(id.to_owned(), now);
                Effects::one(Effect::Frame)
            }
            Event::Gone(ids) => {
                if let Arrivals::Tracking { growing, .. } = self {
                    growing.retain(|id, _| !ids.contains(id));
                }
                Effects::none()
            }
            Event::Frame { now, secs } => {
                let Arrivals::Tracking { growing, landing, .. } = self else { return Effects::none() };
                let mut effects = Effects::none();
                if std::mem::take(landing) == Landing::Settling {
                    effects.push(Effect::Settle);
                }
                growing.retain(|_, at| now - *at < secs);
                if !growing.is_empty() {
                    effects.push(Effect::Frame);
                }
                effects
            }
        }
    }

    pub fn landed(&mut self, seen: Option<&Seen>, t: &Transcript, now: f64) -> bool {
        let Some(seen) = seen.filter(|s| s.session == t.session) else {
            self.step(Event::Synced { session: &t.session, first: !t.messages.is_empty() });
            return false;
        };
        self.step(Event::Synced { session: &t.session, first: false });
        let Some(end) = t.messages.iter().rposition(|m| m.id() == seen.last) else { return false };
        let mut lit = false;
        for m in &t.messages[end + 1..] {
            if let Message::User { id, .. } = m {
                self.step(Event::Arrived { id, now });
                lit = true;
            }
        }
        lit
    }

    pub fn settling(&self) -> bool {
        matches!(self, Arrivals::Tracking { landing: Landing::Settling, .. })
    }

    pub fn is_growing(&self) -> bool {
        matches!(self, Arrivals::Tracking { growing, .. } if !growing.is_empty())
    }

    pub fn glow_at(&self, id: &str) -> Option<f64> {
        match self {
            Arrivals::Tracking { growing, .. } => growing.get(id).copied(),
            Arrivals::Idle => None,
        }
    }

    pub fn busy(&self) -> bool {
        matches!(self, Arrivals::Tracking { growing, landing, .. } if !growing.is_empty() || *landing != Landing::default())
    }

    pub fn poll(&mut self, k: &Knobs, now: f64, tx: &mut Tx, held: Option<&(String, String, f32)>) -> bool {
        let mut glowing = false;
        for effect in self.step(Event::Frame { now, secs: crate::knobs::glow_secs(k) }) {
            match effect {
                Effect::Settle => crate::jump::settle_held(tx, held),
                Effect::Frame => {
                    tx.wake_after(std::time::Duration::ZERO);
                    glowing = true;
                }
            }
        }
        glowing
    }
}
