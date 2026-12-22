
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};

use opencode_kit::servers::ServerKey;
use opencode_servers::ServerConn;
use opencode_servers::health::{self, Effect, Event, Health, Indicator, Input, ProbeResult};
use rune::Tx;
use rune::machine::Attempt;

use crate::App;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Timer {
    #[default]
    Stopped,
    Every { due: f64, interval: f64 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum HealthWake {
    #[default]
    Idle,
    Armed { due: f64 },
}

pub(crate) static HEALTH_WAKE: opencode_kernel::Slot<std::cell::Cell<HealthWake>> = opencode_kernel::Slot::new();

fn sync_wake(s: &App, want_due: Option<f64>, tx: &mut Tx) {
    let now = *s.clock;
    let Some(cell) = s.kernel.slots.try_untracked(&HEALTH_WAKE) else {
        if let Some(due) = want_due {
            tx.wake_at(due);
        }
        return;
    };
    let next = match (cell.get(), want_due) {
        (_, None) => HealthWake::Idle,
        (HealthWake::Armed { due: prev }, Some(due)) if prev > now + 1e-6 && prev <= due + 1e-6 => return,
        (_, Some(due)) => {
            tx.wake_at(due);
            HealthWake::Armed { due }
        }
    };
    cell.set(next);
}

enum Answer {
    Probe { key: ServerKey, attempt: Attempt, result: ProbeResult, discovered: Option<opencode_kit::client::Server> },
    Home { key: ServerKey, home: String },
}

struct Runtime {
    state: health::State,
    timer: Timer,
    inputs: Vec<Input>,
    conns: HashMap<ServerKey, ServerConn>,
    hostnames: HashMap<ServerKey, String>,
    homes: HashMap<ServerKey, String>,
    answers: (Sender<Answer>, Receiver<Answer>),
    waiters: u64,
    resolved: HashSet<u64>,
    version: u64,
}

impl Default for Runtime {
    fn default() -> Self {
        Runtime { state: health::State::default(), timer: Timer::Stopped, inputs: Vec::new(), conns: HashMap::new(), hostnames: HashMap::new(), homes: HashMap::new(), answers: channel(), waiters: 0, resolved: HashSet::new(), version: 0 }
    }
}

thread_local! {
    static HEALTH: RefCell<Runtime> = RefCell::default();
}

pub fn get(key: &ServerKey) -> Option<Health> {
    HEALTH.with_borrow(|h| h.state.health(key))
}

pub fn indicator(key: &ServerKey) -> Indicator {
    health::indicator(get(key).as_ref())
}

pub fn is_unauthorized(key: &ServerKey) -> bool {
    health::is_unauthorized(get(key).as_ref())
}

pub fn hostname(key: &ServerKey) -> Option<String> {
    HEALTH.with_borrow(|h| h.hostnames.get(key).cloned())
}

pub fn home(key: &ServerKey) -> Option<String> {
    HEALTH.with_borrow(|h| h.homes.get(key).cloned()).filter(|h| !h.is_empty())
}

pub fn version() -> u64 {
    HEALTH.with_borrow(|h| h.version)
}

pub fn retry(s: &App, tx: &mut Tx) -> Option<u64> {
    if !s.live() {
        return None;
    }
    let (id, before, fx) = HEALTH.with_borrow_mut(|h| {
        let before = shown(h);
        h.waiters += 1;
        (h.waiters, before, health::step(&mut h.state, Event::RetryRequested(h.waiters)))
    });
    run(s, before, fx, tx);
    Some(id)
}

pub fn retry_quiet(s: &App, tx: &mut Tx) {
    if !s.live() {
        return;
    }
    let keys: Vec<ServerKey> = HEALTH.with_borrow(|h| h.conns.keys().cloned().collect());
    for key in keys {
        nudge(s, &key, tx);
    }
}

pub fn nudge(s: &App, key: &ServerKey, tx: &mut Tx) {
    if !s.live() {
        return;
    }
    dispatch(s, Event::Nudged(key.clone()), tx);
}

pub fn streaming(s: &App, key: &ServerKey, up: bool, tx: &mut Tx) {
    if !s.live() {
        return;
    }
    dispatch(s, Event::Streaming { key: key.clone(), up }, tx);
}

pub fn resolved(id: u64) -> bool {
    HEALTH.with_borrow_mut(|h| h.resolved.remove(&id))
}

pub fn poll(s: &App, tx: &mut Tx) -> bool {
    if !s.live() {
        return false;
    }
    let before = version();
    let entries = super::registry::list(s);
    let inputs: Vec<Input> = entries.iter().map(|e| Input::of(&e.conn)).collect();
    let synced = HEALTH.with_borrow_mut(|h| {
        h.conns = entries.into_iter().map(|e| (e.key(), e.conn)).collect();
        if h.inputs == inputs {
            return None;
        }
        let prev = shown(h);
        h.inputs = inputs.clone();
        Some((prev, health::step(&mut h.state, Event::ServersSynced(inputs))))
    });
    if let Some((prev, fx)) = synced {
        run(s, prev, fx, tx);
    }
    let answers: Vec<Answer> = HEALTH.with_borrow(|h| h.answers.1.try_iter().collect());
    for a in answers {
        let (key, attempt, result, discovered) = match a {
            Answer::Home { key, home } => {
                HEALTH.with_borrow_mut(|h| {
                    h.homes.insert(key, home);
                    h.version += 1;
                });
                continue;
            }
            Answer::Probe { key, attempt, result, discovered } => (key, attempt, result, discovered),
        };
        if let Some(actual) = discovered
            && crate::servers::runtime::own_server()
                .as_ref()
                .is_none_or(|o| o.base != actual.base || o.auth_header() != actual.auth_header())
        {
            crate::servers::runtime::set_sidecar(&actual);
            let entries = super::registry::list(s);
            let inputs: Vec<Input> = entries.iter().map(|e| Input::of(&e.conn)).collect();
            let (prev, fx) = HEALTH.with_borrow_mut(|h| {
                let prev = shown(h);
                h.conns = entries.into_iter().map(|e| (e.key(), e.conn)).collect();
                h.inputs = inputs.clone();
                (prev, health::step(&mut h.state, Event::ServersSynced(inputs)))
            });
            run(s, prev, fx, tx);
            continue;
        }
        dispatch(s, Event::ProbeSettled { key, attempt, result }, tx);
    }
    let due = HEALTH.with_borrow(|h| match h.timer {
        Timer::Every { due, .. } => Some(due),
        Timer::Stopped => None,
    });
    if let Some(due) = due {
        if due <= *s.clock {
            let (prev, fx) = HEALTH.with_borrow_mut(|h| {
                let prev = shown(h);
                if let Timer::Every { interval, .. } = h.timer {
                    h.timer = Timer::Every { due: *s.clock + interval, interval };
                }
                (prev, health::step(&mut h.state, Event::PollDue))
            });
            run(s, prev, fx, tx);
        }
        let next_due = HEALTH.with_borrow(|h| match h.timer {
            Timer::Every { due, .. } => Some(due),
            Timer::Stopped => None,
        });
        sync_wake(s, next_due, tx);
    } else {
        sync_wake(s, None, tx);
    }
    version() != before
}

type Shown = Vec<(ServerKey, Health, Option<String>)>;

fn dispatch(s: &App, event: Event, tx: &mut Tx) {
    let (before, fx) = HEALTH.with_borrow_mut(|h| {
        let before = shown(h);
        (before, health::step(&mut h.state, event))
    });
    run(s, before, fx, tx);
}

fn run(s: &App, before: Shown, fx: rune::machine::Effects<Effect>, tx: &mut Tx) {
    let mut changed = false;
    let mut known = Vec::new();
    for effect in fx {
        match effect {
            Effect::Probe { key, attempt, .. } => {
                if let Some(result) = probe(s, &key, attempt) {
                    known.push((key, attempt, result));
                }
            }
            Effect::NotifyProbe(probe) => {
                if let ProbeResult::Healthy { hostname: Some(name), .. } = &probe.result {
                    HEALTH.with_borrow_mut(|h| h.hostnames.insert(probe.key.clone(), name.clone()));
                }
                crate::servers::runtime::reported(&probe);
            }
            Effect::TimerStart { interval_ms } => {
                let interval = interval_ms as f64 / 1000.0;
                let due = *s.clock + interval;
                HEALTH.with_borrow_mut(|h| h.timer = Timer::Every { due, interval });
                sync_wake(s, Some(due), tx);
            }
            Effect::TimerStop => {
                HEALTH.with_borrow_mut(|h| h.timer = Timer::Stopped);
                sync_wake(s, None, tx);
            }
            Effect::ResolveWaiters(ids) => {
                HEALTH.with_borrow_mut(|h| h.resolved.extend(ids));
                changed = true;
            }
        }
    }
    changed |= HEALTH.with_borrow(shown) != before;
    if changed {
        HEALTH.with_borrow_mut(|h| h.version += 1);
        tx.instant();
    }
    for (key, attempt, result) in known {
        dispatch(s, Event::ProbeSettled { key, attempt, result }, tx);
    }
}

fn shown(h: &Runtime) -> Shown {
    h.state.entries.iter().map(|(k, slot)| (k.clone(), slot.health(), h.hostnames.get(k).cloned())).collect()
}

fn probe_http(server: &opencode_kit::client::Server, conn: &ServerConn) -> ProbeResult {
    if let Some(http) = conn.http().filter(|_| !conn.builtin()) {
        return opencode_kit::servers::probe::probe(http);
    }
    let deadline = rune::time::Instant::now() + opencode_kit::servers::probe::PROBE_TIMEOUT;
    let mut count = 0u32;
    loop {
        let remaining = deadline.saturating_duration_since(rune::time::Instant::now());
        if remaining.is_zero() {
            return ProbeResult::Unreachable;
        }
        match server.get_within("/api/info", remaining) {
            Ok(v) => match opencode_kit::servers::probe::ServerInfo::from_json(&v) {
                Some(info) => return ProbeResult::Healthy {
                    version: Some(info.version),
                    hostname: info.hostname.filter(|h| !h.is_empty()),
                },
                None => return ProbeResult::Unreachable,
            },
            Err(e) if e.status() == Some(401) => return ProbeResult::Unauthorized,
            Err(e) if count < opencode_kit::servers::probe::PROBE_RETRIES
                && matches!(e.kind, opencode_kit::wire_error::WireKind::Unreachable(_) | opencode_kit::wire_error::WireKind::Dropped(_) | opencode_kit::wire_error::WireKind::Tls(_)) =>
            {
                count += 1;
                let wait = opencode_kit::servers::probe::PROBE_RETRY_DELAY * count;
                if rune::time::Instant::now() + wait >= deadline {
                    return ProbeResult::Unreachable;
                }
                rune::task::sleep(wait);
            }
            Err(_) => return ProbeResult::Unreachable,
        }
    }
}

fn probe(s: &App, key: &ServerKey, attempt: Attempt) -> Option<ProbeResult> {
    let conn = HEALTH.with_borrow(|h| h.conns.get(key).cloned())?;
    let server = super::registry::server_for(&conn)?;
    let discover_sidecar = key.is_sidecar() && crate::arg("--server").is_none();
    let wake = s.launch.inbox_wake.clone().or_else(|| (*s.waker).clone());
    let ask_home = HEALTH.with_borrow(|h| !h.homes.contains_key(key));
    let send = HEALTH.with_borrow(|h| h.answers.0.clone());
    let key = key.clone();
    crate::plugin_host::tasks::run(move || {
        let current = if discover_sidecar {
            opencode_kit::local_service::discover_local_server(&server)
        } else {
            server.clone()
        };
        let (server, result) = (current.clone(), probe_http(&current, &conn));
        #[cfg(not(target_arch = "wasm32"))]
        let (server, result) = if result == ProbeResult::Unreachable && discover_sidecar && super::sidecar::managed() {
            match super::sidecar::reconnect() {
                Ok(restarted) => {
                    let res = probe_http(&restarted, &conn);
                    (restarted, res)
                }
                Err(_) => (server, result),
            }
        } else {
            (server, result)
        };
        let healthy = matches!(result, ProbeResult::Healthy { .. });
        let discovered = discover_sidecar.then(|| server.clone());
        send.send(Answer::Probe { key: key.clone(), attempt, result, discovered }).ok();
        if let Some(w) = &wake {
            w();
        }
        let Some(v) = (ask_home && healthy).then(|| server.get("/api/location").ok()).flatten() else { return };
        let dir = |v: &serde_json::Value| v["directory"].as_str().unwrap_or_default().to_owned();
        let home = Some(opencode_kit::path::infer_home(&dir(&v))).filter(|h| !h.is_empty()).unwrap_or_else(|| opencode_kit::path::infer_home(&dir(&v["project"])));
        send.send(Answer::Home { key, home }).ok();
        if let Some(w) = &wake {
            w();
        }
    });
    None
}