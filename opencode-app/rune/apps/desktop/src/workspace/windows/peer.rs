
#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

use opencode_kit::client::{EventHub, Incoming};
use opencode_kit::model::{Inbox, Pending, Project, SessionInfo, Transcript};
use rune::Tracked;

use crate::events::Heard;
use crate::{App, Source};

#[derive(Default)]
pub struct ServerData {
    recent_page: Tracked<crate::recent_page::Page>,
    recent_reload: crate::recent_page::Reload,
    projects: Tracked<Vec<Project>>,
    sessions: Tracked<Vec<SessionInfo>>,
    transcripts: Tracked<HashMap<String, Transcript>>,
    transcript_edits: crate::events::TranscriptEdits,
    running: Tracked<HashSet<String>>,
    stops: Tracked<crate::stop::Stops>,
    requests: Tracked<HashSet<(String, String)>>,
    pending: Tracked<Vec<Pending>>,
    inboxes: Tracked<HashMap<String, Inbox>>,
    unsent: Tracked<crate::send_failed::Log>,
    session_search: crate::switcher::search_index::SessionSearch,
}

impl ServerData {
    fn swap(&mut self, s: &mut App) {
        std::mem::swap(&mut self.recent_page, &mut s.recent_page);
        std::mem::swap(&mut self.recent_reload, &mut s.recent_reload);
        std::mem::swap(&mut self.projects, &mut s.projects);
        std::mem::swap(&mut self.sessions, &mut s.sessions);
        std::mem::swap(&mut self.transcripts, &mut s.transcripts);
        std::mem::swap(&mut self.transcript_edits, &mut s.transcript_edits);
        std::mem::swap(&mut self.running, &mut s.running);
        std::mem::swap(&mut self.stops, &mut s.stops);
        std::mem::swap(&mut self.requests, &mut s.requests);
        std::mem::swap(&mut self.pending, &mut s.pending);
        std::mem::swap(&mut self.inboxes, &mut s.inboxes);
        std::mem::swap(&mut self.unsent, &mut s.unsent);
        std::mem::swap(&mut self.session_search, &mut s.session_search);
    }

    fn take(s: &mut App) -> ServerData {
        let mut data = ServerData::default();
        data.swap(s);
        data
    }

    fn absorb(&mut self, mut from: ServerData) {
        if self.sessions.is_empty() {
            *self.recent_page = std::mem::take(&mut *from.recent_page);
            self.recent_reload = from.recent_reload;
        }
        if self.projects.is_empty() {
            *self.projects = std::mem::take(&mut *from.projects);
        }
        for info in from.sessions.drain(..) {
            if !self.sessions.iter().any(|x| x.id == info.id) {
                self.sessions.push(info);
            }
        }
        for (id, transcript) in std::mem::take(&mut *from.transcripts) {
            self.transcripts.entry(id).or_insert(transcript);
        }
        self.running.extend(std::mem::take(&mut *from.running));
        self.stops.active_sync.absorb(std::mem::take(&mut from.stops.active_sync));
        self.requests.extend(std::mem::take(&mut *from.requests));
        for p in std::mem::take(&mut *from.pending) {
            if !self.pending.iter().any(|x| x.id() == p.id()) {
                self.pending.push(p);
            }
        }
        for (id, inbox) in std::mem::take(&mut *from.inboxes) {
            self.inboxes.entry(id).or_insert(inbox);
        }
        self.unsent.absorb(std::mem::take(&mut *from.unsent));
    }
}

struct Vault {
    data: ServerData,
    at: At,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum At {
    Home,
    Out { token: u64 },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Current,
    Stale,
}

struct Member {
    token: u64,
    wake: Option<rune::Waker>,
    heard: VecDeque<Rc<Heard>>,
    view: View,
}

struct Stream {
    hub: EventHub,
    events: Receiver<Incoming>,
}

pub struct ServerPeer {
    vault: RefCell<Vault>,
    stream: Stream,
    members: RefCell<Vec<Member>>,
    wakers: Arc<Mutex<Vec<(u64, rune::Waker)>>>,
}

impl ServerPeer {
    pub fn with_data<R>(
        &self,
        f: impl FnOnce(&[SessionInfo], &HashSet<String>, &HashMap<String, Transcript>) -> R,
    ) -> Option<R> {
        let vault = self.vault.borrow();
        (vault.at == At::Home).then(|| f(&vault.data.sessions, &vault.data.running, &vault.data.transcripts))
    }

    pub fn data_version(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let vault = self.vault.borrow();
        if vault.at != At::Home {
            return 0;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (
            Tracked::id(&vault.data.sessions),
            Tracked::version(&vault.data.sessions),
            Tracked::id(&vault.data.running),
            Tracked::version(&vault.data.running),
            Tracked::id(&vault.data.transcripts),
            Tracked::version(&vault.data.transcripts),
        )
            .hash(&mut h);
        h.finish()
    }

    pub fn user_message_ids(&self) -> Vec<String> {
        let vault = self.vault.borrow();
        if vault.at != At::Home {
            return Vec::new();
        }
        vault
            .data
            .transcripts
            .values()
            .flat_map(|t| t.messages.iter())
            .filter_map(|m| match m {
                opencode_kit::model::Message::User { id, .. } => Some(id.clone()),
                _ => None,
            })
            .chain(vault.data.inboxes.values().flat_map(|i| i.items.iter().map(|it| it.id.clone())))
            .collect()
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Edit {
    #[default]
    Clean,
    Dirty,
}

#[derive(Default)]
pub struct Link {
    peer: Option<Rc<ServerPeer>>,
    token: u64,
    edit: Edit,
    local: ServerData,
}

impl Link {
    pub(crate) fn local_user_message_ids(&self) -> Vec<String> {
        self.local
            .transcripts
            .values()
            .flat_map(|t| t.messages.iter())
            .filter_map(|m| match m {
                opencode_kit::model::Message::User { id, .. } => Some(id.clone()),
                _ => None,
            })
            .chain(self.local.inboxes.values().flat_map(|i| i.items.iter().map(|it| it.id.clone())))
            .collect()
    }

    pub(crate) fn home_data_stamp(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let hash_data = |data: &ServerData| {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (
                Tracked::id(&data.projects),
                Tracked::version(&data.projects),
                Tracked::id(&data.sessions),
                Tracked::version(&data.sessions),
                Tracked::id(&data.recent_page),
                Tracked::version(&data.recent_page),
            )
                .hash(&mut h);
            h.finish()
        };
        match &self.peer {
            Some(peer) => {
                let vault = peer.vault.borrow();
                if vault.at == At::Home { hash_data(&vault.data) } else { 0 }
            }
            None => hash_data(&self.local),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn has_session(&self, sid: &str) -> bool {
        match &self.peer {
            Some(peer) => {
                let vault = peer.vault.borrow();
                vault.at == At::Home && vault.data.sessions.iter().any(|s| s.id == sid)
            }
            None => self.local.sessions.iter().any(|s| s.id == sid),
        }
    }
}

thread_local! {
    static TOKENS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn next_token() -> u64 {
    TOKENS.with(|t| {
        t.set(t.get() + 1);
        t.get()
    })
}

pub fn stash(s: &mut App) {
    if s.store.peer.is_none() {
        s.store.local = ServerData::take(s);
    }
}

pub fn unstash(s: &mut App) {
    if s.store.peer.is_none() {
        let mut local = std::mem::take(&mut s.store.local);
        local.swap(s);
    }
}

pub fn member(peer: Rc<ServerPeer>, wake: Option<rune::Waker>) -> Link {
    let token = next_token();
    if let Some(w) = &wake {
        peer.wakers.lock().unwrap_or_else(|e| e.into_inner()).push((token, w.clone()));
    }
    peer.members.borrow_mut().push(Member { token, wake, heard: VecDeque::new(), view: View::Current });
    Link { peer: Some(peer), token, edit: Edit::Clean, local: ServerData::default() }
}

pub fn enter(s: &mut App) {
    let Some(peer) = s.store.peer.clone() else { return };
    let token = s.store.token;
    let mut vault = peer.vault.borrow_mut();
    match vault.at {
        At::Home => {
            vault.data.swap(s);
            vault.at = At::Out { token };
        }
        At::Out { token: other } if other == token => {}
        At::Out { token: other } => panic!("window {token}'s turn found the server data in window {other}'s"),
    }
}

pub fn leave(s: &mut App) {
    let Some(peer) = s.store.peer.clone() else { return };
    let token = s.store.token;
    let mut vault = peer.vault.borrow_mut();
    match vault.at {
        At::Out { token: t } if t == token => {
            vault.data.swap(s);
            vault.at = At::Home;
        }
        At::Home => {}
        At::Out { token: other } => panic!("window {token}'s turn ended with the server data in window {other}'s"),
    }
    drop(vault);
    if std::mem::take(&mut s.store.edit) == Edit::Dirty {
        stale_others(&peer, s.store.token);
    }
}

fn stale_others(peer: &ServerPeer, token: u64) {
    let wake: Vec<_> = peer.members.borrow_mut().iter_mut().filter(|m| m.token != token).filter_map(|m| {
        m.view = View::Stale;
        m.wake.clone()
    }).collect();
    wake.iter().for_each(|w| w());
}

pub fn touch(s: &mut App) {
    if s.store.peer.is_some() {
        s.store.edit = Edit::Dirty;
    }
}

pub fn behind(s: &mut App) -> bool {
    let Some(peer) = &s.store.peer else { return false };
    let token = s.store.token;
    peer.members.borrow_mut().iter_mut().find(|m| m.token == token).is_some_and(|m| std::mem::replace(&mut m.view, View::Current) == View::Stale)
}

pub fn join(s: &mut App, wake: Option<rune::Waker>) {
    let Source::Live { server, .. } = &*s.source else { return };
    let server = server.clone();
    let base = server.base.clone();
    if s.store.peer.as_ref().is_some_and(|p| p.stream.hub.base() == base) {
        return;
    }
    leave_server(s);
    let token = next_token();
    let key = crate::servers::runtime::active(s).clone();
    let found = crate::servers::runtime::peer(&key).filter(|p| p.stream.hub.base() == base);
    let peer = match found {
        Some(peer) => {
            let mut vault = peer.vault.borrow_mut();
            assert!(vault.at == At::Home, "a window joined while another's turn held the server data");
            vault.data.absorb(ServerData::take(s));
            vault.data.swap(s);
            vault.at = At::Out { token };
            drop(vault);
            peer
        }
        None => {
            let wakers: Arc<Mutex<Vec<(u64, rune::Waker)>>> = Arc::default();
            let all = wakers.clone();
            let hub = EventHub::start(server.clone(), crate::reconnect::STREAM_IDLE);
            let events = hub.subscribe(Arc::new(move || all.lock().unwrap_or_else(|e| e.into_inner()).iter().for_each(|(_, w)| w())));
            let vault = Vault { data: ServerData::default(), at: At::Out { token } };
            let peer = Rc::new(ServerPeer { vault: RefCell::new(vault), stream: Stream { hub, events }, members: RefCell::default(), wakers });
            crate::servers::runtime::keep_peer(&key, &peer);
            peer
        }
    };
    if let Some(w) = &wake {
        peer.wakers.lock().unwrap_or_else(|e| e.into_inner()).push((token, w.clone()));
    }
    peer.members.borrow_mut().push(Member { token, wake, heard: VecDeque::new(), view: View::Current });
    **s.store = Link { peer: Some(peer), token, edit: Edit::Dirty, local: ServerData::default() };
}

pub struct Reading {
    recent_page: crate::recent_page::Page,
    projects: Vec<Project>,
    sessions: Vec<SessionInfo>,
    transcripts: HashMap<String, Transcript>,
}

pub fn reading(s: &App) -> Reading {
    Reading { recent_page: (*s.recent_page).clone(), projects: (*s.projects).clone(), sessions: (*s.sessions).clone(), transcripts: (*s.transcripts).clone() }
}

pub fn keep_reading(s: &mut App, reading: Reading) {
    if s.projects.is_empty() {
        *s.projects = reading.projects;
    }
    if s.sessions.is_empty() {
        *s.recent_page = reading.recent_page;
        *s.sessions = reading.sessions;
    }
    for (id, t) in reading.transcripts {
        s.transcripts.entry(id).or_insert(t);
    }
}

pub fn leave_server(s: &mut App) {
    let Some(peer) = s.store.peer.take() else { return };
    let token = s.store.token;
    let mut vault = peer.vault.borrow_mut();
    if vault.at == (At::Out { token }) {
        vault.data.swap(s);
        vault.at = At::Home;
        if vault.data.unsent.release(token) {
            s.store.edit = Edit::Dirty;
        }
    }
    drop(vault);
    peer.members.borrow_mut().retain(|m| m.token != token);
    peer.wakers.lock().unwrap_or_else(|e| e.into_inner()).retain(|(t, _)| *t != token);
    if std::mem::take(&mut s.store.edit) == Edit::Dirty {
        stale_others(&peer, token);
    }
}

pub fn set_waker(s: &App, wake: rune::Waker) {
    let Some(peer) = &s.store.peer else { return };
    let token = s.store.token;
    if let Some(m) = peer.members.borrow_mut().iter_mut().find(|m| m.token == token) {
        m.wake = Some(wake.clone());
    }
    let mut wakers = peer.wakers.lock().unwrap_or_else(|e| e.into_inner());
    wakers.retain(|(t, _)| *t != token);
    wakers.push((token, wake));
}

pub fn waker(s: &App) -> Option<rune::Waker> {
    let Some(peer) = &s.store.peer else { return (*s.waker).clone() };
    let all = peer.wakers.clone();
    Some(Arc::new(move || all.lock().unwrap_or_else(|e| e.into_inner()).iter().for_each(|(_, w)| w())))
}

pub fn token(s: &App) -> u64 {
    s.store.token
}

#[cfg(not(target_arch = "wasm32"))]
pub fn subscribe_to(s: &App, ty: &'static str, wake: rune::Waker) -> Option<(String, Receiver<Incoming>)> {
    let hub = &s.store.peer.as_ref()?.stream.hub;
    Some((hub.base().to_owned(), hub.subscribe_to(ty, wake)))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn base(s: &App) -> Option<&str> {
    Some(s.store.peer.as_ref()?.stream.hub.base())
}

pub fn joined(s: &App) -> bool {
    s.store.peer.is_some()
}

pub fn in_turn(s: &mut App, f: impl FnOnce(&mut App)) {
    crate::servers::runtime::enter(s);
    f(s);
    crate::servers::runtime::leave(s);
}

pub fn heard(s: &mut App) -> Vec<Rc<Heard>> {
    let Some(peer) = s.store.peer.clone() else { return Vec::new() };
    let fresh: Vec<Incoming> = peer.stream.events.try_iter().collect();
    if !fresh.is_empty() {
        let applied: Vec<Rc<Heard>> = fresh.into_iter().map(|m| Rc::new(s.apply_shared(m))).collect();
        let token = s.store.token;
        let wake: Vec<_> = peer.members.borrow_mut().iter_mut().filter_map(|m| {
            m.heard.extend(applied.iter().cloned());
            m.wake.clone().filter(|_| m.token != token)
        }).collect();
        wake.iter().for_each(|w| w());
    }
    let token = s.store.token;
    peer.members.borrow_mut().iter_mut().find(|m| m.token == token).map(|m| m.heard.drain(..).collect()).unwrap_or_default()
}