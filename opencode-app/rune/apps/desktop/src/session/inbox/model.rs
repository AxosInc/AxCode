
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use opencode_kit::model::{Project, SessionInfo};
use opencode_kit::servers::ServerKey;
use rune::Tx;

use crate::layout_state::TabLayout;
use crate::{App, Route, Source};

pub const RECENT_LIMIT: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InboxStatus {
    Approval,
    Input,
    Working,
    Failed,
    Done,
    Ready,
}

#[derive(Clone, Copy, Debug)]
pub struct Entry<'a> {
    pub server: &'a ServerKey,
    pub session: &'a SessionInfo,
    active_ms: i64,
    pub status: InboxStatus,
    pub since: Option<i64>,
    pub project: Option<&'a Project>,
    pub worktree: bool,
    pub branch: Option<&'a str>,
}

impl Entry<'_> {
    pub fn key(&self) -> String {
        crate::tabs::session_uid(self.server, &self.session.id)
    }

    pub fn waiting(&self) -> bool {
        matches!(self.status, InboxStatus::Approval | InboxStatus::Input)
    }
}

#[derive(Clone, Debug)]
pub(super) struct Row {
    pub(super) session: SessionInfo,
    status: InboxStatus,
    since: Option<i64>,
    project: Option<Project>,
    worktree: bool,
    branch: Option<String>,
}

#[derive(Default)]
pub struct Sections<'a> {
    pub current: Vec<Entry<'a>>,
    pub needs: Vec<Entry<'a>>,
    pub recent: Vec<Entry<'a>>,
    pub pinned: usize,
    pub more: bool,
    pub working: Vec<Entry<'a>>,
    pub selected_working: Option<usize>,
    pub selected_archived: Option<usize>,
    pub archived: Vec<Entry<'a>>,
}

fn peek_slice<'s, 'a>(items: &'s [Entry<'a>], expanded: bool, selected: Option<usize>) -> &'s [Entry<'a>] {
    if expanded { items } else if let Some(at) = selected.filter(|&i| i < items.len()) { &items[at..=at] } else { &[] }
}

impl<'a> Sections<'a> {
    pub fn rows(&self, ui: crate::restore::InboxUi) -> Vec<&Entry<'a>> {
        let working = peek_slice(&self.working, ui.working_expanded, self.selected_working);
        let archived = peek_slice(&self.archived, ui.archived_expanded, self.selected_archived);
        let list = self.current.iter().chain(&self.needs).chain(&self.recent);
        match ui.working_placement {
            crate::restore::WorkingPlacement::Shelf => list.chain(archived).chain(working).collect(),
            crate::restore::WorkingPlacement::Inline => list.chain(working).chain(archived).collect(),
        }
    }
}

pub fn working_since(s: &SessionInfo) -> Option<i64> {
    let busy = s.busy?;
    if s.idle.is_some_and(|idle| idle > busy) {
        return None;
    }
    Some(busy)
}

impl App {
    pub fn inbox_entries(&self) -> Vec<Entry<'_>> {
        let here = crate::servers::runtime::active(self);
        let mut list: Vec<Entry<'_>> = if crate::servers::registry::is_hidden(self, here) {
            Vec::new()
        } else {
            let mut l: Vec<_> = self.sessions.iter().filter(|s| s.parent.is_none()).map(|s| self.inbox_entry(here, s)).collect();
            l.extend(self.inbox_archived().iter().filter(|a| self.session(&a.id).is_none()).map(|a| self.inbox_entry(here, a)));
            l
        };
        let listed = crate::servers::runtime::listed();
        let shown = |key: &ServerKey| key != here && !crate::servers::registry::is_hidden(self, key) && listed.iter().any(|l| l.key == *key && !l.signed_out);
        list.extend(self.sidebar_inbox.servers.iter().filter(|(key, _)| shown(key)).flat_map(|(server, rows)| {
            rows.iter().map(move |r| Entry { server, session: &r.session, active_ms: r.session.updated, status: r.status, since: r.since, project: r.project.as_ref(), worktree: r.worktree, branch: r.branch.as_deref() })
        }));
        let place = |e: &Entry<'_>| listed.iter().position(|l| l.key == *e.server).unwrap_or(usize::MAX);
        list.sort_by_key(|e| (std::cmp::Reverse(e.active_ms), place(e)));
        list
    }

    pub fn inbox_entry_of<'a>(&'a self, shown: &crate::inbox_order::Shown) -> Option<Entry<'a>> {
        let here = crate::servers::runtime::active(self);
        if shown.server == *here {
            return self.session(&shown.id).or_else(|| self.inbox_archived().iter().find(|a| a.id == shown.id)).map(|s| self.inbox_entry(here, s));
        }
        let (server, rows) = self.sidebar_inbox.servers.iter().find(|(key, _)| *key == shown.server)?;
        let r = rows.iter().find(|r| r.session.id == shown.id)?;
        Some(Entry { server, session: &r.session, active_ms: r.session.updated, status: r.status, since: r.since, project: r.project.as_ref(), worktree: r.worktree, branch: r.branch.as_deref() })
    }

    fn inbox_entry<'a>(&'a self, server: &'a ServerKey, session: &'a SessionInfo) -> Entry<'a> {
        let (status, since) = self.inbox_status(session);
        let project = self.project_for_session(session).or_else(|| self.project_at(&session.directory));
        Entry { server, session, active_ms: self.recent_page.active_ms(session), status, since, project, worktree: in_worktree(self, session), branch: self.sidebar_inbox.branches.get(server, &session.directory) }
    }

    fn inbox_status(&self, session: &SessionInfo) -> (InboxStatus, Option<i64>) {
        let root = session.id.as_str();
        let (permission, form) = self.family_requests(root);
        let busy = self.family_busy(root);
        let status = if permission.is_some() {
            InboxStatus::Approval
        } else if form.is_some() {
            InboxStatus::Input
        } else if busy {
            InboxStatus::Working
        } else if !session.unread() && !crate::session_menu::unread::manual(self, crate::servers::runtime::active(self), root) {
            InboxStatus::Ready
        } else if session.outcome.as_deref() == Some("failed") {
            InboxStatus::Failed
        } else {
            InboxStatus::Done
        };
        let since = match status {
            InboxStatus::Working => working_since(session),
            InboxStatus::Approval | InboxStatus::Input => {
                let request = if status == InboxStatus::Approval { permission } else { form };
                request
                    .and_then(|id| self.sidebar_inbox.asked.get(id).copied())
                    .or_else(|| working_since(session))
                    .or(Some(session.updated))
            }
            _ => session.idle.or(Some(session.updated)),
        };
        (status, since)
    }

    pub fn inbox_selected(&self, e: &Entry<'_>) -> bool {
        matches!(&*self.route, Route::Session { id, server } if !self.settings_open() && server == e.server && self.root_of(id) == e.session.id)
    }

    pub(crate) fn inbox_archived(&self) -> &[SessionInfo] {
        self.sidebar_inbox.archives.get(crate::servers::runtime::active(self)).map_or(&[], |a| a.list.as_slice())
    }

    pub fn inbox_sections(&self) -> Sections<'_> {
        let ui = self.kernel.slots.get(&crate::restore::RESTORE).inbox;
        self.inbox_sections_with(ui.recent_expanded, ui.archived_expanded)
    }

    pub fn inbox_sections_with(&self, expanded: bool, archived: bool) -> Sections<'_> {
        let list = self.inbox_entries();
        let pins = &crate::tabs::pins::state(self).doc;
        let rank = |e: &Entry<'_>| pins.refs().position(|r| r.server == *e.server && r.session_id == e.session.id);
        let mut top: Vec<(usize, Entry<'_>)> = list.iter().filter_map(|e| rank(e).map(|at| (at, *e))).collect();
        top.sort_by_key(|(at, _)| *at);
        let rest: Vec<Entry<'_>> = list.iter().filter(|e| rank(e).is_none() && !crate::view::is_automation(&e.session.title)).copied().collect();
        let active = || rest.iter().filter(|e| e.session.archived.is_none()).copied();
        let mut needs: Vec<_> = rest.iter().filter(|e| e.waiting()).copied().collect();
        needs.sort_by_key(|e| e.since.unwrap_or(i64::MAX));
        let mut settled: Vec<_> = active().filter(|e| matches!(e.status, InboxStatus::Done | InboxStatus::Failed | InboxStatus::Ready) && super::cutoff::passes(e.session, e.since, super::cutoff::for_server(self, e.server))).collect();
        settled.sort_by_key(|e| std::cmp::Reverse(e.since.unwrap_or(0)));
        let more = settled.len() > RECENT_LIMIT;
        if !expanded {
            settled.truncate(RECENT_LIMIT);
        }
        let pinned = top.len();
        let recent: Vec<_> = top.into_iter().map(|(_, e)| e).chain(settled).collect();
        let mut working: Vec<_> = active().filter(|e| e.status == InboxStatus::Working).collect();
        working.sort_by(|a, b| {
            let start = |e: &Entry<'_>| working_since(e.session).unwrap_or(i64::MAX);
            start(a).cmp(&start(b)).then_with(|| a.session.id.cmp(&b.session.id))
        });
        let mut filed: Vec<_> = rest.iter().filter(|e| e.session.archived.is_some() && !e.waiting() && (self.inbox_selected(e) || super::cutoff::archived_passes(e.session, super::cutoff::for_server(self, e.server)))).copied().collect();
        filed.sort_by_key(|e| std::cmp::Reverse(e.session.archived.unwrap_or(0)));
        let selected_archived = filed.iter().position(|e| self.inbox_selected(e));
        let listed = peek_slice(&filed, archived, selected_archived);
        let shown = |e: &Entry<'_>| [&needs[..], &recent[..], &working[..], listed].iter().any(|g| g.iter().any(|x| x.server == e.server && x.session.id == e.session.id));
        let selected_working = working.iter().position(|e| self.inbox_selected(e));
        let current = list.iter().find(|e| self.inbox_selected(e)).filter(|e| !shown(e)).copied().into_iter().collect();
        Sections { current, needs, recent, pinned, more, working, selected_working, selected_archived, archived: filed }
    }

    pub fn toggle_inbox_working(&mut self) { let w = &mut self.kernel.slots.get_mut(&crate::restore::RESTORE).inbox.working_expanded; *w = !*w; self.record_inbox_shown(); }

    pub fn toggle_inbox_archived(&mut self) { let a = &mut self.kernel.slots.get_mut(&crate::restore::RESTORE).inbox.archived_expanded; *a = !*a; self.record_inbox_shown(); }

    pub fn place_inbox_working(&mut self, at: crate::restore::WorkingPlacement) { self.kernel.slots.get_mut(&crate::restore::RESTORE).inbox.working_placement = at; self.record_inbox_shown(); }

    pub fn toggle_inbox_recent(&mut self) { let r = &mut self.kernel.slots.get_mut(&crate::restore::RESTORE).inbox.recent_expanded; *r = !*r; self.record_inbox_shown(); }

    pub fn inbox_target(&self, key: &str) -> (ServerKey, String) {
        let here = crate::servers::runtime::active(self);
        if let Some(info) = self.sessions.iter().chain(self.inbox_archived()).find(|s| crate::tabs::session_uid(here, &s.id) == key) {
            return (here.clone(), info.id.clone());
        }
        let found = self.sidebar_inbox.servers.iter().find_map(|(server, rows)| rows.iter().find(|r| crate::tabs::session_uid(server, &r.session.id) == key).map(|r| (server.clone(), r.session.id.clone())));
        found.unwrap_or_else(|| (here.clone(), key.to_owned()))
    }

    pub fn open_inbox_session(&mut self, key: &str, tx: &mut Tx) {
        let (server, id) = self.inbox_target(key);
        let (title, dir) = self.sidebar_inbox.servers.iter().find(|(k, _)| *k == server).and_then(|(_, rows)| rows.iter().find(|r| r.session.id == id)).map(|r| (r.session.title.clone(), r.session.directory.clone())).unwrap_or_default();
        crate::servers::runtime::switch(self, &server);
        if self.tab_layout() != crate::layout_state::TabLayout::Inbox && !self.tabs.iter().any(|t| t.is(&server, &id) && !t.is_draft()) {
            let (title, dir) = self.session(&id).or_else(|| self.inbox_archived().iter().find(|a| a.id == id)).map_or((title, dir), |s| (s.title.clone(), s.directory.clone()));
            self.tabs.push(crate::tabs::Tab::session(id.clone(), title, dir).on(server));
            self.save_tabs();
        }
        self.open(&id, tx);
        self.record_inbox_shown();
    }

    pub fn on_inbox_row(&mut self, key: &str, f: impl FnOnce(&mut App, &str)) {
        let (server, id) = self.inbox_target(key);
        crate::servers::runtime::with_server(self, &server, |s| f(s, &id));
    }

    pub fn archive_session(&mut self, id: &str, tx: &mut Tx) {
        let now = *self.now_ms;
        let here = crate::servers::runtime::active(self).clone();
        self.record_inbox_shown();
        let gone_key = crate::tabs::session_uid(&here, id);
        let archive_current = self.nav_current().as_deref() == Some(gone_key.as_str());
        let Some(info) = self.sessions.iter_mut().find(|s| s.id == id) else { return };
        info.archived = Some(info.archived.unwrap_or(now));
        let info = info.clone();
        self.inbox_file(info);
        let tab = self.tabs.iter().find(|t| t.is(&here, id) && !t.is_draft()).map(crate::tabs::Tab::uid);
        let was = match &tab {
            None => super::moves::TabWas::Absent,
            Some(uid) if self.current_tab().as_deref() == Some(uid.as_str()) => super::moves::TabWas::Shown,
            Some(_) => super::moves::TabWas::Behind,
        };
        let successor = archive_current
            .then(|| self.pick_inbox_successor(&here, &[id.to_owned()]))
            .flatten();
        let has_successor = successor.is_some();
        if let Some(next) = successor {
            self.open_inbox_session(&next, tx);
        }
        if let Some(uid) = &tab {
            self.close_tab(uid, tx);
        } else {
            if archive_current && !has_successor {
                self.go_home(tx);
            }
            let routed_family = matches!(&*self.route, Route::Session { id: rid, .. }
                if rid == id
                    || self.ancestors(rid).any(|a| a == id)
                    || self.ancestors(id).any(|a| a == rid.as_str())
            );
            if !routed_family {
                self.hibernate_browser_tabs_for_session(id);
            }
        }
        let sent = crate::servers::runtime::with_server(self, &here, |s| {
            let sent = s.write(opencode_kit::client::Write::Archive(id.to_owned()));
            s.archive_move_sent(id, super::moves::Was::Listed { tab: was }, sent, tx);
            sent
        })
        .unwrap_or(false);
        if sent {
            crate::undo::offer(self, opencode_i18n::t!("rune.undo.sessionArchived"), crate::undo::Undoable::Archived { server: here, session: id.to_owned() });
        }
    }

    pub(crate) fn inbox_file(&mut self, info: SessionInfo) {
        if info.parent.is_some() { return; }
        let here = crate::servers::runtime::active(self).clone();
        self.hide_home_project_sessions(&here, std::slice::from_ref(&info.id));
        let filed = &mut self.sidebar_inbox.archives.entry(here).or_default().list;
        filed.retain(|a| a.id != info.id); filed.insert(0, info);
    }

    pub fn unarchive_session(&mut self, id: &str) {
        let was = self.session(id).or_else(|| self.inbox_archived().iter().find(|a| a.id == id)).and_then(|i| i.archived);
        self.unarchive_session_locally(id);
        let sent = self.write(opencode_kit::client::Write::Unarchive(id.to_owned()));
        if let Some(at) = was {
            self.archive_move_sent(id, super::moves::Was::Archived(at), sent, &mut Tx::default());
        }
    }

    pub(crate) fn unarchive_session_locally(&mut self, id: &str) {
        let here = crate::servers::runtime::active(self).clone();
        let filed = self.sidebar_inbox.archives.get_mut(&here).and_then(|a| a.list.iter().position(|a| a.id == id).map(|at| a.list.remove(at)));
        match self.sessions.iter_mut().find(|s| s.id == id) {
            Some(info) => info.archived = None,
            None => if let Some(info) = filed { self.sessions.insert(0, SessionInfo { archived: None, ..info }); },
        }
        self.invalidate_home_project_sessions(&here);
    }
}

#[derive(Default)]
pub struct SidebarInbox {
    pub asked: HashMap<String, i64>,
    pub height: f32,
    tick: i64,
    tick_wake: std::cell::Cell<TickWake>,
    pub(crate) archives: HashMap<ServerKey, Archive>,
    pub(crate) moves: super::moves::Moves,
    pub branches: Branches,
    pub(super) servers: Vec<(ServerKey, Vec<Row>)>,
    pub(crate) redraw: bool,
    settle: Settle,
    pub(crate) order: crate::inbox_order::Kept,
    enqueued: u64,
    pub(crate) focus_next: Option<(String, bool)>,
    pub(crate) shown: Option<(String, Vec<String>)>,
    pub(crate) focus: super::focus::FocusRescue,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum TickWake { #[default] Idle, Armed { due_ms: i64, due_clock: f64 } }

const SETTLE_TIMEOUT_MS: i64 = 10_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum RevealTimer { #[default] Unarmed, Armed { since: i64 } }

#[derive(Clone, Debug)]
enum Settle { Loading { timer: RevealTimer, heard: Heard }, Settled }
impl Default for Settle {
    fn default() -> Self { Self::Loading { timer: RevealTimer::Unarmed, heard: Heard::default() } }
}

enum SettleEvent<'a> { HeardSessions, HeardPending(&'a str), Sync { live: bool, working: &'a [String], now: i64 } }
enum SettleEffect { None, PendingAdded, WakeAfter(Duration), Settled }

impl Settle {
    fn step(&mut self, event: SettleEvent<'_>) -> SettleEffect {
        match (self, event) {
            (Self::Loading { heard, .. }, SettleEvent::HeardSessions) => { heard.sessions = true; SettleEffect::None }
            (Self::Loading { heard, .. }, SettleEvent::HeardPending(s)) => {
                if heard.read.insert(s.to_owned()) { SettleEffect::PendingAdded } else { SettleEffect::None }
            }
            (state @ Self::Loading { .. }, SettleEvent::Sync { live, working, now }) => {
                let Self::Loading { timer, heard } = state else { unreachable!() };
                let since = match *timer {
                    RevealTimer::Unarmed if !live => { *state = Self::Settled; return SettleEffect::Settled; }
                    RevealTimer::Unarmed => { *timer = RevealTimer::Armed { since: now }; now }
                    RevealTimer::Armed { since } => since,
                };
                if !(heard.sessions && working.iter().all(|id| heard.read.contains(id))) && now - since < SETTLE_TIMEOUT_MS {
                    return SettleEffect::WakeAfter(Duration::from_millis((since + SETTLE_TIMEOUT_MS - now).max(1) as u64));
                }
                *state = Self::Settled;
                SettleEffect::Settled
            }
            (Self::Settled, _) => SettleEffect::None,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Heard { sessions: bool, read: HashSet<String> }

type ArchivedSlot = Arc<Mutex<Option<Result<Vec<SessionInfo>, ()>>>>;

#[derive(Default)]
pub(crate) struct Archive {
    pub(crate) list: Vec<SessionInfo>,
    fetch: ArchivedFetch,
}

#[derive(Default)]
enum ArchivedFetch { #[default] Idle, Loading { failures: u32, started_ms: i64, landed: ArchivedSlot }, Retrying { failures: u32, due: f64 }, Loaded, Failed }
enum ArchivedEvent { Poll { now: f64, now_ms: i64 }, Landed { result: Result<Vec<SessionInfo>, ()>, now: f64 }, SpawnFailed, Reset }
enum ArchivedEffect { Spawn(ArchivedSlot), WakeAfter(Duration), Loaded { list: Vec<SessionInfo>, started_ms: i64 } }

impl ArchivedFetch {
    fn begin(&mut self, failures: u32, started_ms: i64) -> Option<ArchivedEffect> {
        let slot: ArchivedSlot = Arc::new(Mutex::new(None));
        *self = Self::Loading { failures, started_ms, landed: Arc::clone(&slot) };
        Some(ArchivedEffect::Spawn(slot))
    }

    fn step(&mut self, event: ArchivedEvent) -> Option<ArchivedEffect> {
        match (std::mem::take(self), event) {
            (Self::Idle, ArchivedEvent::Poll { now_ms, .. }) => self.begin(0, now_ms),
            (Self::Retrying { failures, due }, ArchivedEvent::Poll { now, now_ms }) if due <= now + 1e-9 => self.begin(failures, now_ms),
            (Self::Retrying { failures, due }, ArchivedEvent::Poll { now, .. }) => {
                *self = Self::Retrying { failures, due };
                Some(ArchivedEffect::WakeAfter(Duration::from_secs_f64((due - now).max(0.0))))
            }
            (Self::Loading { failures, started_ms, .. }, ArchivedEvent::Landed { result, now }) => match result {
                Ok(list) => { *self = Self::Loaded; Some(ArchivedEffect::Loaded { list, started_ms }) }
                Err(()) if failures >= BRANCH_RETRY_LIMIT => { *self = Self::Failed; None }
                Err(()) => {
                    let delay = (BRANCH_RETRY_DELAY * f64::from(1u32 << failures)).min(BRANCH_RETRY_MAX_DELAY);
                    *self = Self::Retrying { failures: failures + 1, due: now + delay };
                    Some(ArchivedEffect::WakeAfter(Duration::from_secs_f64(delay)))
                }
            },
            (Self::Loading { failures: 0, .. }, ArchivedEvent::SpawnFailed) | (_, ArchivedEvent::Reset) => { *self = Self::Idle; None }
            (Self::Loading { failures, .. }, ArchivedEvent::SpawnFailed) => { *self = Self::Retrying { failures, due: 0.0 }; None }
            (state, _) => { *self = state; None }
        }
    }
}

pub use super::branches::Branches;
use super::branches::{BRANCH_RETRY_DELAY, BRANCH_RETRY_LIMIT, BRANCH_RETRY_MAX_DELAY};

impl SidebarInbox {
    pub(crate) fn other_servers_hash(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        for (server, rows) in &self.servers {
            server.hash(h);
            rows.len().hash(h);
            for r in rows {
                (&r.session.id, &r.session.title, r.session.updated, r.session.archived, r.status, r.since).hash(h);
            }
        }
    }

    pub fn asked(&mut self, id: &str, at: i64) {
        self.asked.entry(id.to_owned()).or_insert(at);
    }

    pub fn loading(&self) -> bool { matches!(self.settle, Settle::Loading { .. }) }

    pub fn heard_sessions(&mut self) { self.settle.step(SettleEvent::HeardSessions); }

    pub fn settled(&self) -> bool { matches!(self.settle, Settle::Settled) }

    pub fn heard_pending(&mut self, session: &str) -> bool {
        matches!(self.settle.step(SettleEvent::HeardPending(session)), SettleEffect::PendingAdded)
    }

    fn settle(&mut self, live: bool, working: &[String], now: i64, tx: &mut Tx) -> bool {
        match self.settle.step(SettleEvent::Sync { live, working, now }) {
            SettleEffect::WakeAfter(after) => { tx.wake_after(after); false }
            SettleEffect::Settled => true,
            SettleEffect::None | SettleEffect::PendingAdded => false,
        }
    }
}

pub fn settle_now(s: &mut App, tx: &mut Tx) -> bool {
    if s.sidebar_inbox.settled() { return false; }
    let live = s.live();
    let working = s.inbox_request_ids();
    s.sidebar_inbox.settle(live, &working, *s.now_ms, tx)
}

pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    if s.sidebar_inbox.asked.keys().any(|id| !s.requests.iter().any(|(_, r)| r == id)) {
        s.sidebar_inbox.asked.retain(|id, _| s.requests.iter().any(|(_, r)| r == id));
    }
    let draft_dir = matches!(*s.route, crate::Route::Draft(_)).then(|| s.draft_dir().to_owned());
    let hs = s.kernel.slots.get(&crate::home_search::HOME_SEARCH);
    let hovered = (s.route == crate::Route::Home)
        .then(|| hs.hovered.as_deref().and_then(|id| s.session(id).or_else(|| hs.loaded.iter().find(|x| x.id == id))))
        .flatten()
        .map(|i| i.directory.clone());
    let revealed: Vec<String> = if s.route == crate::Route::Home && hs.alt_held {
        s.home_sessions(None).iter().map(|i| i.directory.clone()).collect()
    } else {
        Vec::new()
    };
    if s.tab_layout() != TabLayout::Inbox {
        rune::Tracked::untracked(&s.sidebar_inbox).tick_wake.set(TickWake::Idle);
        let archived = needs_archived(s) && load_archived(s, now, tx);
        if draft_dir.is_none() && hovered.is_none() && revealed.is_empty() { return archived; }
        let server = crate::servers::runtime::active(s).clone();
        s.sidebar_inbox.branches.enqueue_draft(&server, draft_dir);
        s.sidebar_inbox.branches.observe(&server, hovered.into_iter().chain(revealed));
        let waker = (*s.waker).clone();
        return archived | s.sidebar_inbox.branches.poll(&server, &s.source, waker.as_ref(), now, tx);
    }
    if s.sidebar_inbox.focus_next.is_some()
        && let Some((key, ring)) = s.sidebar_inbox.focus_next.take()
    {
        tx.focus(key, ring);
    }
    let mut changed = super::cutoff::reconcile_app(s) | settle_now(s, tx);
    if s.sidebar_inbox.redraw {
        s.sidebar_inbox.redraw = false;
        changed = true;
    }
    changed |= load_archived(s, now, tx);
    s.record_inbox_shown();
    let order = s.inbox_order();
    let working = order.rows.iter().any(|r| r.working);
    let dirs: Vec<String> = if s.sidebar_inbox.enqueued != order.generation {
        s.sidebar_inbox.enqueued = order.generation;
        order.rows.iter().map(|r| r.directory.clone()).collect()
    } else {
        Vec::new()
    };
    let step = if working { 1000 } else { 60_000 };
    let tick = s.now_ms.div_euclid(step);
    if s.sidebar_inbox.tick != tick {
        s.sidebar_inbox.tick = tick;
        changed = true;
    }
    let next_due_ms = (tick + 1) * step;
    let wake_cell = &rune::Tracked::untracked(&s.sidebar_inbox).tick_wake;
    if !matches!(wake_cell.get(), TickWake::Armed { due_ms, due_clock } if due_clock > now + 1e-6 && due_ms <= next_due_ms) {
        let wait_ms = (next_due_ms - *s.now_ms).max(1) as u64;
        wake_cell.set(TickWake::Armed { due_ms: next_due_ms, due_clock: now + wait_ms as f64 / 1000.0 });
        tx.wake_after(Duration::from_millis(wait_ms));
    }
    let server = crate::servers::runtime::active(s).clone();
    s.sidebar_inbox.branches.enqueue_draft(&server, draft_dir);
    s.sidebar_inbox.branches.observe(&server, dirs.into_iter().chain(hovered).chain(revealed));
    let waker = (*s.waker).clone();
    changed |= s.sidebar_inbox.branches.poll(&server, &s.source, waker.as_ref(), now, tx);
    changed
}

fn load_archived(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let here = crate::servers::runtime::active(s).clone();
    let fetch = s.sidebar_inbox.archives.get(&here).map(|a| &a.fetch);
    let landed = match fetch {
        Some(ArchivedFetch::Loading { landed, .. }) => landed.lock().unwrap_or_else(|e| e.into_inner()).take(),
        _ => None,
    };
    let resting = !matches!(fetch, None | Some(ArchivedFetch::Idle | ArchivedFetch::Retrying { .. }));
    if let Some(result) = landed {
        let archive = s.sidebar_inbox.archives.entry(here).or_default();
        return match archive.fetch.step(ArchivedEvent::Landed { result, now }) {
            Some(ArchivedEffect::Loaded { list, started_ms }) => {
                let mut next: Vec<SessionInfo> = archive.list.drain(..).filter(|a| a.archived.is_some_and(|t| t >= started_ms) && !list.iter().any(|r| r.id == a.id)).collect();
                next.extend(list);
                archive.list = next;
                true
            }
            Some(ArchivedEffect::WakeAfter(after)) => { tx.wake_after(after); false }
            _ => false,
        };
    }
    if resting { return false; }
    let Source::Live { server, .. } = &*s.source else { return false };
    let (server, wake, now_ms) = (server.clone(), (*s.waker).clone(), *s.now_ms);
    let archive = s.sidebar_inbox.archives.entry(here).or_default();
    match archive.fetch.step(ArchivedEvent::Poll { now, now_ms }) {
        Some(ArchivedEffect::Spawn(slot)) => {
            if rune::task::spawn("inbox-archived", move || {
                let result = server.get("/api/session?parentID=null&archived=true&order=desc&limit=50").map(|v| opencode_kit::model::parse_sessions(&v)).map_err(|_| ());
                *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
                if let Some(w) = wake { w(); }
            }).is_err() { archive.fetch.step(ArchivedEvent::SpawnFailed); }
        }
        Some(ArchivedEffect::WakeAfter(after)) => tx.wake_after(after),
        _ => {}
    }
    false
}

fn needs_archived(s: &App) -> bool { s.tab_layout() == TabLayout::Inbox || (s.settings.new_navigation_enabled() && s.settings.new_navigation.archived) }
pub(crate) fn reset_archived(s: &mut App) {
    let here = crate::servers::runtime::active(s).clone();
    if let Some(a) = s.sidebar_inbox.archives.get_mut(&here) { a.fetch.step(ArchivedEvent::Reset); }
}
pub fn snap(s: &mut App) {
    if s.tab_layout() != TabLayout::Inbox { return; }
    let key = crate::servers::runtime::active(s).clone();
    let mut rows: Vec<Row> = s
        .sessions
        .iter()
        .filter(|i| i.parent.is_none())
        .chain(s.inbox_archived().iter().filter(|a| s.session(&a.id).is_none()))
        .map(|i| {
            let (status, since) = s.inbox_status(i);
            let project = s.project_for_session(i).or_else(|| s.project_at(&i.directory)).cloned();
            let session = SessionInfo { updated: s.recent_page.active_ms(i), ..i.clone() };
            Row { session, status, since, project, worktree: in_worktree(s, i), branch: None }
        })
        .collect();
    s.sidebar_inbox.branches.observe(&key, rows.iter().map(|r| r.session.directory.clone()));
    for r in &mut rows {
        r.branch = s.sidebar_inbox.branches.get(&key, &r.session.directory).map(str::to_owned);
    }
    let face = |r: &Row| (r.session.id.clone(), r.session.title.clone(), r.session.updated, r.session.archived, r.status, r.since, r.branch.clone(), r.project.as_ref().map(|p| p.id.clone()), r.worktree);
    let inbox = &mut *s.sidebar_inbox;
    match inbox.servers.iter_mut().find(|(k, _)| *k == key) {
        Some((_, list)) => {
            if list.iter().map(face).ne(rows.iter().map(face)) {
                inbox.redraw = true;
            }
            *list = rows;
        }
        None => {
            inbox.redraw = true;
            inbox.servers.push((key, rows));
        }
    }
    let order: Vec<ServerKey> = crate::servers::runtime::listed().into_iter().map(|l| l.key).collect();
    s.sidebar_inbox.servers.retain(|(k, _)| order.contains(k));
    s.sidebar_inbox.servers.sort_by_key(|(k, _)| order.iter().position(|o| o == k));
}

pub fn poll_branches(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let archived = needs_archived(s) && load_archived(s, now, tx);
    if archived { snap(s); }
    if s.tab_layout() != TabLayout::Inbox { return archived; }
    let server = crate::servers::runtime::active(s).clone();
    let waker = (*s.waker).clone();
    archived | s.sidebar_inbox.branches.poll(&server, &s.source, waker.as_ref(), now, tx)
}

pub fn age(status: InboxStatus, since: Option<i64>, now_ms: i64) -> Option<String> {
    let seconds = ((now_ms - since?) / 1000).max(0);
    Some(match seconds {
        s if s < 60 && status == InboxStatus::Working => opencode_i18n::plural!("sidebar.inbox.elapsed.seconds", s),
        s if s < 60 => opencode_i18n::t!("sidebar.inbox.time.now").into(),
        s if s < 3600 => opencode_i18n::plural!("sidebar.inbox.elapsed.minutes", s / 60),
        s if s < 86_400 => opencode_i18n::plural!("sidebar.inbox.elapsed.hours", s / 3600),
        s => opencode_i18n::plural!("sidebar.inbox.elapsed.days", s / 86_400),
    })
}

pub fn in_worktree(s: &App, info: &SessionInfo) -> bool {
    let root = s.project_for_session(info).map(|p| p.directory.as_str());
    root.is_some_and(|root| !same_path(root, &info.directory))
}

fn same_path(a: &str, b: &str) -> bool {
    let norm = |p: &str| p.trim_end_matches(['/', '\\']).replace('\\', "/").to_lowercase();
    norm(a) == norm(b)
}

fn scene(s: &mut App) {
    *s.layout = crate::layout_state::Shell::at_rest(TabLayout::Inbox);
    s.settings.tab_layout = TabLayout::Inbox;
    let now = *s.now_ms;
    s.requests.insert(("ses_fx0003aaaaaaaaaaaaaaaaaa".into(), "que_fx0001".into()));
    for (id, busy) in [("ses_fx0006aaaaaaaaaaaaaaaaaa", 95_000), ("ses_fx0018aaaaaaaaaaaaaaaaaa", 12_000)] {
        if let Some(info) = s.sessions.iter_mut().find(|i| i.id == id) {
            info.busy = Some(now - busy);
        }
    }
    if let Some(info) = s.sessions.iter_mut().find(|i| i.id == "ses_fx0007aaaaaaaaaaaaaaaaaa") {
        info.outcome = Some("failed".into());
    }
}

rune_register::register!(crate::scenes::SCENE_LIST: crate::scenes::Scene = [("layout-inbox", scene)]);