
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use opencode_kit::servers::Route;
use rune::machine::{Attempt, Effects, Seq};
use rune::time::Instant;

pub const LATEST: usize = 12;
pub const OLDER: usize = 20;

pub type ServerId = String;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub id: String,
    pub updated: i64,
}

pub const HOLD: Duration = Duration::from_millis(150);

pub struct Opening<R = Route> {
    pub id: String,
    pub from: R,
    pub phase: OpenPhase,
}

#[derive(Clone, Debug, PartialEq)]
pub enum OpenPhase {
    Held { started: Instant, clock: f64, received: bool },
    Loading { received: bool },
    Failed { error: String },
    Partial { error: String, head: Arc<str> },
}

pub enum OpenEvent {
    Received,
    Expired,
    Failed(String),
    Partial(String, Arc<str>),
}

impl<R> Opening<R> {
    pub fn new(id: &str, from: R, received: bool, clock: f64) -> Opening<R> {
        Opening { id: id.to_owned(), from, phase: OpenPhase::Held { started: Instant::now(), clock, received } }
    }

    pub fn step(&mut self, event: OpenEvent) -> bool {
        let next = match (&self.phase, event) {
            (OpenPhase::Held { started, clock, .. }, OpenEvent::Received) => OpenPhase::Held { started: *started, clock: *clock, received: true },
            (OpenPhase::Loading { .. }, OpenEvent::Received) => OpenPhase::Loading { received: true },
            (OpenPhase::Held { received, .. }, OpenEvent::Expired) => OpenPhase::Loading { received: *received },
            (OpenPhase::Held { .. } | OpenPhase::Loading { .. }, OpenEvent::Failed(error)) => OpenPhase::Failed { error },
            (_, OpenEvent::Partial(error, head)) => OpenPhase::Partial { error, head },
            _ => return false,
        };
        let changed = matches!((&self.phase, &next), (OpenPhase::Held { .. }, OpenPhase::Loading { .. } | OpenPhase::Failed { .. }))
            || matches!(next, OpenPhase::Partial { .. });
        self.phase = next;
        changed
    }

    pub fn received(&self) -> bool {
        matches!(self.phase, OpenPhase::Held { received: true, .. } | OpenPhase::Loading { received: true })
    }

    pub fn loading(&self) -> bool {
        !matches!(self.phase, OpenPhase::Held { .. })
    }

    pub fn error(&self) -> Option<&str> {
        match &self.phase {
            OpenPhase::Failed { error } | OpenPhase::Partial { error, .. } => Some(error),
            _ => None,
        }
    }

    pub fn partial(&self) -> Option<&str> {
        match &self.phase {
            OpenPhase::Partial { head, .. } => Some(head),
            _ => None,
        }
    }

    pub fn expired(&self, live: bool, clock: f64) -> bool {
        match &self.phase {
            OpenPhase::Held { started, clock: at, .. } => if live { started.elapsed() >= HOLD } else { clock >= at + HOLD.as_secs_f64() },
            _ => false,
        }
    }
}

pub const LOAD_TIMEOUT: Duration = Duration::from_secs(30);
pub const COOLDOWN: Duration = Duration::from_secs(2);
pub const EXPAND_AFTER: Duration = Duration::from_millis(50);

pub type Oldest = (i64, String);

#[derive(Clone, Debug, PartialEq)]
pub enum History {
    Expanding { due: Instant, key: Key, cursor: String, oldest: Option<Oldest> },
    Filling { cursor: String, oldest: Option<Oldest>, attempt: Attempt, at: Instant },
    Idle { cursor: String, oldest: Option<Oldest> },
    Loading { cursor: String, oldest: Option<Oldest>, attempt: Attempt, at: Instant, slow: bool },
    Failed { cursor: String, oldest: Option<Oldest>, until: Instant },
    Exhausted,
}

pub enum HistoryEvent<'a> {
    Latest { key: Key, cursor: &'a str, oldest: Option<Oldest>, now: Instant },
    NearTop { now: Instant },
    Tick { now: Instant },
    Landed { sent: &'a str, cursor: Option<String>, oldest: Option<Oldest>, added: usize },
    Failed { sent: &'a str, now: Instant },
    Replaced { cursor: Option<String> },
}

#[derive(Debug, PartialEq)]
pub enum HistoryEffect {
    Read { key: Option<Key>, cursor: String, limit: usize },
    WakeAfter(Duration),
    Settle,
    Repaint,
}

const FIRST: usize = 80 - LATEST;

impl History {
    pub fn step(state: Option<&History>, seq: &mut Seq, event: HistoryEvent<'_>) -> (Option<History>, Effects<HistoryEffect>) {
        use HistoryEffect::*;
        let keep = || state.cloned();
        match (state, event) {
            (_, HistoryEvent::Replaced { cursor }) => (Some(cursor.map_or(History::Exhausted, |cursor| History::Idle { cursor, oldest: None })), Effects::none()),
            (None, HistoryEvent::Latest { key, cursor, oldest, now }) => (
                Some(History::Expanding { due: now + EXPAND_AFTER, key, cursor: cursor.to_owned(), oldest }),
                Effects::one(WakeAfter(EXPAND_AFTER)),
            ),
            (Some(History::Expanding { due, key, cursor, oldest }), HistoryEvent::Tick { now }) => {
                if *due <= now {
                    (
                        Some(History::Filling { cursor: cursor.clone(), oldest: oldest.clone(), attempt: seq.next(), at: now }),
                        Effects::two(Read { key: Some(key.clone()), cursor: cursor.clone(), limit: FIRST }, WakeAfter(LOAD_TIMEOUT)),
                    )
                } else {
                    (keep(), Effects::one(WakeAfter(due.saturating_duration_since(now))))
                }
            }
            (Some(History::Filling { cursor: expected, oldest: prev, .. }), HistoryEvent::Landed { sent, cursor, oldest, added }) if sent == expected => {
                (Some(above(expected, prev.as_ref(), cursor, oldest, added)), Effects::one(Settle))
            }
            (Some(History::Filling { cursor: expected, oldest, .. }), HistoryEvent::Failed { sent, now }) if sent == expected => (
                Some(History::Failed { cursor: expected.clone(), oldest: oldest.clone(), until: now + COOLDOWN }),
                Effects::two(Repaint, WakeAfter(COOLDOWN)),
            ),
            (Some(History::Filling { cursor, oldest, at, .. }), HistoryEvent::Tick { now }) => {
                let waited = now.saturating_duration_since(*at);
                if waited >= LOAD_TIMEOUT {
                    (
                        Some(History::Failed { cursor: cursor.clone(), oldest: oldest.clone(), until: now + COOLDOWN }),
                        Effects::two(Repaint, WakeAfter(COOLDOWN)),
                    )
                } else {
                    (keep(), Effects::one(WakeAfter(LOAD_TIMEOUT - waited)))
                }
            }
            (Some(History::Idle { cursor, oldest }), HistoryEvent::NearTop { now }) => (
                Some(History::Loading { cursor: cursor.clone(), oldest: oldest.clone(), attempt: seq.next(), at: now, slow: false }),
                Effects::two(Read { key: None, cursor: cursor.clone(), limit: OLDER }, WakeAfter(HOLD)),
            ),
            (Some(History::Failed { cursor, oldest, until }), HistoryEvent::NearTop { now }) => {
                if *until <= now {
                    (
                        Some(History::Loading { cursor: cursor.clone(), oldest: oldest.clone(), attempt: seq.next(), at: now, slow: false }),
                        Effects::two(Read { key: None, cursor: cursor.clone(), limit: OLDER }, WakeAfter(HOLD)),
                    )
                } else {
                    (keep(), Effects::one(WakeAfter(until.saturating_duration_since(now))))
                }
            }
            (Some(History::Loading { cursor: expected, oldest: prev, .. }), HistoryEvent::Landed { sent, cursor, oldest, added }) if sent == expected => {
                (Some(above(expected, prev.as_ref(), cursor, oldest, added)), Effects::one(Repaint))
            }
            (Some(History::Loading { cursor: expected, oldest, .. }), HistoryEvent::Failed { sent, now }) if sent == expected => (
                Some(History::Failed { cursor: expected.clone(), oldest: oldest.clone(), until: now + COOLDOWN }),
                Effects::two(Repaint, WakeAfter(COOLDOWN)),
            ),
            (Some(History::Loading { cursor, oldest, attempt, at, slow }), HistoryEvent::Tick { now }) => {
                let waited = now.saturating_duration_since(*at);
                if waited >= LOAD_TIMEOUT {
                    return (
                        Some(History::Failed { cursor: cursor.clone(), oldest: oldest.clone(), until: now + COOLDOWN }),
                        Effects::two(Repaint, WakeAfter(COOLDOWN)),
                    );
                }
                if !slow && waited >= HOLD {
                    return (
                        Some(History::Loading { cursor: cursor.clone(), oldest: oldest.clone(), attempt: *attempt, at: *at, slow: true }),
                        Effects::two(Repaint, WakeAfter(LOAD_TIMEOUT - waited)),
                    );
                }
                let rem = if *slow { LOAD_TIMEOUT - waited } else { HOLD - waited };
                (keep(), Effects::one(WakeAfter(rem)))
            }
            _ => (keep(), Effects::none()),
        }
    }
}

fn above(sent: &str, prev: Option<&Oldest>, cursor: Option<String>, oldest: Option<Oldest>, added: usize) -> History {
    let progressed = match (&oldest, prev) {
        (Some((c, id)), Some((pc, pid))) => (*c, id.as_str()) < (*pc, pid.as_str()),
        (Some(_), None) => true,
        (None, _) => added > 0,
    };
    let next_oldest = oldest.or_else(|| prev.cloned());
    match cursor.filter(|next| progressed && next != sent) {
        Some(cursor) => History::Idle { cursor, oldest: next_oldest },
        None => History::Exhausted,
    }
}

pub const BRIDGE: [usize; 3] = [20, 40, 140];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bridge {
    Reading { step: usize, cursor: String },
}

pub enum BridgeEvent {
    Apart { cursor: Option<String> },
    Landed { meets: bool, cursor: Option<String> },
}

#[derive(Debug, PartialEq, Eq)]
pub enum BridgeEffect {
    Read { cursor: String, limit: usize },
    Join,
    Replace,
}

impl Bridge {
    pub fn step(state: Option<&Bridge>, event: BridgeEvent) -> (Option<Bridge>, Effects<BridgeEffect>) {
        use BridgeEffect::*;
        let read = |step: usize, cursor: String| (Some(Bridge::Reading { step, cursor: cursor.clone() }), Effects::one(Read { cursor, limit: BRIDGE[step] }));
        match (state, event) {
            (_, BridgeEvent::Apart { cursor: Some(cursor) }) => read(0, cursor),
            (_, BridgeEvent::Apart { cursor: None }) => (None, Effects::one(Replace)),
            (Some(Bridge::Reading { .. }), BridgeEvent::Landed { meets: true, .. }) => (None, Effects::one(Join)),
            (Some(Bridge::Reading { step, .. }), BridgeEvent::Landed { meets: false, cursor: Some(cursor) }) if step + 1 < BRIDGE.len() => read(step + 1, cursor),
            (Some(Bridge::Reading { .. }), BridgeEvent::Landed { meets: false, .. }) => (None, Effects::one(Replace)),
            (None, BridgeEvent::Landed { .. }) => (None, Effects::none()),
        }
    }
}

#[derive(Default)]
pub struct Histories {
    map: HashMap<(ServerId, String), History>,
    seq: Seq,
}

impl Histories {
    pub fn get(&self, server: &str, id: &str) -> Option<&History> {
        self.map.get(&(server.to_owned(), id.to_owned()))
    }

    pub fn awaits(&self, server: &str, id: &str, cursor: &str) -> bool {
        matches!(self.get(server, id), Some(History::Filling { cursor: c, .. } | History::Loading { cursor: c, .. }) if c == cursor)
    }

    pub fn step(&mut self, server: &str, id: &str, event: HistoryEvent<'_>) -> Effects<HistoryEffect> {
        let key = (server.to_owned(), id.to_owned());
        let (next, effects) = History::step(self.map.get(&key), &mut self.seq, event);
        match next {
            Some(next) => self.map.insert(key, next),
            None => self.map.remove(&key),
        };
        effects
    }

    pub fn timed(&self, server: &str) -> Vec<String> {
        self.map
            .iter()
            .filter(|((s, _), h)| s == server && matches!(h, History::Expanding { .. } | History::Filling { .. } | History::Loading { .. }))
            .map(|((_, id), _)| id.clone())
            .collect()
    }

    pub fn retain(&mut self, server: &str, keep: &dyn Fn(&str) -> bool) {
        self.map.retain(|(s, id), _| s != server || keep(id));
    }

    pub fn forget(&mut self, server: &str, id: &str) {
        self.map.remove(&(server.to_owned(), id.to_owned()));
    }

    pub fn clear(&mut self) {
        self.map.clear();
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stall {
    #[default]
    Quiet,
    Told { toast: u64 },
}