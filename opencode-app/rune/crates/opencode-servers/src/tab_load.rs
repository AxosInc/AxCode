
use opencode_kit::servers::key::{ServerKey, TabKey};
use rune::machine::{Attempt, Effects};

pub const SESSION_TAB_LOAD_TIMEOUT_MS: u64 = 15_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub key: TabKey,
    pub server: ServerKey,
    pub session_id: String,
    pub active: bool,
    pub pending: bool,
    pub cached: bool,
    pub missing: bool,
    pub persisted_title: bool,
    pub server_ready: bool,
    pub connected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Load {
    Loading { attempt: Attempt },
    Unavailable { connected: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Active { issued: Attempt, entries: Vec<(TabKey, Load)> },
    Disposed,
}

impl Default for State {
    fn default() -> State {
        State::Active { issued: Attempt(0), entries: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Sync(Vec<Snapshot>),
    LoadSettled { key: TabKey, attempt: Attempt, cached: bool, missing: bool, connected: bool },
    LoadTimedOut { key: TabKey, attempt: Attempt, connected: bool },
    Disposed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    LoadStart { key: TabKey, server: ServerKey, session_id: String, attempt: Attempt, timeout_ms: u64 },
    LoadClear { attempt: Attempt },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    Preparing,
    Loaded,
    Missing,
    Deferred,
    WaitingServer,
    Unavailable,
    Loading,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FallbackTitle {
    Session,
    Persisted,
    Unknown,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewInput<'a> {
    pub active: bool,
    pub pending: Option<Option<&'a str>>,
    pub loaded: bool,
    pub missing: bool,
    pub persisted_title: Option<&'a str>,
    pub persisted_directory: Option<&'a str>,
    pub server_ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View<'a> {
    pub phase: Phase,
    pub visible: bool,
    pub fallback_title: FallbackTitle,
    pub fallback_directory: Option<&'a str>,
}

pub fn step(state: &mut State, event: Event) -> Effects<Effect> {
    let State::Active { issued, entries } = state else { return Effects::none() };
    match event {
        Event::Disposed => {
            let fx = clear_all(entries, |_| true);
            *state = State::Disposed;
            fx
        }
        Event::Sync(tabs) => sync(issued, entries, tabs),
        Event::LoadSettled { key, attempt, .. } | Event::LoadTimedOut { key, attempt, .. } if !loading(entries, &key, attempt) => Effects::none(),
        Event::LoadSettled { key, attempt, cached, missing, .. } if cached || missing => {
            entries.retain(|(k, _)| *k != key);
            Effects::one(Effect::LoadClear { attempt })
        }
        Event::LoadSettled { key, attempt, connected, .. } | Event::LoadTimedOut { key, attempt, connected } => {
            if let Some((_, load)) = entries.iter_mut().find(|(k, _)| *k == key) {
                *load = Load::Unavailable { connected };
            }
            Effects::one(Effect::LoadClear { attempt })
        }
    }
}

fn loading(entries: &[(TabKey, Load)], key: &TabKey, attempt: Attempt) -> bool {
    entries.iter().any(|(k, l)| k == key && *l == Load::Loading { attempt })
}

pub fn view<'a>(state: &State, key: &TabKey, input: ViewInput<'a>) -> View<'a> {
    let persisted = input.persisted_title.filter(|t| !t.is_empty()).map(|_| FallbackTitle::Persisted);
    if let Some(draft_dir) = input.pending {
        return View { phase: Phase::Preparing, visible: true, fallback_title: FallbackTitle::Session, fallback_directory: draft_dir.or(input.persisted_directory) };
    }
    let view = |phase, visible, fallback_title| View { phase, visible, fallback_title, fallback_directory: input.persisted_directory };
    if input.loaded {
        return view(Phase::Loaded, true, persisted.unwrap_or(FallbackTitle::None));
    }
    if input.missing {
        return view(Phase::Missing, true, persisted.unwrap_or(FallbackTitle::Unknown));
    }
    if let (false, Some(p)) = (input.active, persisted) {
        return view(Phase::Deferred, true, p);
    }
    if !input.server_ready {
        return view(Phase::WaitingServer, persisted.is_some(), persisted.unwrap_or(FallbackTitle::None));
    }
    let unavailable = matches!(state, State::Active { entries, .. } if entries.iter().any(|(k, l)| k == key && matches!(l, Load::Unavailable { .. })));
    if unavailable {
        return view(Phase::Unavailable, true, persisted.unwrap_or(FallbackTitle::Unknown));
    }
    view(Phase::Loading, persisted.is_some(), persisted.unwrap_or(FallbackTitle::None))
}

fn sync(issued: &mut Attempt, entries: &mut Vec<(TabKey, Load)>, tabs: Vec<Snapshot>) -> Effects<Effect> {
    let mut starts = Vec::new();
    let mut next: Vec<(TabKey, Load)> = Vec::new();
    let mut counter = *issued;
    for tab in tabs {
        let needed = !tab.pending && !tab.cached && !tab.missing && (tab.active || !tab.persisted_title) && tab.server_ready;
        if !needed || next.iter().any(|(k, _)| *k == tab.key) {
            continue;
        }
        let entry = entries.iter().find(|(k, _)| *k == tab.key).map(|(_, l)| *l);
        match entry {
            Some(load @ Load::Loading { .. }) => next.push((tab.key, load)),
            Some(Load::Unavailable { connected }) if connected || !tab.connected => next.push((tab.key, Load::Unavailable { connected: tab.connected })),
            _ => {
                counter = Attempt(counter.0 + 1);
                starts.push(Effect::LoadStart { key: tab.key.clone(), server: tab.server, session_id: tab.session_id, attempt: counter, timeout_ms: SESSION_TAB_LOAD_TIMEOUT_MS });
                next.push((tab.key, Load::Loading { attempt: counter }));
            }
        }
    }
    let mut fx = clear_all(entries, |k| !next.iter().any(|(n, _)| n == k));
    if starts.is_empty() && next.len() == entries.len() && next.iter().all(|e| entries.contains(e)) {
        return Effects::none();
    }
    fx.extend(starts);
    *issued = counter;
    *entries = next;
    fx
}

fn clear_all(entries: &[(TabKey, Load)], gone: impl Fn(&TabKey) -> bool) -> Effects<Effect> {
    let mut fx = Effects::none();
    for (key, load) in entries {
        if let (Load::Loading { attempt }, true) = (load, gone(key)) {
            fx.push(Effect::LoadClear { attempt: *attempt });
        }
    }
    fx
}