
use opencode_kit::servers::key::ServerKey;
use rune::machine::{Attempt, Effects};

use crate::health::ProbeResult;
use crate::registry::{Credentials, ServerConn};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slot {
    Absent { attempt: Attempt },
    Starting { attempt: Attempt, conn: ServerConn, credentials: Credentials },
    Live { attempt: Attempt, conn: ServerConn, credentials: Credentials },
    Unauthorized { attempt: Attempt, conn: ServerConn, credentials: Credentials, rejected: String },
}

impl Slot {
    pub fn attempt(&self) -> Attempt {
        match self {
            Slot::Absent { attempt } | Slot::Starting { attempt, .. } | Slot::Live { attempt, .. } | Slot::Unauthorized { attempt, .. } => *attempt,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub slots: Vec<(ServerKey, Slot)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    ServersSynced(Vec<ServerConn>),
    ControllerCreated { key: ServerKey, attempt: Attempt },
    HealthReported { key: ServerKey, auth: String, result: ProbeResult },
    Disposed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Create { key: ServerKey, attempt: Attempt, conn: ServerConn },
    Dispose { key: ServerKey, attempt: Attempt },
}

impl State {
    pub fn get(&self, key: &ServerKey) -> Option<&Slot> {
        self.slots.iter().find(|(k, _)| k == key).map(|(_, s)| s)
    }

    pub fn live(&self, key: &ServerKey) -> Option<Attempt> {
        match self.get(key) {
            Some(Slot::Live { attempt, .. }) => Some(*attempt),
            _ => None,
        }
    }

    pub fn signed_out(&self, key: &ServerKey) -> bool {
        matches!(self.get(key), Some(Slot::Unauthorized { .. }))
    }

    fn slot_mut(&mut self, key: &ServerKey) -> &mut Slot {
        let at = match self.slots.iter().position(|(k, _)| k == key) {
            Some(at) => at,
            None => {
                self.slots.push((key.clone(), Slot::Absent { attempt: Attempt(0) }));
                self.slots.len() - 1
            }
        };
        &mut self.slots[at].1
    }
}

pub fn step(state: &mut State, event: Event) -> Effects<Effect> {
    let mut fx = Effects::none();
    match event {
        Event::ServersSynced(conns) => {
            let gone: Vec<ServerKey> = state.slots.iter().map(|(k, _)| k.clone()).filter(|k| !conns.iter().any(|c| c.key() == *k)).collect();
            for key in gone {
                unlisted(state.slot_mut(&key), &key, &mut fx);
            }
            for conn in conns {
                let key = conn.key();
                let credentials = conn.credentials();
                listed(state.slot_mut(&key), &key, conn, credentials, &mut fx);
            }
        }
        Event::Disposed => {
            for (key, slot) in &mut state.slots {
                unlisted(slot, key, &mut fx);
            }
        }
        Event::ControllerCreated { key, attempt } => {
            let slot = state.slot_mut(&key);
            match slot {
                Slot::Starting { attempt: a, conn, credentials } if *a == attempt => {
                    *slot = Slot::Live { attempt, conn: conn.clone(), credentials: credentials.clone() };
                }
                _ => fx.push(Effect::Dispose { key, attempt }),
            }
        }
        Event::HealthReported { key, auth, result } => reported(state.slot_mut(&key), &key, &auth, &result, &mut fx),
    }
    state.slots.retain(|(_, s)| !matches!(s, Slot::Absent { attempt: Attempt(0) }));
    fx
}

fn unlisted(slot: &mut Slot, key: &ServerKey, fx: &mut Effects<Effect>) {
    if matches!(slot, Slot::Absent { .. }) {
        return;
    }
    release(slot, key, fx);
    *slot = Slot::Absent { attempt: slot.attempt() };
}

fn listed(slot: &mut Slot, key: &ServerKey, conn: ServerConn, credentials: Credentials, fx: &mut Effects<Effect>) {
    match slot {
        Slot::Absent { .. } => start(slot, key, conn, credentials, fx),
        Slot::Unauthorized { rejected, .. } => {
            match &credentials.auth {
                Some(auth) if auth != rejected => start(slot, key, conn, credentials, fx),
                _ => update(slot, conn, credentials),
            }
        }
        Slot::Starting { credentials: c, .. } | Slot::Live { credentials: c, .. } => {
            if c.controller != credentials.controller {
                release(slot, key, fx);
                start(slot, key, conn, credentials, fx);
                return;
            }
            update(slot, conn, credentials);
        }
    }
}

fn reported(slot: &mut Slot, key: &ServerKey, auth: &str, result: &ProbeResult, fx: &mut Effects<Effect>) {
    match slot {
        Slot::Absent { .. } => {}
        Slot::Unauthorized { conn, credentials, .. } => {
            if matches!(result, ProbeResult::Healthy { .. }) && credentials.auth.as_deref() == Some(auth) {
                let (conn, credentials) = (conn.clone(), credentials.clone());
                start(slot, key, conn, credentials, fx);
            }
        }
        Slot::Starting { conn, credentials, attempt } | Slot::Live { conn, credentials, attempt } => {
            if *result != ProbeResult::Unauthorized || credentials.auth.as_deref() != Some(auth) {
                return;
            }
            let next = Slot::Unauthorized { attempt: *attempt, conn: conn.clone(), credentials: credentials.clone(), rejected: auth.to_owned() };
            release(slot, key, fx);
            *slot = next;
        }
    }
}

fn start(slot: &mut Slot, key: &ServerKey, conn: ServerConn, credentials: Credentials, fx: &mut Effects<Effect>) {
    let attempt = Attempt(slot.attempt().0 + 1);
    fx.push(Effect::Create { key: key.clone(), attempt, conn: conn.clone() });
    *slot = Slot::Starting { attempt, conn, credentials };
}

fn update(slot: &mut Slot, conn: ServerConn, credentials: Credentials) {
    match slot {
        Slot::Starting { conn: c, credentials: k, .. } | Slot::Live { conn: c, credentials: k, .. } | Slot::Unauthorized { conn: c, credentials: k, .. } => {
            *c = conn;
            *k = credentials;
        }
        Slot::Absent { .. } => {}
    }
}

fn release(slot: &Slot, key: &ServerKey, fx: &mut Effects<Effect>) {
    if let Slot::Live { attempt, .. } = slot {
        fx.push(Effect::Dispose { key: key.clone(), attempt: *attempt });
    }
}