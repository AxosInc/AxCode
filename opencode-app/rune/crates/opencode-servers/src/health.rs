
use opencode_kit::servers::key::ServerKey;
pub use opencode_kit::servers::probe::ProbeResult;
use rune::machine::{Attempt, Effects};

use crate::plugin_server::{PluginStage, PluginStatus};
use crate::registry::{HttpBase, ServerConn};

pub const SERVER_HEALTH_POLL_MS: u64 = 10_000;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Health {
    Probe(ProbeResult),
    Checking { managed: bool },
    Incompatible,
    Starting,
    Auth,
    Stopped,
}

impl Health {
    pub const HEALTHY: Health = Health::Probe(ProbeResult::Healthy { version: None, hostname: None });
    pub const UNREACHABLE: Health = Health::Probe(ProbeResult::Unreachable);
    pub const UNAUTHORIZED: Health = Health::Probe(ProbeResult::Unauthorized);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Staged { key: ServerKey, stage: PluginStage },
    Endpoint { key: ServerKey, http: HttpBase, managed: bool },
}

impl Input {
    pub fn of(conn: &ServerConn) -> Input {
        let key = conn.key();
        match (conn, conn.http()) {
            (ServerConn::Plugin { status: PluginStatus::Stage(stage), .. }, _) => Input::Staged { key, stage: *stage },
            (_, Some(http)) => Input::Endpoint { key, http: http.clone(), managed: conn.managed() },
            (_, None) => Input::Staged { key, stage: PluginStage::Failed },
        }
    }

    fn key(&self) -> &ServerKey {
        match self {
            Input::Staged { key, .. } | Input::Endpoint { key, .. } => key,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub http: HttpBase,
    pub auth: String,
    pub managed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slot {
    Staged { stage: PluginStage, attempt: Attempt },
    Checking { endpoint: Endpoint, attempt: Attempt },
    Settled { endpoint: Endpoint, result: ProbeResult, attempt: Attempt },
    Refreshing { endpoint: Endpoint, result: ProbeResult, attempt: Attempt },
}

impl Slot {
    pub fn attempt(&self) -> Attempt {
        match self {
            Slot::Staged { attempt, .. } | Slot::Checking { attempt, .. } | Slot::Settled { attempt, .. } | Slot::Refreshing { attempt, .. } => *attempt,
        }
    }

    pub fn health(&self) -> Health {
        match self {
            Slot::Staged { stage: PluginStage::Failed, .. } => Health::UNREACHABLE,
            Slot::Staged { stage, .. } => match stage {
                PluginStage::Stopped => Health::Stopped,
                PluginStage::Starting => Health::Starting,
                PluginStage::Auth => Health::Auth,
                PluginStage::Incompatible | PluginStage::Failed => Health::Incompatible,
            },
            Slot::Checking { endpoint, .. } => Health::Checking { managed: endpoint.managed },
            Slot::Settled { result, .. } | Slot::Refreshing { result, .. } => Health::Probe(result.clone()),
        }
    }
}

pub type WaiterId = u64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiter {
    pub id: WaiterId,
    pub targets: Vec<(ServerKey, Attempt)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub entries: Vec<(ServerKey, Slot)>,
    pub waiters: Vec<Waiter>,
    pub streaming: Vec<ServerKey>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    ServersSynced(Vec<Input>),
    PollDue,
    RetryRequested(WaiterId),
    Nudged(ServerKey),
    Streaming { key: ServerKey, up: bool },
    ProbeSettled { key: ServerKey, attempt: Attempt, result: ProbeResult },
    Disposed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Probe {
    pub key: ServerKey,
    pub auth: String,
    pub result: ProbeResult,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Probe { key: ServerKey, attempt: Attempt, http: HttpBase },
    NotifyProbe(Probe),
    TimerStart { interval_ms: u64 },
    TimerStop,
    ResolveWaiters(Vec<WaiterId>),
}

impl State {
    pub fn get(&self, key: &ServerKey) -> Option<&Slot> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, s)| s)
    }

    pub fn health(&self, key: &ServerKey) -> Option<Health> {
        self.get(key).map(Slot::health)
    }

    pub fn polling(&self) -> bool {
        self.entries.iter().any(|(_, s)| !matches!(s, Slot::Staged { .. }))
    }
}

pub fn step(state: &mut State, event: Event) -> Effects<Effect> {
    match event {
        Event::ServersSynced(inputs) => synced(state, inputs),
        Event::PollDue => polled(state),
        Event::RetryRequested(id) => retried(state, id),
        Event::Nudged(key) => nudged(state, &key),
        Event::Streaming { key, up } => streaming(state, key, up),
        Event::ProbeSettled { key, attempt, result } => answered(state, key, attempt, result),
        Event::Disposed => {
            if state.entries.is_empty() && state.waiters.is_empty() {
                return Effects::none();
            }
            let mut fx = Effects::none();
            if state.polling() {
                fx.push(Effect::TimerStop);
            }
            let ids: Vec<WaiterId> = state.waiters.iter().map(|w| w.id).collect();
            *state = State::default();
            resolved(&mut fx, ids);
            fx
        }
    }
}

fn synced(state: &mut State, inputs: Vec<Input>) -> Effects<Effect> {
    let mut probes = Effects::none();
    let entries: Vec<(ServerKey, Slot)> = inputs
        .into_iter()
        .map(|input| {
            let prev = state.get(input.key());
            let next = listed(prev, &input);
            if let Slot::Checking { endpoint, attempt } = &next
                && Some(*attempt) != prev.map(Slot::attempt)
            {
                probes.push(Effect::Probe { key: input.key().clone(), attempt: *attempt, http: endpoint.http.clone() });
            }
            (input.key().clone(), next)
        })
        .collect();
    settle(state, entries, probes)
}

fn listed(slot: Option<&Slot>, input: &Input) -> Slot {
    let attempt = slot.map_or(Attempt(0), Slot::attempt);
    match input {
        Input::Staged { stage, .. } => match slot {
            Some(s @ Slot::Staged { stage: current, .. }) if current == stage => s.clone(),
            _ => Slot::Staged { stage: *stage, attempt },
        },
        Input::Endpoint { http, managed, .. } => {
            let auth = http.credentials();
            let current = match slot {
                Some(Slot::Checking { endpoint, .. } | Slot::Settled { endpoint, .. } | Slot::Refreshing { endpoint, .. }) if endpoint.auth == auth => endpoint,
                _ => return Slot::Checking { endpoint: Endpoint { http: http.clone(), auth, managed: *managed }, attempt: Attempt(attempt.0 + 1) },
            };
            let mut next = slot.cloned().unwrap_or(Slot::Staged { stage: PluginStage::Stopped, attempt });
            if current.managed != *managed {
                match &mut next {
                    Slot::Checking { endpoint, .. } | Slot::Settled { endpoint, .. } | Slot::Refreshing { endpoint, .. } => endpoint.managed = *managed,
                    Slot::Staged { .. } => {}
                }
            }
            next
        }
    }
}

fn polled(state: &mut State) -> Effects<Effect> {
    let mut fx = Effects::none();
    for (key, slot) in &mut state.entries {
        if let Slot::Settled { endpoint, result, attempt } = slot {
            let attempt = Attempt(attempt.0 + 1);
            fx.push(Effect::Probe { key: key.clone(), attempt, http: endpoint.http.clone() });
            *slot = Slot::Refreshing { endpoint: endpoint.clone(), result: result.clone(), attempt };
        }
    }
    fx
}

fn retried(state: &mut State, id: WaiterId) -> Effects<Effect> {
    let mut fx = Effects::none();
    let mut targets = Vec::new();
    for (key, slot) in &mut state.entries {
        let next = match slot {
            Slot::Staged { .. } => continue,
            Slot::Checking { endpoint, attempt } => Slot::Checking { endpoint: endpoint.clone(), attempt: Attempt(attempt.0 + 1) },
            Slot::Settled { endpoint, result, attempt } | Slot::Refreshing { endpoint, result, attempt } => {
                Slot::Refreshing { endpoint: endpoint.clone(), result: result.clone(), attempt: Attempt(attempt.0 + 1) }
            }
        };
        let (Slot::Checking { endpoint, attempt } | Slot::Refreshing { endpoint, attempt, .. }) = &next else { continue };
        fx.push(Effect::Probe { key: key.clone(), attempt: *attempt, http: endpoint.http.clone() });
        targets.push((key.clone(), *attempt));
        *slot = next;
    }
    if targets.is_empty() {
        return Effects::one(Effect::ResolveWaiters(vec![id]));
    }
    state.waiters.push(Waiter { id, targets });
    fx.push(Effect::TimerStart { interval_ms: SERVER_HEALTH_POLL_MS });
    fx
}

fn nudged(state: &mut State, key: &ServerKey) -> Effects<Effect> {
    let Some(slot) = state.entries.iter_mut().find_map(|(k, s)| (k == key).then_some(s)) else { return Effects::none() };
    let next = match slot {
        Slot::Staged { .. } => return Effects::none(),
        Slot::Checking { endpoint, attempt } => Slot::Checking { endpoint: endpoint.clone(), attempt: Attempt(attempt.0 + 1) },
        Slot::Settled { endpoint, result, attempt } | Slot::Refreshing { endpoint, result, attempt } => {
            Slot::Refreshing { endpoint: endpoint.clone(), result: result.clone(), attempt: Attempt(attempt.0 + 1) }
        }
    };
    let (Slot::Checking { endpoint, attempt } | Slot::Refreshing { endpoint, attempt, .. }) = &next else { return Effects::none() };
    let fx = Effects::one(Effect::Probe { key: key.clone(), attempt: *attempt, http: endpoint.http.clone() });
    *slot = next;
    fx
}

fn streaming(state: &mut State, key: ServerKey, up: bool) -> Effects<Effect> {
    if state.streaming.contains(&key) == up {
        return Effects::none();
    }
    if up {
        state.streaming.push(key.clone());
    } else {
        state.streaming.retain(|k| *k != key);
    }
    let stale = !matches!(state.health(&key), Some(Health::Probe(ProbeResult::Healthy { .. })));
    if up && !stale { Effects::none() } else { nudged(state, &key) }
}

fn answered(state: &mut State, key: ServerKey, attempt: Attempt, result: ProbeResult) -> Effects<Effect> {
    let Some(Slot::Checking { endpoint, attempt: current } | Slot::Refreshing { endpoint, attempt: current, .. }) = state.get(&key) else { return Effects::none() };
    if *current != attempt {
        return Effects::none();
    }
    let endpoint = endpoint.clone();
    let probe = Probe { key: key.clone(), auth: endpoint.auth.clone(), result: result.clone() };
    let entries = state.entries.iter().map(|(k, s)| (k.clone(), if *k == key { Slot::Settled { endpoint: endpoint.clone(), result: result.clone(), attempt } } else { s.clone() })).collect();
    settle(state, entries, Effects::one(Effect::NotifyProbe(probe)))
}

fn settle(state: &mut State, entries: Vec<(ServerKey, Slot)>, mut fx: Effects<Effect>) -> Effects<Effect> {
    if entries == state.entries {
        return fx;
    }
    let was = state.polling();
    state.entries = entries;
    let mut done = Vec::new();
    let entries = &state.entries;
    state.waiters.retain_mut(|w| {
        w.targets.retain(|(key, attempt)| !answered_since(entries.iter().find(|(k, _)| k == key).map(|(_, s)| s), *attempt));
        if w.targets.is_empty() {
            done.push(w.id);
        }
        !w.targets.is_empty()
    });
    let now = state.polling();
    if !was && now {
        fx.push(Effect::TimerStart { interval_ms: SERVER_HEALTH_POLL_MS });
    }
    if was && !now {
        fx.push(Effect::TimerStop);
    }
    resolved(&mut fx, done);
    fx
}

fn answered_since(slot: Option<&Slot>, attempt: Attempt) -> bool {
    match slot {
        None | Some(Slot::Staged { .. }) => true,
        Some(Slot::Settled { attempt: a, .. }) => *a >= attempt,
        _ => false,
    }
}

fn resolved(fx: &mut Effects<Effect>, ids: Vec<WaiterId>) {
    if !ids.is_empty() {
        fx.push(Effect::ResolveWaiters(ids));
    }
}

pub fn is_healthy(health: Option<&Health>) -> bool {
    matches!(health, Some(Health::Probe(ProbeResult::Healthy { .. })))
}

pub fn can_use(health: Option<&Health>) -> bool {
    matches!(health, None | Some(Health::Probe(ProbeResult::Healthy { .. }) | Health::Checking { .. }))
}

pub fn is_failed(health: Option<&Health>) -> bool {
    matches!(health, Some(Health::Probe(ProbeResult::Unreachable | ProbeResult::Unauthorized) | Health::Incompatible))
}

pub fn is_unauthorized(health: Option<&Health>) -> bool {
    matches!(health, Some(Health::Probe(ProbeResult::Unauthorized)))
}

pub fn is_incompatible(health: Option<&Health>) -> bool {
    matches!(health, Some(Health::Incompatible))
}

pub fn version(health: Option<&Health>) -> Option<&str> {
    match health {
        Some(Health::Probe(ProbeResult::Healthy { version, .. })) => version.as_deref(),
        _ => None,
    }
}

pub fn hostname(health: Option<&Health>) -> Option<&str> {
    match health {
        Some(Health::Probe(ProbeResult::Healthy { hostname, .. })) => hostname.as_deref(),
        _ => None,
    }
}

pub fn rank(health: Option<&Health>) -> u8 {
    if is_healthy(health) {
        return 0;
    }
    if is_failed(health) { 2 } else { 1 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Indicator {
    Healthy,
    Unreachable,
    Unknown,
    Auth,
    Connecting,
    Incompatible,
}

pub fn indicator(health: Option<&Health>) -> Indicator {
    match health {
        None | Some(Health::Stopped) => Indicator::Unknown,
        Some(Health::Auth | Health::Probe(ProbeResult::Unauthorized)) => Indicator::Auth,
        Some(Health::Starting) => Indicator::Connecting,
        Some(Health::Checking { managed: true }) => Indicator::Connecting,
        Some(Health::Checking { managed: false }) => Indicator::Unknown,
        Some(Health::Probe(ProbeResult::Healthy { .. })) => Indicator::Healthy,
        Some(Health::Probe(ProbeResult::Unreachable)) => Indicator::Unreachable,
        Some(Health::Incompatible) => Indicator::Incompatible,
    }
}
