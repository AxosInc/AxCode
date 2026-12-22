
use opencode_kit::client::Server;
use opencode_kit::model::{self, SessionInfo};
use opencode_kit::servers::ServerKey;
use opencode_search::query::percent_encode;
use rune::machine::{Attempt, Effects, Seq};
use rune::{Latest, Waker};

use crate::home_search::HOME_SESSION_INDEX_LIMIT;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub server: ServerKey,
    pub scope: String,
    pub directories: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub enum State {
    #[default]
    Idle,
    Loading {
        target: Target,
        attempt: Attempt,
    },
    Refreshing {
        target: Target,
        attempt: Attempt,
        sessions: Vec<SessionInfo>,
    },
    Loaded {
        target: Target,
        sessions: Vec<SessionInfo>,
    },
    Stale {
        target: Target,
        sessions: Vec<SessionInfo>,
    },
    Failed {
        target: Target,
    },
}

pub enum Event<'a> {
    LeftHome,
    Synced { target: Option<Target>, connected: bool },
    Resolved { attempt: Attempt, sessions: Option<Vec<SessionInfo>> },
    Remove { server: &'a ServerKey, ids: &'a [String] },
    Renamed { server: &'a ServerKey, id: &'a str, title: &'a str },
    Invalidate { server: &'a ServerKey },
}

pub enum Effect {
    Fetch { attempt: Attempt, directories: Vec<String> },
    Cancel,
}

impl State {
    pub fn step(&mut self, seq: &mut Seq, event: Event<'_>) -> Effects<Effect> {
        match event {
            Event::LeftHome => match std::mem::take(self) {
                State::Loaded { target, sessions } | State::Stale { target, sessions } => {
                    *self = State::Stale { target, sessions };
                    Effects::none()
                }
                State::Refreshing { target, sessions, .. } => {
                    *self = State::Stale { target, sessions };
                    Effects::one(Effect::Cancel)
                }
                State::Loading { .. } => {
                    *self = State::Idle;
                    Effects::one(Effect::Cancel)
                }
                State::Failed { .. } | State::Idle => {
                    *self = State::Idle;
                    Effects::none()
                }
            },
            Event::Synced { target: None, .. } => {
                let had_in_flight = matches!(self, State::Loading { .. } | State::Refreshing { .. });
                *self = State::Idle;
                if had_in_flight { Effects::one(Effect::Cancel) } else { Effects::none() }
            }
            Event::Synced { target: Some(target), connected: false } => match std::mem::take(self) {
                State::Loaded { target: cur, sessions } | State::Stale { target: cur, sessions } if cur.scope == target.scope => {
                    *self = State::Stale { target: cur, sessions };
                    Effects::none()
                }
                State::Refreshing { target: cur, sessions, .. } if cur.scope == target.scope => {
                    *self = State::Stale { target: cur, sessions };
                    Effects::one(Effect::Cancel)
                }
                State::Loading { .. } | State::Refreshing { .. } => {
                    *self = State::Idle;
                    Effects::one(Effect::Cancel)
                }
                _ => {
                    *self = State::Idle;
                    Effects::none()
                }
            },
            Event::Synced { target: Some(target), connected: true } => {
                if target.directories.is_empty() {
                    let had_in_flight = matches!(self, State::Loading { .. } | State::Refreshing { .. });
                    *self = State::Idle;
                    return if had_in_flight { Effects::one(Effect::Cancel) } else { Effects::none() };
                }
                match std::mem::take(self) {
                    cur @ (State::Loading { .. } | State::Refreshing { .. } | State::Loaded { .. } | State::Failed { .. })
                        if cur.target() == Some(&target) =>
                    {
                        *self = cur;
                        Effects::none()
                    }
                    State::Stale { target: cur, sessions }
                    | State::Loaded { target: cur, sessions }
                    | State::Refreshing { target: cur, sessions, .. }
                        if cur.scope == target.scope =>
                    {
                        let attempt = seq.next();
                        let dirs = target.directories.clone();
                        *self = State::Refreshing { target, attempt, sessions };
                        Effects::one(Effect::Fetch { attempt, directories: dirs })
                    }
                    _ => {
                        let attempt = seq.next();
                        let dirs = target.directories.clone();
                        *self = State::Loading { target, attempt };
                        Effects::one(Effect::Fetch { attempt, directories: dirs })
                    }
                }
            }
            Event::Resolved { attempt, sessions } => match std::mem::take(self) {
                State::Loading { target, attempt: current } if current == attempt => {
                    *self = match sessions {
                        Some(sessions) => State::Loaded { target, sessions },
                        None => State::Failed { target },
                    };
                    Effects::none()
                }
                State::Refreshing { target, attempt: current, sessions: prev } if current == attempt => {
                    *self = match sessions {
                        Some(sessions) => State::Loaded { target, sessions },
                        None => State::Stale { target, sessions: prev },
                    };
                    Effects::none()
                }
                other => {
                    *self = other;
                    Effects::none()
                }
            },
            Event::Remove { server, ids } => {
                if !ids.is_empty() {
                    match self {
                        State::Loaded { target, sessions }
                        | State::Stale { target, sessions }
                        | State::Refreshing { target, sessions, .. }
                            if target.server == *server =>
                        {
                            sessions.retain(|s| !ids.iter().any(|id| id == &s.id));
                        }
                        _ => {}
                    }
                }
                Effects::none()
            }
            Event::Renamed { server, id, title } => {
                match self {
                    State::Loaded { target, sessions }
                    | State::Stale { target, sessions }
                    | State::Refreshing { target, sessions, .. }
                        if target.server == *server =>
                    {
                        if let Some(s) = sessions.iter_mut().find(|s| s.id == id)
                            && s.title != title
                        {
                            s.title = title.to_owned();
                        }
                    }
                    _ => {}
                }
                Effects::none()
            }
            Event::Invalidate { server } => match std::mem::take(self) {
                State::Loaded { target, sessions } if target.server == *server => {
                    *self = State::Stale { target, sessions };
                    Effects::none()
                }
                State::Refreshing { target, sessions, .. } if target.server == *server => {
                    *self = State::Stale { target, sessions };
                    Effects::one(Effect::Cancel)
                }
                State::Loading { target, .. } if target.server == *server => {
                    *self = State::Idle;
                    Effects::one(Effect::Cancel)
                }
                State::Failed { target } if target.server == *server => {
                    *self = State::Idle;
                    Effects::none()
                }
                other => {
                    *self = other;
                    Effects::none()
                }
            },
        }
    }

    fn target(&self) -> Option<&Target> {
        match self {
            State::Loading { target, .. }
            | State::Refreshing { target, .. }
            | State::Loaded { target, .. }
            | State::Stale { target, .. }
            | State::Failed { target } => Some(target),
            State::Idle => None,
        }
    }

    pub fn sessions_for(&self, scope: &str) -> &[SessionInfo] {
        match self {
            State::Loaded { target, sessions }
            | State::Stale { target, sessions }
            | State::Refreshing { target, sessions, .. }
                if target.scope == scope =>
            {
                sessions
            }
            _ => &[],
        }
    }
}

pub struct ProjectSessions {
    state: State,
    seq: Seq,
    fetch: Latest<(Attempt, Option<Vec<SessionInfo>>)>,
}

impl Default for ProjectSessions {
    fn default() -> Self {
        Self { state: State::Idle, seq: Seq::default(), fetch: Latest::default() }
    }
}

impl ProjectSessions {
    pub fn set_waker(&mut self, waker: Waker) {
        self.fetch = Latest::new(waker);
    }

    pub fn sessions_for(&self, scope: &str) -> &[SessionInfo] {
        self.state.sessions_for(scope)
    }

    pub fn affects(&self, server: &ServerKey) -> bool {
        self.state.target().is_some_and(|t| t.server == *server)
    }

    pub fn session(&self, id: &str) -> Option<&SessionInfo> {
        match &self.state {
            State::Loaded { sessions, .. } | State::Stale { sessions, .. } | State::Refreshing { sessions, .. } => {
                sessions.iter().find(|s| s.id == id)
            }
            _ => None,
        }
    }

    pub fn leave_home(&mut self) {
        for effect in self.state.step(&mut self.seq, Event::LeftHome) {
            if matches!(effect, Effect::Cancel) {
                self.fetch.cancel();
            }
        }
    }

    pub fn remove(&mut self, server: &ServerKey, ids: &[String]) -> bool {
        let before = self.current_len();
        self.state.step(&mut self.seq, Event::Remove { server, ids });
        self.current_len() != before
    }

    pub fn rename(&mut self, server: &ServerKey, id: &str, title: &str) -> bool {
        let changed = self.session(id).is_some_and(|s| s.title != title);
        self.state.step(&mut self.seq, Event::Renamed { server, id, title });
        changed && self.session(id).is_some_and(|s| s.title == title)
    }

    pub fn invalidate(&mut self, server: &ServerKey) {
        for effect in self.state.step(&mut self.seq, Event::Invalidate { server }) {
            if matches!(effect, Effect::Cancel) {
                self.fetch.cancel();
            }
        }
    }

    pub fn poll(&mut self, target: Option<Target>, connected: bool, server: Option<Server>) -> bool {
        let mut changed = false;
        if let Some((attempt, sessions)) = self.fetch.take() {
            let before_len = self.current_len();
            self.state.step(&mut self.seq, Event::Resolved { attempt, sessions });
            let after_len = self.current_len();
            changed = before_len != after_len || after_len.is_some_and(|n| n > 0);
        }
        let can_fetch = connected && server.is_some();
        let effects = self.state.step(&mut self.seq, Event::Synced { target, connected: can_fetch });
        for effect in effects {
            match effect {
                Effect::Cancel => self.fetch.cancel(),
                Effect::Fetch { attempt, directories } => {
                    let Some(server) = server.clone() else { continue };
                    self.fetch.request(directories, move |dirs| (attempt, fetch_project_sessions(&server, &dirs)));
                }
            }
        }
        changed
    }

    fn current_len(&self) -> Option<usize> {
        match &self.state {
            State::Loaded { sessions, .. } | State::Stale { sessions, .. } | State::Refreshing { sessions, .. } => Some(sessions.len()),
            _ => None,
        }
    }
}

fn fetch_dir_sessions(server: &Server, dir: &str) -> Option<Vec<SessionInfo>> {
    let path = format!(
        "/api/session?directory={}&parentID=null&archived=false&limit={HOME_SESSION_INDEX_LIMIT}&order=desc",
        percent_encode(dir),
    );
    server
        .get(&path)
        .ok()
        .map(|v| model::parse_sessions(&v).into_iter().filter(|s| s.parent.is_none() && s.archived.is_none()).collect())
}

fn fetch_project_sessions(server: &Server, dirs: &[String]) -> Option<Vec<SessionInfo>> {
    let mut out = Vec::new();
    let mut any_ok = false;
    #[cfg(not(target_arch = "wasm32"))]
    if dirs.len() > 1 {
        let results: Vec<Option<Vec<SessionInfo>>> = std::thread::scope(|scope| {
            let handles: Vec<_> = dirs.iter().map(|dir| scope.spawn(move || fetch_dir_sessions(server, dir))).collect();
            handles.into_iter().map(|h| h.join().ok().flatten()).collect()
        });
        for list in results.into_iter().flatten() {
            any_ok = true;
            out.extend(list);
        }
        return any_ok.then_some(out);
    }
    for dir in dirs {
        if let Some(list) = fetch_dir_sessions(server, dir) {
            any_ok = true;
            out.extend(list);
        }
    }
    any_ok.then_some(out)
}