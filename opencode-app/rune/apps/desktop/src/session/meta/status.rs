
use std::collections::HashMap;
use std::time::Duration;

use opencode_kit::client::Request;
use opencode_kit::model::{Pending, SessionInfo};
use rune::Tx;

use crate::layout_state::TabLayout;
use crate::{App, Route, Source};

const TAB_DELAY: f64 = 0.3;
const TAB_STEP: f64 = 0.05;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub attention: bool,
    pub busy: bool,
    pub unread: bool,
}

const RETRY_BASE: f64 = 1.0;
const RETRY_MAX: f64 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum SessionRead {
    Scheduled { at: f64 },
    InFlight { epoch: u64, attempts: u32 },
    Retry { at: f64, attempts: u32 },
    Read,
}

type ReadKey = (String, Option<String>);

fn read_key(session: &str, directory: Option<&str>) -> ReadKey {
    let dir = (session == "global")
        .then(|| directory.filter(|d| !d.is_empty()).map(str::to_owned))
        .flatten();
    (session.to_owned(), dir)
}

enum ReadEvent {
    ReadNow { session: String, directory: Option<String> },
    Reread { session: String, directory: Option<String> },
    SyncTabs { tabs: Vec<(usize, String)>, now: f64 },
    Settled { session: String, directory: Option<String>, epoch: u64, failed: bool, now: f64 },
    Reset,
}

enum ReadEffect {
    Fetch { session: String, directory: Option<String>, epoch: u64 },
    WakeAfter(Duration),
}

#[derive(Default)]
pub struct RequestReads {
    sessions: HashMap<ReadKey, SessionRead>,
    epoch: u64,
    reset_epoch: u64,
    sse_seen: HashMap<String, u64>,
}

impl RequestReads {
    fn next_epoch(&mut self) -> u64 {
        self.epoch += 1;
        self.epoch
    }

    fn is_key_read_or_active(&self, key: &ReadKey) -> bool {
        matches!(self.sessions.get(key), Some(SessionRead::Read | SessionRead::InFlight { .. } | SessionRead::Retry { .. }))
    }

    fn is_read_or_active(&self, id: &str) -> bool {
        self.is_key_read_or_active(&(id.to_owned(), None))
    }

    fn is_global_read_or_active(&self, directory: Option<&str>) -> bool {
        self.is_key_read_or_active(&read_key("global", directory))
    }

    fn has_timers(&self) -> bool {
        self.sessions.values().any(|s| matches!(s, SessionRead::Scheduled { .. } | SessionRead::Retry { .. }))
    }

    pub(crate) fn note_sse(&mut self, request_id: &str) {
        let ep = self.next_epoch();
        self.sse_seen.insert(request_id.to_owned(), ep);
    }

    pub(crate) fn forget_sse(&mut self, request_id: &str) {
        self.sse_seen.remove(request_id);
    }

    pub(crate) fn arrived_after(&self, request_id: &str, fetch_epoch: u64) -> bool {
        self.sse_seen.get(request_id).is_some_and(|&ep| ep > fetch_epoch)
    }

    pub(crate) fn is_stale(&self, session: &str, directory: Option<&str>, epoch: u64) -> bool {
        if epoch <= self.reset_epoch {
            return true;
        }
        let key = read_key(session, directory);
        matches!(self.sessions.get(&key), Some(SessionRead::InFlight { epoch: cur, .. }) if *cur > epoch)
    }

    fn step(&mut self, event: ReadEvent) -> Vec<ReadEffect> {
        match event {
            ReadEvent::ReadNow { session, directory } => {
                let key = read_key(&session, directory.as_deref());
                let attempts = match self.sessions.get(&key) {
                    Some(SessionRead::Read | SessionRead::InFlight { .. }) => return Vec::new(),
                    Some(SessionRead::Retry { attempts, .. }) => *attempts,
                    Some(SessionRead::Scheduled { .. }) | None => 0,
                };
                let epoch = self.next_epoch();
                let (session, directory) = key.clone();
                self.sessions.insert(key, SessionRead::InFlight { epoch, attempts });
                vec![ReadEffect::Fetch { session, directory, epoch }]
            }
            ReadEvent::Reread { session, directory } => {
                let key = read_key(&session, directory.as_deref());
                let attempts = match self.sessions.get(&key) {
                    Some(SessionRead::Retry { attempts, .. }) => *attempts,
                    _ => 0,
                };
                let epoch = self.next_epoch();
                let (session, directory) = key.clone();
                self.sessions.insert(key, SessionRead::InFlight { epoch, attempts });
                vec![ReadEffect::Fetch { session, directory, epoch }]
            }
            ReadEvent::SyncTabs { tabs, now } => {
                self.sessions.retain(|(id, dir), state| {
                    !matches!(state, SessionRead::Scheduled { .. })
                        || (dir.is_none() && tabs.iter().any(|(_, t)| t == id))
                });
                for (index, id) in tabs {
                    self.sessions
                        .entry((id, None))
                        .or_insert(SessionRead::Scheduled { at: now + TAB_DELAY + TAB_STEP * index as f64 });
                }
                let mut effects = Vec::new();
                let mut next: Option<f64> = None;
                let mut due: Vec<(ReadKey, u32)> = Vec::new();
                for (key, state) in &self.sessions {
                    match *state {
                        SessionRead::Scheduled { at } if at <= now + 1e-9 => due.push((key.clone(), 0)),
                        SessionRead::Retry { at, attempts } if at <= now + 1e-9 => due.push((key.clone(), attempts)),
                        SessionRead::Scheduled { at } | SessionRead::Retry { at, .. } => {
                            next = Some(next.map_or(at, |m| m.min(at)));
                        }
                        SessionRead::InFlight { .. } | SessionRead::Read => {}
                    }
                }
                for (key, attempts) in due {
                    let epoch = self.next_epoch();
                    let (session, directory) = key.clone();
                    self.sessions.insert(key, SessionRead::InFlight { epoch, attempts });
                    effects.push(ReadEffect::Fetch { session, directory, epoch });
                }
                if let Some(at) = next {
                    effects.push(ReadEffect::WakeAfter(Duration::from_secs_f64((at - now).max(0.01))));
                }
                effects
            }
            ReadEvent::Settled { session, directory, epoch, failed, now } => {
                if self.is_stale(&session, directory.as_deref(), epoch) {
                    return Vec::new();
                }
                let key = read_key(&session, directory.as_deref());
                let attempts = match self.sessions.get(&key) {
                    Some(SessionRead::InFlight { epoch: cur, attempts }) if *cur == epoch => *attempts,
                    Some(SessionRead::InFlight { .. }) => return Vec::new(),
                    _ => 0,
                };
                if !failed {
                    self.sessions.insert(key, SessionRead::Read);
                    return Vec::new();
                }
                let next_attempts = attempts.saturating_add(1);
                let delay = (RETRY_BASE * f64::from(1u32 << next_attempts.saturating_sub(1).min(5))).min(RETRY_MAX);
                self.sessions.insert(key, SessionRead::Retry { at: now + delay, attempts: next_attempts });
                vec![ReadEffect::WakeAfter(Duration::from_secs_f64(delay))]
            }
            ReadEvent::Reset => {
                self.sessions.clear();
                self.reset_epoch = self.next_epoch();
                Vec::new()
            }
        }
    }
}

fn apply_effects(s: &mut App, effects: Vec<ReadEffect>, mut tx: Option<&mut Tx>) {
    for effect in effects {
        match effect {
            ReadEffect::Fetch { session, directory, epoch } => {
                if let Source::Live { requests: Some(r), .. } = &*s.source {
                    r.send(Request::Pending { session, directory, epoch }).ok();
                }
            }
            ReadEffect::WakeAfter(delay) => {
                if let Some(tx) = tx.as_deref_mut() {
                    tx.wake_after(delay);
                }
            }
        }
    }
}

impl App {
    pub fn marks(&self, id: &str) -> Marks {
        let (permission, form) = self.family_requests(id);
        let attention = permission.is_some() || form.is_some();
        Marks {
            attention,
            busy: !attention && self.family_busy(id),
            unread: attention || self.session(id).is_some_and(SessionInfo::unread) || crate::session_menu::unread::manual(self, crate::servers::runtime::active(self), id),
        }
    }

    pub fn family_busy(&self, root: &str) -> bool {
        self.has_live_family(root)
            || self.inboxes.iter().any(|(id, inbox)| (!inbox.items.is_empty() || inbox.compaction.is_some()) && self.root_of(id) == root)
            || self.pending.iter().any(|p| matches!(p, Pending::Permission { .. }) && self.root_of(p.session()) == root)
    }

    pub(crate) fn has_live_family(&self, root: &str) -> bool {
        self.running.iter().any(|id| self.root_of(id) == root)
    }

    pub(crate) fn has_running_child(&self, session_id: &str) -> bool {
        self.running
            .iter()
            .any(|c| c != session_id && self.session(c).and_then(|s| s.parent.as_deref()) == Some(session_id))
    }

    pub fn family_requests(&self, root: &str) -> (Option<&str>, Option<&str>) {
        let mut found: (Option<&str>, Option<&str>) = (None, None);
        let asked = |id: &str| self.sidebar_inbox.asked.get(id).copied().unwrap_or(i64::MAX);
        for (session, id) in &self.requests {
            if self.root_of(session) != root {
                continue;
            }
            let (form, required) = match self.pending.iter().find(|p| p.id() == id) {
                Some(Pending::Form { .. }) => (true, false),
                Some(Pending::Permission { required, .. }) => (false, *required),
                None => (!id.starts_with("per"), false),
            };
            if !form && (self.kernel.slots.get(&crate::permission::PERMISSION_SENT).busy(id) || (self.auto_accepts(session) && !required)) {
                continue;
            }
            let slot = if form { &mut found.1 } else { &mut found.0 };
            if slot.is_none_or(|have| (asked(id), id.as_str()) < (asked(have), have)) {
                *slot = Some(id.as_str());
            }
        }
        found
    }

    fn request_candidates(&self) -> impl Iterator<Item = &str> {
        self.running
            .iter()
            .map(String::as_str)
            .chain(self.requests.iter().map(|(s, _)| s.as_str()))
            .chain(self.pending.iter().map(Pending::session))
    }

    pub(crate) fn family_request_ids(&self, ancestor: &str, include_ancestor: bool) -> Vec<String> {
        let mut ids: Vec<String> = self
            .request_candidates()
            .filter(|sid| *sid != ancestor && self.descends(sid, ancestor))
            .map(str::to_owned)
            .collect();
        if include_ancestor || self.request_candidates().any(|sid| sid == ancestor) {
            ids.push(ancestor.to_owned());
        }
        ids.sort();
        ids.dedup();
        ids
    }

    pub(crate) fn inbox_request_ids(&self) -> Vec<String> {
        let mut ids = Vec::new();
        for root in self.sessions.iter().filter(|i| i.parent.is_none()) {
            let live = self.has_live_family(&root.id);
            let mut family: Vec<String> = self
                .request_candidates()
                .filter(|sid| self.root_of(sid) == root.id)
                .map(str::to_owned)
                .collect();
            if live || !family.is_empty() {
                ids.push(root.id.clone());
                ids.append(&mut family);
            }
        }
        ids.sort();
        ids.dedup();
        ids
    }

    pub(crate) fn read_requests(&mut self, id: &str) {
        if id == "global" {
            self.read_global_forms(None);
            return;
        }
        if !matches!(&*self.source, Source::Live { requests: Some(_), .. }) || self.request_reads.is_read_or_active(id) {
            return;
        }
        let effects = self.request_reads.step(ReadEvent::ReadNow { session: id.to_owned(), directory: None });
        apply_effects(self, effects, None);
    }

    pub(crate) fn read_global_forms(&mut self, directory: Option<&str>) {
        let dir = directory.filter(|d| !d.is_empty());
        if !matches!(&*self.source, Source::Live { requests: Some(_), .. })
            || self.request_reads.is_global_read_or_active(dir)
        {
            return;
        }
        let effects = self.request_reads.step(ReadEvent::ReadNow {
            session: "global".to_owned(),
            directory: dir.map(str::to_owned),
        });
        apply_effects(self, effects, None);
    }

    pub(crate) fn reread_requests(&mut self, id: &str) {
        if !matches!(&*self.source, Source::Live { requests: Some(_), .. }) {
            return;
        }
        let effects = self.request_reads.step(ReadEvent::Reread { session: id.to_owned(), directory: None });
        apply_effects(self, effects, None);
    }

    pub(crate) fn settle_pending(&mut self, session: &str, directory: Option<&str>, epoch: u64, failed: bool, tx: &mut Tx) {
        let now = *self.clock;
        let effects = self.request_reads.step(ReadEvent::Settled {
            session: session.to_owned(),
            directory: directory.filter(|d| !d.is_empty()).map(str::to_owned),
            epoch,
            failed,
            now,
        });
        apply_effects(self, effects, Some(tx));
    }

    pub(crate) fn read_open_requests(&mut self, id: &str) {
        let root = self.root_of(id).to_owned();
        let mut ids = self.family_request_ids(&root, true);
        if id != root && !ids.iter().any(|s| s == id) {
            ids.push(id.to_owned());
        }
        for sid in ids {
            self.read_requests(&sid);
        }
    }

    pub(crate) fn forget_request_reads(&mut self) {
        let _ = self.request_reads.step(ReadEvent::Reset);
    }
}

pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    if !matches!(*s.source, Source::Live { requests: Some(_), .. }) {
        return false;
    }
    let active_open = match &*s.route {
        Route::Session { id, server }
            if server == crate::servers::runtime::active(s) && !s.queue.starts.has(id) =>
        {
            Some(id.clone())
        }
        _ => None,
    };
    if let Some(open_id) = active_open.as_deref() {
        s.read_open_requests(open_id);
        if let Some(dir) = s.session(open_id).map(|i| i.directory.clone()).filter(|d| !d.is_empty()) {
            s.read_global_forms(Some(&dir));
        }
    }
    let layout = s.tab_layout();
    let shown = match &*s.route {
        Route::Session { id, server } if server == crate::servers::runtime::active(s) => Some(s.root_of(id).to_owned()),
        _ => None,
    };
    let tabs: Vec<(usize, String)> = if layout == TabLayout::Inbox {
        Vec::new()
    } else {
        s.tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.is_draft() && t.server == *crate::servers::runtime::active(s) && shown.as_deref() != Some(t.id.as_str()))
            .flat_map(|(i, t)| {
                s.family_request_ids(&t.id, false)
                    .into_iter()
                    .filter(|sid| !s.request_reads.is_read_or_active(sid))
                    .map(move |sid| (i, sid))
            })
            .collect()
    };
    if !tabs.is_empty() || s.request_reads.has_timers() {
        let effects = s.request_reads.step(ReadEvent::SyncTabs { tabs, now });
        apply_effects(s, effects, Some(tx));
    }
    if layout == TabLayout::Inbox || s.settings_open() {
        for id in s.inbox_request_ids() {
            if !s.request_reads.is_read_or_active(&id) {
                s.read_requests(&id);
            }
        }
    }
    false
}