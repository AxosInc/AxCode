
use std::collections::HashMap;
use std::time::Duration;
use rune::time::Instant;

use serde_json::Value;

use crate::App;

#[derive(Clone, Debug)]
pub struct Stub {
    id: String,
    kind: Kind,
    created: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Assistant,
    Prompt,
    Other,
}

pub(crate) fn oldest_position(stubs: &[Stub]) -> Option<(i64, String)> {
    stubs
        .iter()
        .filter(|s| !s.id.is_empty())
        .min_by(|a, b| (a.created, a.id.as_str()).cmp(&(b.created, b.id.as_str())))
        .map(|s| (s.created, s.id.clone()))
}

pub fn stubs(page: &Value) -> Vec<Stub> {
    page["data"].as_array().into_iter().flatten().map(|m| Stub {
        id: m["id"].as_str().unwrap_or("").to_owned(),
        kind: match m["type"].as_str() {
            Some("assistant") => Kind::Assistant,
            Some("user" | "shell") => Kind::Prompt,
            _ => Kind::Other,
        },
        created: m["time"]["created"].as_i64().unwrap_or(0),
    }).collect()
}

#[derive(Debug)]
pub struct Window {
    opened: i64,
    first: u32,
    older: u32,
    stubs: Vec<Stub>,
    places: HashMap<String, usize>,
    start: Start,
    first_read: bool,
    sync: Sync,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Start {
    Unknown,
    At(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sync {
    Current,
    Forgotten,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Held<'a> {
    Unknown,
    From(&'a str),
}

impl Window {
    fn locate(&mut self) {
        let complete = self.first_read;
        let before: Vec<usize> = (0..self.stubs.len()).filter(|&i| self.stubs[i].created <= self.opened).collect();
        let size = first_read(&self.stubs, &before, self.first as usize) + 20 * self.older as usize;
        let n = before.len();
        self.start = if self.stubs.is_empty() || (size >= n && !complete) {
            Start::Unknown
        } else if size >= n {
            Start::At(0)
        } else {
            Start::At(before[n - size])
        };
    }

    fn holds(&self, id: &str) -> bool {
        match self.start {
            Start::Unknown => true,
            Start::At(from) => self.places.get(id).is_none_or(|&at| at >= from),
        }
    }

    fn read(&mut self, page: &[Stub], older: bool) {
        let fresh: Vec<Stub> = page.iter().rev().filter(|s| !s.id.is_empty() && !self.places.contains_key(&s.id)).cloned().collect();
        if fresh.is_empty() {
            return;
        }
        if older {
            self.stubs.splice(0..0, fresh);
        } else {
            self.stubs.extend(fresh);
        }
        self.places = self.stubs.iter().enumerate().map(|(i, s)| (s.id.clone(), i)).collect();
    }
}

fn first_read(stubs: &[Stub], before: &[usize], first: usize) -> usize {
    let n = before.len();
    let mut size = first.min(n);
    let Some(assistant) = before[n - size..].iter().copied().find(|&i| stubs[i].kind == Kind::Assistant) else { return size };
    let needs_parent = |size: usize| {
        let read = &before[n - size..];
        let prompt = read.iter().position(|&i| stubs[i].kind == Kind::Prompt);
        read.iter().position(|&i| i == assistant).is_some_and(|at| prompt.is_none_or(|p| at < p))
    };
    for _ in 0..3 {
        if size >= n || !needs_parent(size) {
            break;
        }
        size = (size + 20).min(n);
    }
    size
}

#[derive(Default)]
pub struct Windows {
    map: HashMap<(String, String), Window>,
    reader: Reader,
}

impl Windows {
    pub fn retain(&mut self, server: &str, keep: &dyn Fn(&str) -> bool) {
        self.map.retain(|(s, id), _| s != server || keep(id));
    }

    pub fn forget(&mut self, server: &str, id: &str) {
        self.map.remove(&(server.to_owned(), id.to_owned()));
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Reader {
    #[default]
    Away,
    Near(String),
    Landed { id: String, at: Instant },
}

const SETTLE: Duration = Duration::from_millis(300);

impl Reader {
    fn step(&self, near: &str, now: Instant) -> (Reader, bool) {
        match (self, near.is_empty()) {
            (Reader::Landed { at, .. }, true) if now.duration_since(*at) < SETTLE => (self.clone(), false),
            (_, true) => (Reader::Away, false),
            (Reader::Near(id), false) if id == near => (self.clone(), false),
            (Reader::Landed { id, at }, false) if id == near && now.duration_since(*at) < SETTLE => (Reader::Near(near.to_owned()), false),
            (_, false) => (Reader::Near(near.to_owned()), true),
        }
    }
}

impl App {
    pub(crate) fn window_opened(&mut self, id: &str) {
        let first = if self.settings.timeline_detail.preset() == Some(COMPACT) { 40 } else { 20 };
        let key = (server(self), id.to_owned());
        let opened = *self.now_ms;
        let w = self.context_windows.map.entry(key).or_insert_with(|| Window { opened, first, older: 0, stubs: vec![], places: HashMap::new(), start: Start::Unknown, first_read: false, sync: Sync::Current });
        if w.sync == Sync::Forgotten {
            (w.opened, w.first, w.older, w.sync) = (opened, first, 0, Sync::Current);
        }
        w.locate();
    }

    pub(crate) fn window_read(&mut self, id: &str, stubs: &[Stub], older: bool, first: bool) {
        let key = (server(self), id.to_owned());
        let Some(w) = self.context_windows.map.get_mut(&key) else { return };
        w.read(stubs, older);
        w.first_read |= first && (older || w.stubs.len() == stubs.len());
        w.locate();
    }

    pub(crate) fn windows_forgotten(&mut self) {
        for w in self.context_windows.map.values_mut() {
            w.sync = Sync::Forgotten;
        }
    }

    pub(crate) fn poll_context_window(&mut self) -> bool {
        let (reader, approached) = self.context_windows.reader.step(&self.pages.near_top(), Instant::now());
        if reader == self.context_windows.reader {
            return false;
        }
        self.context_windows.reader = reader;
        let Reader::Near(id) = &self.context_windows.reader else { return false };
        let read = self.pages.first_read_done(id);
        let key = (server(self), id.clone());
        match self.context_windows.map.get_mut(&key) {
            Some(w) if approached && read => {
                w.older += 1;
                w.locate();
                true
            }
            _ => false,
        }
    }

    pub(crate) fn context_window_landed(&mut self, id: &str) {
        self.context_windows.reader = Reader::Landed { id: id.to_owned(), at: Instant::now() };
    }

    pub fn held(&self, id: &str) -> Option<Held<'_>> {
        let w = self.context_windows.map.get(&(server(self), id.to_owned()))?;
        Some(match w.start {
            Start::Unknown => Held::Unknown,
            Start::At(from) => Held::From(&w.stubs[from].id),
        })
    }

    pub fn holds(&self, id: &str, message: &str) -> bool {
        self.context_windows.map.get(&(server(self), id.to_owned())).is_none_or(|w| w.holds(message))
    }
}

fn server(app: &App) -> String {
    crate::servers::runtime::active(app).as_str().to_owned()
}

const COMPACT: usize = 2;