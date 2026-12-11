
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Duration;

use opencode_kit::model::SessionInfo;
use opencode_search::SearchArena;
use rune::time::Instant;
use rune::{Latest, Tx, Waker};

use crate::{SwitcherHost, SwitcherMode};

const EAGER: usize = 512;
const RECENT: usize = 64;
const FIRST: usize = 64;
const SETTLE: f64 = 1.0;
const IDLE: Duration = Duration::from_secs(10);

type Version = (u32, u64, u32, u64, u64);

fn retire<T: Send + 'static>(x: T) {
    #[cfg(not(target_arch = "wasm32"))]
    drop(std::thread::Builder::new().name("search-free".into()).spawn(move || drop(x)));
    #[cfg(target_arch = "wasm32")]
    drop(x);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    CommandTitles,
    Palette { archived: bool },
    Sessions,
    Home { project: Option<String> },
}

#[derive(Clone, Copy)]
struct Row {
    active_ms: i64,
    archived: bool,
    automation: bool,
    project: u32,
}

struct Snapshot {
    version: Version,
    text: String,
    ids: Vec<Box<str>>,
    ends: Vec<u32>,
    rows: Vec<Row>,
    projects: Vec<String>,
}

type FirstLetterIndex = Box<[Vec<(i32, i64, u32)>; 26]>;
type CachedAnswer = (Scope, String, Vec<(i32, i64, Box<str>)>);

pub(crate) struct Built {
    version: Version,
    ids: Vec<Box<str>>,
    rows: Vec<Row>,
    projects: Vec<String>,
    arena: SearchArena,
    recent: [Vec<u32>; 2],
    first: Option<FirstLetterIndex>,
}

impl Built {
    fn from(s: Snapshot, prepare: bool) -> Self {
        let mut arena = SearchArena::default();
        let mut start = 0;
        for &end in &s.ends {
            arena.push(&s.text[start..end as usize]);
            start = end as usize;
        }
        let ids = s.ids;
        arena.compact();
        let mut order: Vec<u32> = (0..s.rows.len() as u32).filter(|&i| !s.rows[i as usize].automation).collect();
        order.sort_unstable_by_key(|&i| std::cmp::Reverse(s.rows[i as usize].active_ms));
        let recent = [false, true].map(|archived| order.iter().copied().filter(|&i| s.rows[i as usize].archived == archived).take(RECENT).collect());
        let mut built = Built { version: s.version, ids, rows: s.rows, projects: s.projects, arena, recent, first: None };
        if prepare {
            let scope = Scope::Palette { archived: false };
            built.first = Some(Box::new(std::array::from_fn(|i| {
                let letter = char::from(b'a' + i as u8).to_string();
                built.rank(&scope, &letter, FIRST).into_iter().map(|(score, updated, row)| (score, updated, row as u32)).collect()
            })));
        }
        built
    }

    fn query(&self, scope: &Scope, q: &str, limit: usize) -> Vec<(i32, i64, Box<str>)> {
        if q.trim().is_empty() {
            let archived = match scope {
                Scope::CommandTitles | Scope::Sessions => false,
                Scope::Palette { archived } => *archived,
                Scope::Home { .. } => return Vec::new(),
            };
            return self.recent[usize::from(archived)].iter().take(limit).map(|&i| (0, self.rows[i as usize].active_ms, self.ids[i as usize].clone())).collect();
        }
        if let (Scope::Sessions, Some(_), [b]) = (scope, &self.first, q.trim().as_bytes())
            && b.is_ascii_alphabetic()
            && limit <= FIRST
        {
            let mut hits = self.query(&Scope::Palette { archived: false }, q, limit);
            hits.extend(self.query(&Scope::Palette { archived: true }, q, limit));
            hits.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
            return hits;
        }
        if let (Scope::Palette { archived: false } | Scope::CommandTitles, Some(first), [b]) = (scope, &self.first, q.trim().as_bytes())
            && b.is_ascii_alphabetic()
            && limit <= FIRST
        {
            return first[usize::from(b.to_ascii_lowercase() - b'a')]
                .iter()
                .take(limit)
                .map(|&(score, updated, row)| (score, updated, self.ids[row as usize].clone()))
                .collect();
        }
        self.rank(scope, q, limit).into_iter().map(|(score, updated, i)| (score, updated, self.ids[i].clone())).collect()
    }

    fn rank(&self, scope: &Scope, q: &str, limit: usize) -> Vec<(i32, i64, usize)> {
        let project = match scope {
            Scope::Home { project: Some(p) } => Some(self.projects.iter().position(|x| x == p).map_or(u32::MAX - 1, |i| i as u32)),
            _ => None,
        };
        let within = |r: &Row| match scope {
            Scope::CommandTitles => !r.archived,
            Scope::Palette { archived } => r.archived == *archived,
            Scope::Sessions => true,
            Scope::Home { .. } => !r.archived && project.is_none_or(|p| r.project == p),
        };
        let context = |i: usize| within(&self.rows[i]).then(|| (0, self.rows[i].active_ms));
        match scope {
            Scope::CommandTitles => self.arena.ranked_titles(q, limit, context),
            Scope::Palette { .. } | Scope::Sessions => self.arena.ranked_scored_in(q, limit, 1, context),
            Scope::Home { .. } => self.arena.ranked_scored_in(q, limit, 2, context),
        }
    }
}

#[derive(Default)]
enum State {
    #[default]
    Empty,
    Building { shown: Option<Built>, used: Instant },
    Ready { built: Built, at: f64, used: Instant },
    Settling { built: Built, due: f64, used: Instant },
}

enum Event {
    Poll { version: Version, now: f64, wall: Instant, wanted: bool },
    Landed { built: Built, now: f64 },
    BuiltHere { built: Built, now: f64, wall: Instant },
    Asked { wall: Instant },
    Rest { wall: Instant, wanted: bool },
}

enum Effect {
    Build,
    WakeAt(f64),
    Cancel,
}

impl State {
    fn built(&self) -> Option<&Built> {
        match self {
            State::Empty => None,
            State::Building { shown, .. } => shown.as_ref(),
            State::Ready { built, .. } | State::Settling { built, .. } => Some(built),
        }
    }

    fn step(&mut self, event: Event) -> Option<Effect> {
        match (std::mem::take(self), event) {
            (State::Empty, Event::Poll { wanted: true, wall, .. }) => {
                *self = State::Building { shown: None, used: wall };
                Some(Effect::Build)
            }
            (State::Ready { built, at, used }, Event::Poll { version, now, wanted: true, .. }) if built.version != version => {
                if now >= at + SETTLE {
                    *self = State::Building { shown: Some(built), used };
                    Some(Effect::Build)
                } else {
                    let due = at + SETTLE;
                    *self = State::Settling { built, due, used };
                    Some(Effect::WakeAt(due))
                }
            }
            (State::Settling { built, due, used }, Event::Poll { now, wanted: true, .. }) if now >= due => {
                *self = State::Building { shown: Some(built), used };
                Some(Effect::Build)
            }
            (State::Building { shown, used }, Event::Landed { built, now }) => {
                *self = State::Ready { built, at: now, used };
                retire(shown);
                None
            }
            (old, Event::BuiltHere { built, now, wall }) => {
                let used = match &old {
                    State::Empty => wall,
                    State::Building { used, .. } | State::Ready { used, .. } | State::Settling { used, .. } => *used,
                };
                *self = State::Ready { built, at: now, used };
                retire(old);
                None
            }
            (mut state, Event::Asked { wall }) => {
                if let State::Building { used, .. } | State::Ready { used, .. } | State::Settling { used, .. } = &mut state {
                    *used = wall;
                }
                *self = state;
                None
            }
            (old @ (State::Building { used, .. } | State::Ready { used, .. } | State::Settling { used, .. }), Event::Rest { wall, wanted: false })
                if wall.duration_since(used) >= IDLE =>
            {
                retire(old);
                Some(Effect::Cancel)
            }
            (state, _) => {
                *self = state;
                None
            }
        }
    }
}

#[derive(Default)]
pub struct SessionSearch {
    state: RefCell<State>,
    worker: Latest<Built>,
    last: RefCell<Vec<CachedAnswer>>,
    generation: Cell<u64>,
}

impl SessionSearch {
    pub fn set_waker(&mut self, waker: Waker) {
        self.worker.set_waker(waker);
    }

    pub fn invalidate(&self) {
        self.generation.set(self.generation.get() + 1);
    }
}

fn session_version(host: &dyn SwitcherHost) -> Version {
    let (s_id, s_ver) = host.sessions_version();
    let (p_id, p_ver) = host.projects_version();
    (s_id, s_ver, p_id, p_ver, host.session_search().generation.get())
}

fn is_wanted(host: &dyn SwitcherHost) -> bool {
    let sw = host.switcher();
    let palette = sw.is_open() && sw.mode != SwitcherMode::Commands;
    palette || host.home_search_active()
}

pub fn is_building(host: &dyn SwitcherHost) -> bool {
    host.sessions().len() >= EAGER && host.session_search().state.borrow().built().is_none()
}

pub fn rest(host: &mut dyn SwitcherHost) {
    let event = Event::Rest { wall: Instant::now(), wanted: is_wanted(host) };
    let ss = host.session_search_mut();
    if let Some(Effect::Cancel) = ss.state.get_mut().step(event) {
        ss.worker.cancel();
        ss.last.get_mut().clear();
    }
}

fn recent_sessions(host: &dyn SwitcherHost, archived: bool, limit: usize) -> Vec<(i32, i64, Box<str>)> {
    let mut rows: Vec<(i64, &str)> = host
        .sessions()
        .iter()
        .filter(|s| s.parent.is_none() && s.archived.is_some() == archived && !crate::is_automation(&s.title))
        .map(|s| (host.session_active_ms(s), s.id.as_str()))
        .collect();
    if limit < rows.len() {
        rows.select_nth_unstable_by_key(limit, |r| std::cmp::Reverse(r.0));
        rows.truncate(limit);
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.0));
    rows.into_iter().map(|(active, id)| (0, active, id.into())).collect()
}

fn session_snapshot(host: &dyn SwitcherHost) -> Snapshot {
    let mut labels: HashMap<(&str, &str), (String, u32)> = HashMap::new();
    let mut projects: Vec<String> = Vec::new();
    let roots = host.sessions().iter().filter(|s| s.parent.is_none());
    let (mut text, mut ends, mut rows, mut ids) = (String::new(), Vec::new(), Vec::new(), Vec::new());
    for s in roots {
        let (label, project) = labels.entry((&s.project, &s.directory)).or_insert_with(|| {
            let project = host.project_for_session(s).map_or(u32::MAX, |p| match projects.iter().position(|x| *x == p.id) {
                Some(i) => i as u32,
                None => {
                    projects.push(p.id.clone());
                    projects.len() as u32 - 1
                }
            });
            (crate::project_label(host, s), project)
        });
        let title = if s.title.is_empty() { opencode_i18n::t!("rune.session.untitled") } else { s.title.as_str() };
        text.push_str(title);
        text.push('\0');
        text.push_str(label);
        ids.push(s.id.as_str().into());
        ends.push(text.len() as u32);
        rows.push(Row { active_ms: host.session_active_ms(s), archived: s.archived.is_some(), automation: crate::is_automation(&s.title), project: *project });
    }
    Snapshot { version: session_version(host), text, ids, ends, rows, projects }
}

pub fn poll(host: &mut dyn SwitcherHost, now: f64, tx: &mut Tx) -> bool {
    let landed = host.session_search_mut().worker.take();
    let changed = landed.is_some();
    if let Some(built) = landed {
        let ss = host.session_search_mut();
        ss.state.get_mut().step(Event::Landed { built, now });
        ss.last.get_mut().clear();
    }
    let wanted = host.view_runs() > 1 && host.sessions().len() >= EAGER && is_wanted(host);
    let version = session_version(host);
    let effect = host.session_search_mut().state.get_mut().step(Event::Poll { version, now, wall: Instant::now(), wanted });
    match effect {
        Some(Effect::Build) => {
            let snapshot = session_snapshot(host);
            let waker = host.peer_waker();
            let ss = host.session_search_mut();
            if let Some(w) = waker {
                ss.worker.set_waker(w);
            }
            ss.worker.request(snapshot, |s| Built::from(s, true));
        }
        Some(Effect::WakeAt(due)) => tx.wake_at(due),
        Some(Effect::Cancel) | None => {}
    }
    changed
}

pub fn find_sessions(host: &dyn SwitcherHost, scope: Scope, q: &str, limit: usize) -> Vec<(i32, i64, Box<str>)> {
    let ss = host.session_search();
    let version = session_version(host);
    let stale = ss.state.borrow().built().is_none_or(|b| b.version != version);
    if stale && host.sessions().len() < EAGER {
        let built = Built::from(session_snapshot(host), false);
        ss.state.borrow_mut().step(Event::BuiltHere { built, now: host.clock(), wall: Instant::now() });
        ss.last.borrow_mut().clear();
    }
    ss.state.borrow_mut().step(Event::Asked { wall: Instant::now() });
    if let Some((_, _, hits)) = ss.last.borrow().iter().find(|(s, query, _)| *s == scope && query == q) {
        return hits.clone();
    }
    let hits = match (ss.state.borrow().built(), &scope) {
        (Some(b), _) => b.query(&scope, q, limit),
        (None, Scope::Palette { archived }) if q.trim().is_empty() => recent_sessions(host, *archived, limit),
        (None, Scope::CommandTitles | Scope::Sessions) if q.trim().is_empty() => recent_sessions(host, false, limit),
        (None, _) => Vec::new(),
    };
    let mut last = ss.last.borrow_mut();
    last.retain(|(s, _, _)| *s != scope);
    last.push((scope, q.to_owned(), hits.clone()));
    hits
}

pub fn search_session<'a>(host: &'a dyn SwitcherHost, id: &str) -> Option<&'a SessionInfo> {
    host.session(id).filter(|s| s.parent.is_none())
}