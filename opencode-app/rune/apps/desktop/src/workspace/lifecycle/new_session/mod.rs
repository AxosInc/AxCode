use std::collections::{HashMap, HashSet};

use crate::pickers::PickerHost as _;
use opencode_kit::client::{Prompt, Request, Write};
use opencode_kit::model::{Message, SessionInfo};
use rune::Tx;
use rune::machine::{Attempt, Seq};

use crate::send_failed::{Phase, Sent};
use crate::{App, Route, Source};

const WORKTREE_SECS: f64 = 11.0 * 60.0;
const MCP_SECS: f64 = 2.0 * 60.0;
const SESSION_SECS: f64 = 2.0 * 60.0;
const CANCELLED_CAP: usize = 64;

#[derive(Clone)]
struct Held {
    id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reconcile {
    Idle,
    Probing,
}

#[derive(Clone)]
enum Start {
    Worktree { attempt: Attempt, draft: Option<String>, project_directory: String, held: Held, due: f64 },
    Mcp { attempt: Attempt, draft: Option<String>, held: Held, directory: String, created: bool, waiting: Vec<Attempt>, failed: bool, due: f64 },
    Creating { directory: String, draft: Option<String>, created: bool, held: Option<Held>, reconcile: Reconcile, due: f64 },
}

pub(crate) enum Place {
    Existing(String),
    New { project: String, from: String, branch: Option<String> },
}

enum Event {
    Begin { place: Place, draft: Option<String>, held: Held, toggling: Vec<Attempt>, now: f64 },
    WorktreeMade { attempt: Attempt, result: Result<String, String>, now: f64 },
    McpSettled { directory: String, toggle: Attempt, ok: bool, now: f64 },
    Created,
    Failed,
    Cancel,
    Probe { force: bool },
    Missing { has_pending_write: bool },
    Tick { now: f64 },
}

#[derive(Debug, PartialEq)]
enum Why {
    Quiet,
    Failed { title: &'static str, message: String },
    TimedOut { title: &'static str },
}

enum Effect {
    CreateWorktree { attempt: Attempt, project: String, from: String, branch: Option<String> },
    Create { directory: String, held: Held },
    Lookup,
    Promote,
    Rollback { directory: String, draft: Option<String>, held: Option<Held>, worktree: bool, why: Why },
}

#[derive(Default)]
pub struct Starts {
    starts: HashMap<String, Start>,
    cancelled: HashSet<String>,
    seq: Seq,
}

impl Starts {
    pub fn has(&self, session: &str) -> bool {
        self.starts.contains_key(session)
    }

    pub fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }

    pub fn is_cancelled(&self, session: &str) -> bool {
        self.cancelled.contains(session)
    }

    pub fn take_cancelled(&mut self, session: &str) -> bool {
        self.cancelled.remove(session)
    }

    fn note_cancelled(&mut self, session: &str) {
        if self.cancelled.len() >= CANCELLED_CAP {
            self.cancelled.clear();
        }
        self.cancelled.insert(session.to_owned());
    }

    pub fn status(&self, session: &str) -> Option<&'static str> {
        match self.starts.get(session)? {
            Start::Worktree { .. } => Some(opencode_i18n::t!("session.new.worktree.creating")),
            Start::Mcp { .. } | Start::Creating { .. } => Some(opencode_i18n::t!("session.new.starting")),
        }
    }

    pub fn directory(&self, session: &str) -> Option<&str> {
        match self.starts.get(session)? {
            Start::Worktree { project_directory, .. } => Some(project_directory.as_str()),
            Start::Mcp { directory, .. } | Start::Creating { directory, .. } => Some(directory.as_str()),
        }
    }

    fn due(&self) -> Option<f64> {
        self.starts
            .values()
            .map(|s| match s {
                Start::Worktree { due, .. } | Start::Mcp { due, .. } | Start::Creating { due, .. } => *due,
            })
            .reduce(f64::min)
    }

    fn step(&mut self, session: &str, event: Event) -> Vec<Effect> {
        match (self.starts.remove(session), event) {
            (None, Event::Begin { place: Place::New { project, from, branch }, draft, held, now, .. }) => {
                self.cancelled.remove(session);
                let attempt = self.seq.next();
                self.starts.insert(session.to_owned(), Start::Worktree { attempt, draft, project_directory: from.clone(), held, due: now + WORKTREE_SECS });
                vec![Effect::CreateWorktree { attempt, project, from, branch }]
            }
            (None, Event::Begin { place: Place::Existing(directory), draft, held, toggling, now }) => {
                self.cancelled.remove(session);
                let attempt = self.seq.next();
                self.prepare(session, attempt, draft, held, directory, false, toggling, now)
            }
            (Some(Start::Worktree { attempt, draft, held, .. }), Event::WorktreeMade { attempt: a, result, now }) if a == attempt => match result {
                Ok(directory) => self.prepare(session, attempt, draft, held, directory, true, Vec::new(), now),
                Err(message) => {
                    let why = Why::Failed { title: opencode_i18n::t!("prompt.toast.worktreeCreateFailed.title"), message };
                    vec![Effect::Rollback { directory: String::new(), draft, held: Some(held), worktree: false, why }]
                }
            },
            (Some(Start::Mcp { attempt, draft, held, directory, created, mut waiting, failed, due }), Event::McpSettled { directory: d, toggle, ok, now }) if d == directory => {
                let ours = waiting.contains(&toggle);
                waiting.retain(|t| *t != toggle);
                let failed = failed || (ours && !ok);
                if !waiting.is_empty() {
                    self.starts.insert(session.to_owned(), Start::Mcp { attempt, draft, held, directory, created, waiting, failed, due });
                    return Vec::new();
                }
                if failed {
                    return vec![Effect::Rollback { directory, draft, held: Some(held), worktree: created, why: Why::Quiet }];
                }
                self.create(session, draft, held, directory, created, now)
            }
            (Some(Start::Creating { .. }), Event::Created) => vec![Effect::Promote],
            (Some(Start::Creating { directory, draft, created, held, .. }), Event::Failed) => {
                vec![Effect::Rollback { directory, draft, held, worktree: created, why: Why::Quiet }]
            }
            (Some(start), Event::Cancel) => {
                self.note_cancelled(session);
                match start {
                    Start::Worktree { draft, held, .. } => {
                        vec![Effect::Rollback { directory: String::new(), draft, held: Some(held), worktree: false, why: Why::Quiet }]
                    }
                    Start::Mcp { draft, held, directory, created, .. } => {
                        vec![Effect::Rollback { directory, draft, held: Some(held), worktree: created, why: Why::Quiet }]
                    }
                    Start::Creating { directory, draft, created, held, .. } => {
                        vec![Effect::Rollback { directory, draft, held, worktree: created, why: Why::Quiet }]
                    }
                }
            }
            (Some(Start::Creating { directory, draft, created, held, reconcile, due }), Event::Probe { force }) => {
                let should = force || reconcile == Reconcile::Idle;
                let next = if should { Reconcile::Probing } else { reconcile };
                self.starts.insert(session.to_owned(), Start::Creating { directory, draft, created, held, reconcile: next, due });
                if should { vec![Effect::Lookup] } else { Vec::new() }
            }
            (Some(Start::Creating { directory, draft, created, held, reconcile: _, due }), Event::Missing { has_pending_write }) => {
                if has_pending_write {
                    self.starts.insert(session.to_owned(), Start::Creating { directory, draft, created, held, reconcile: Reconcile::Idle, due });
                    Vec::new()
                } else {
                    self.note_cancelled(session);
                    let why = Why::Failed { title: FAILED, message: String::new() };
                    vec![Effect::Rollback { directory, draft, held, worktree: created, why }]
                }
            }
            (Some(Start::Worktree { draft, held, due, .. }), Event::Tick { now }) if now + 1e-9 >= due => {
                let why = Why::TimedOut { title: opencode_i18n::t!("prompt.toast.worktreeCreateFailed.title") };
                vec![Effect::Rollback { directory: String::new(), draft, held: Some(held), worktree: false, why }]
            }
            (Some(Start::Mcp { draft, held, directory, created, due, .. }), Event::Tick { now }) if now + 1e-9 >= due => {
                let why = Why::TimedOut { title: opencode_i18n::t!("session.summary.mcp.prepareFailed") };
                vec![Effect::Rollback { directory, draft, held: Some(held), worktree: created, why }]
            }
            (Some(Start::Creating { directory, draft, created, held, due, .. }), Event::Tick { now }) if now + 1e-9 >= due => {
                self.note_cancelled(session);
                let why = Why::TimedOut { title: FAILED };
                vec![Effect::Rollback { directory, draft, held, worktree: created, why }]
            }
            (Some(start), _) => {
                self.starts.insert(session.to_owned(), start);
                Vec::new()
            }
            (None, _) => Vec::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare(&mut self, session: &str, attempt: Attempt, draft: Option<String>, held: Held, directory: String, created: bool, toggling: Vec<Attempt>, now: f64) -> Vec<Effect> {
        if toggling.is_empty() {
            return self.create(session, draft, held, directory, created, now);
        }
        self.starts.insert(session.to_owned(), Start::Mcp { attempt, draft, held, directory, created, waiting: toggling, failed: false, due: now + MCP_SECS });
        Vec::new()
    }

    fn create(&mut self, session: &str, draft: Option<String>, held: Held, directory: String, created: bool, now: f64) -> Vec<Effect> {
        self.starts.insert(
            session.to_owned(),
            Start::Creating { directory: directory.clone(), draft, created, held: Some(held.clone()), reconcile: Reconcile::Idle, due: now + SESSION_SECS },
        );
        vec![Effect::Create { directory, held }]
    }
}

pub const FAILED: &str = "Couldn't start the session";

impl App {
    fn show_start(&mut self, id: &str, directory: &str, tx: &mut Tx) -> Option<String> {
        let selection = self.selection();
        let from = self.picker_scope();
        self.composer_ext.pickers.promote_draft(&from, id);
        crate::pickers::saved::save(self, &from);
        crate::pickers::saved::save(self, id);
        let mut info = SessionInfo {
            created: *self.now_ms,
            updated: *self.now_ms,
            id: id.into(),
            directory: directory.to_owned(),
            agent: selection.agent,
            model: selection.model,
            ..Default::default()
        };
        info.project = self.project_for_session(&info).map(|p| p.id.clone()).unwrap_or_default();
        self.sessions.insert(0, info);
        let draft = self.promote_draft(id, directory);
        self.open_now(id, tx);
        draft
    }

    pub(crate) fn start(&mut self, id: &str, tx: &mut Tx) {
        let directory = self.draft_dir().to_owned();
        let draft = self.show_start(id, &directory, tx);
        if self.live() {
            let held = self.unsent.latest_for_session(id).map(|pid| Held { id: pid.to_owned() });
            let due = *self.clock + SESSION_SECS;
            self.queue.starts.cancelled.remove(id);
            self.queue.starts.starts.insert(id.to_owned(), Start::Creating { directory, draft, created: false, held, reconcile: Reconcile::Idle, due });
        }
    }

    pub(crate) fn begin_start(&mut self, id: &str, sent: Sent, prompt: Prompt, tx: &mut Tx) -> bool {
        let place = self.start_place();
        let directory = match &place {
            Place::Existing(d) => d.clone(),
            Place::New { from, .. } => from.clone(),
        };
        let toggling = match &place {
            Place::Existing(d) => self.mcp_toggling_in(d),
            Place::New { .. } => Vec::new(),
        };
        let held = Held { id: sent.id.clone() };
        if !matches!(place, Place::New { .. }) && toggling.is_empty() {
            if !self.enqueue_prompt(sent, Write::StartAs { session: id.to_owned(), directory: directory.clone(), prompt }) {
                return false;
            }
            let draft = self.show_start(id, &directory, tx);
            let due = *self.clock + SESSION_SECS;
            self.queue.starts.cancelled.remove(id);
            self.queue.starts.starts.insert(id.to_owned(), Start::Creating { directory, draft, created: false, held: Some(held), reconcile: Reconcile::Idle, due });
            return true;
        }
        let write = match &place {
            Place::New { project, from, branch } => Write::StartInNewWorktree { session: id.to_owned(), project: project.clone(), from: from.clone(), branch: branch.clone(), prompt },
            Place::Existing(d) => Write::StartAs { session: id.to_owned(), directory: d.clone(), prompt },
        };
        if !self.enqueue_prepared(sent, write) {
            return false;
        }
        let draft = self.show_start(id, &directory, tx);
        let now = *self.clock;
        let effects = self.queue.starts.step(id, Event::Begin { place, draft, held, toggling, now });
        self.start_effects(id, effects, tx);
        true
    }

    pub(crate) fn start_mcp_settled(&mut self, directory: &str, toggle: Attempt, ok: bool, tx: &mut Tx) {
        let waiting: Vec<String> = self.queue.starts.starts.iter().filter(|(_, s)| matches!(s, Start::Mcp { directory: d, .. } if d == directory)).map(|(id, _)| id.clone()).collect();
        let now = *self.clock;
        for id in waiting {
            let effects = self.queue.starts.step(&id, Event::McpSettled { directory: directory.to_owned(), toggle, ok, now });
            self.start_effects(&id, effects, tx);
        }
    }

    pub(crate) fn start_timers(&mut self, tx: &mut Tx) {
        if self.queue.starts.is_empty() {
            return;
        }
        self.reconcile_starts(tx);
        let now = *self.clock;
        if self.queue.starts.due().is_some_and(|d| now + 1e-9 >= d) {
            let ids: Vec<String> = self.queue.starts.starts.keys().cloned().collect();
            for id in ids {
                let effects = self.queue.starts.step(&id, Event::Tick { now });
                self.start_effects(&id, effects, tx);
            }
        }
        if let Some(due) = self.queue.starts.due().filter(|d| d.is_finite()) {
            tx.wake_after(std::time::Duration::from_secs_f64((due - now).max(0.0)));
        }
    }

    fn reconcile_starts(&mut self, tx: &mut Tx) {
        let creating: Vec<(String, Option<String>)> = self
            .queue
            .starts
            .starts
            .iter()
            .filter_map(|(id, s)| match s {
                Start::Creating { held, .. } => Some((id.clone(), held.as_ref().map(|h| h.id.clone()))),
                _ => None,
            })
            .collect();
        for (id, held_id) in creating {
            let has_server_turn = self.running.contains(&id)
                || self.transcripts.get(&id).is_some_and(|t| t.messages.iter().any(|m| !matches!(m, Message::User { .. })));
            if has_server_turn {
                self.promote_start(&id, None, tx);
                continue;
            }
            let Some(prompt_id) = held_id else { continue };
            enum Action {
                None,
                Promote,
                Failed(String),
                Probe,
            }
            let action = match self.unsent.get(&prompt_id) {
                Some(sent) if sent.phase == Phase::Accepted || !sent.creates() => Action::Promote,
                Some(sent) if matches!(sent.phase, Phase::Failed { .. }) => Action::Failed(sent.why().to_owned()),
                Some(_) => Action::None,
                None if !self.unsent.is_reading() => Action::Probe,
                None => Action::None,
            };
            match action {
                Action::None => {}
                Action::Promote => {
                    self.promote_start(&id, None, tx);
                }
                Action::Failed(message) => {
                    let effects = self.queue.starts.step(&id, Event::Failed);
                    if let Some(Effect::Rollback { directory, draft, held, worktree, .. }) = effects.into_iter().next() {
                        let why = Why::Failed { title: FAILED, message };
                        self.roll_back_start(&id, directory, draft, held, worktree, why, tx);
                    }
                }
                Action::Probe => {
                    let effects = self.queue.starts.step(&id, Event::Probe { force: false });
                    self.start_effects(&id, effects, tx);
                }
            }
        }
    }

    pub(crate) fn reconnected_starts(&mut self, tx: &mut Tx) {
        let ids: Vec<String> = self
            .queue
            .starts
            .starts
            .iter()
            .filter_map(|(id, s)| matches!(s, Start::Creating { .. }).then(|| id.clone()))
            .collect();
        for id in ids {
            let effects = self.queue.starts.step(&id, Event::Probe { force: true });
            self.start_effects(&id, effects, tx);
        }
    }

    pub(crate) fn start_lookup_missing(&mut self, id: &str, tx: &mut Tx) -> bool {
        if !self.queue.starts.has(id) {
            return false;
        }
        let has_pending_write = self.unsent.is_reading() || self.unsent.has_pending_start(id);
        let effects = self.queue.starts.step(id, Event::Missing { has_pending_write });
        let acted = !effects.is_empty();
        self.start_effects(id, effects, tx);
        acted
    }

    pub(crate) fn cancel_start(&mut self, sid: &str, tx: &mut Tx) -> bool {
        if !self.queue.starts.has(sid) {
            return false;
        }
        let running = self.running.contains(sid);
        let has_reply = self.transcripts.get(sid).is_some_and(|t| t.messages.iter().any(|m| !matches!(m, Message::User { .. })));
        if running || has_reply {
            self.promote_start(sid, None, tx);
            return !running;
        }
        let effects = self.queue.starts.step(sid, Event::Cancel);
        self.start_effects(sid, effects, tx);
        true
    }

    pub(crate) fn start_deleted(&mut self, sid: &str, tx: &mut Tx) -> bool {
        if !self.queue.starts.has(sid) {
            return false;
        }
        let effects = self.queue.starts.step(sid, Event::Failed);
        self.start_effects(sid, effects, tx);
        true
    }

    pub(crate) fn handle_cancelled_created(&mut self, info: SessionInfo) -> bool {
        if !self.queue.starts.take_cancelled(&info.id) {
            return false;
        }
        let id = info.id.clone();
        if self.session(&id).is_none() {
            self.sessions.insert(0, info);
        }
        let _ = self.write_quiet(Write::Interrupt(id));
        true
    }

    fn start_effects(&mut self, id: &str, effects: Vec<Effect>, tx: &mut Tx) {
        for effect in effects {
            match effect {
                Effect::CreateWorktree { attempt, project, from, branch } => {
                    let (session, key) = (id.to_owned(), crate::servers::runtime::active(self).clone());
                    self.job(move |srv| {
                        let result = srv.create_worktree(&project, &from, branch.as_deref()).map_err(|e| e.to_string());
                        Box::new(move |s: &mut App, tx: &mut Tx| {
                            crate::servers::runtime::with_server(s, &key, |s| {
                                if let Ok(dir) = &result {
                                    opencode_kit::model::add_project_sandbox(&project, dir.clone());
                                    s.worktree_updated(&project);
                                }
                                let now = *s.clock;
                                let effects = s.queue.starts.step(&session, Event::WorktreeMade { attempt, result, now });
                                if let Some(dir) = s.queue.starts.directory(&session).map(str::to_owned) {
                                    s.set_start_directory(&session, &dir);
                                }
                                s.start_effects(&session, effects, tx);
                            });
                        })
                    });
                }
                Effect::Create { directory, held } => {
                    self.set_start_directory(id, &directory);
                    self.release_prepared(&held.id, Some(directory));
                }
                Effect::Lookup => {
                    if let Source::Live { requests: Some(r), .. } = &*self.source {
                        r.send(Request::Lookup(id.to_owned())).ok();
                    }
                }
                Effect::Promote => {}
                Effect::Rollback { directory, draft, held, worktree, why } => self.roll_back_start(id, directory, draft, held, worktree, why, tx),
            }
        }
    }

    fn set_start_directory(&mut self, id: &str, directory: &str) {
        if let Some(info) = self.sessions.iter_mut().find(|s| s.id == id) {
            info.directory.clear();
            info.directory.push_str(directory);
        }
        let server = crate::servers::runtime::active(self).clone();
        let mut updated = false;
        if let Some(tab) = self.tabs.iter_mut().find(|t| !t.is_draft() && t.server == server && t.id == id)
            && tab.directory != directory
        {
            tab.directory.clear();
            tab.directory.push_str(directory);
            updated = true;
        }
        if updated {
            self.save_tabs();
        }
    }

    fn start_place(&self) -> Place {
        match self.draft_project().filter(|_| self.draft_creates()) {
            Some(project) => Place::New { project: project.id.clone(), from: project.directory.clone(), branch: self.draft_base().map(str::to_owned) },
            None => Place::Existing(self.draft_dir().to_owned()),
        }
    }

    pub(crate) fn started(&mut self, info: SessionInfo, tx: &mut Tx) {
        let id = info.id.clone();
        self.promote_start(&id, Some(info), tx);
    }

    pub(crate) fn promote_start(&mut self, id: &str, info: Option<SessionInfo>, tx: &mut Tx) -> bool {
        if !matches!(self.queue.starts.step(id, Event::Created).first(), Some(Effect::Promote)) {
            return false;
        }
        let had_info = info.is_some();
        if let Some(mut info) = info {
            if let Some(old) = self.sessions.iter_mut().find(|s| s.id == id) {
                info.viewed = info.viewed.max(old.viewed);
                *old = info;
            } else {
                self.sessions.insert(0, info);
            }
            self.note_tab_titles();
        }
        if let Source::Live { requests: Some(r), .. } = &*self.source {
            if !had_info {
                r.send(Request::Info(id.to_owned())).ok();
            }
            if !self.pages.has_pool() {
                r.send(Request::Session(id.to_owned())).ok();
            }
            r.send(Request::Inbox(id.to_owned())).ok();
        }
        self.read_requests(id);
        self.open_page(id, tx);
        self.tail_moves(id);
        true
    }

    pub(crate) fn start_failed(&mut self, session: &str, prompt: &str, error: &opencode_kit::wire_error::WireError, tx: &mut Tx) -> bool {
        let effects = self.queue.starts.step(session, Event::Failed);
        let Some(Effect::Rollback { directory, draft, worktree, .. }) = effects.into_iter().next() else { return false };
        let held = Some(Held { id: prompt.to_owned() });
        let why = Why::Failed { title: FAILED, message: crate::errors::said(self, "", error) };
        self.roll_back_start(session, directory, draft, held, worktree, why, tx);
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn roll_back_start(&mut self, session: &str, directory: String, draft: Option<String>, held: Option<Held>, worktree: bool, why: Why, tx: &mut Tx) {
        let directory = if worktree { directory } else { self.session(session).map(|i| i.directory.clone()).unwrap_or(directory) };
        let fallback_text = self.transcripts.get(session).and_then(|t| {
            t.messages.iter().find_map(|m| match m {
                Message::User { text, .. } if !text.is_empty() => Some(text.clone()),
                _ => None,
            })
        });
        let on_session = self.route == Route::here(session.into());
        self.sessions.retain(|s| s.id != session);
        self.transcripts.remove(session);
        self.inboxes.remove(session);
        self.running.remove(session);
        let draft = draft.unwrap_or_else(crate::tabs::draft_id);
        self.composer_ext.pickers.demote_session(session, &draft);
        crate::pickers::saved::save(self, session);
        crate::pickers::saved::save(self, &draft);
        self.demote_session(session, &draft, &directory);
        self.forget_history(|_, id| id == session);
        if let Some(key) = crate::restore::draft_key(&Route::here(session.to_owned())) {
            self.kernel.slots.get_mut(&crate::restore::RESTORE).drafts.remove(&key);
        }
        if on_session {
            self.composer.clear();
            *self.route = Route::Draft(draft.clone());
            self.show_draft();
            if worktree {
                self.set_draft_dir(directory);
            }
            if crate::auto_focus_composer(tx) {
                self.composer.focused = true;
            }
            tx.settle();
        }
        if let Some(sent) = held.and_then(|h| self.unsent.take(&h.id)) {
            if on_session {
                self.restore_draft(sent);
            } else {
                let quotes = sent.prompt.map(|p| p.comments).unwrap_or_default();
                if self.capture_draft(&draft).is_empty() {
                    let caret = sent.draft.text.len();
                    self.apply_draft(&draft, crate::rewind::SavedDraft { entry: sent.draft, caret, files: sent.files, paths: sent.paths, quotes });
                }
            }
        } else if on_session
            && let Some(text) = fallback_text
            && self.composer.text.is_empty()
            && !self.composer_ext.attach.any()
            && !self.kernel.slots.get(&crate::quote::QUOTE).any()
        {
            let caret = text.len();
            opencode_ui::prompt_history::Entry { text, pills: Vec::new() }.put(&mut self.composer, caret);
        }
        match why {
            Why::Quiet => {}
            Why::Failed { title, message } => crate::status_toast::fail(self, title, crate::status_toast::plain(&message)),
            Why::TimedOut { title } => crate::status_toast::fail(self, title, opencode_i18n::t!("session.new.timedOut")),
        }
    }
}

mod stories;