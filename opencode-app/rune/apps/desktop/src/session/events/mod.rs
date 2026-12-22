
#[cfg(not(target_arch = "wasm32"))]
use opencode_feature_infinite::InfiniteHost as _;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use opencode_kit::client::{Incoming, Request};
use opencode_kit::model::Transcript;
use rune::Tx;
use serde_json::Value;

use crate::{App, Route, Source, pickers, servers};

pub mod incoming;
mod invalidate;
pub mod stream;
mod text_block;

#[derive(Default)]
pub(crate) struct TranscriptEdits {
    cell: u32,
    from: u64,
    to: u64,
    session: String,
    low: usize,
}

impl TranscriptEdits {
    fn get_mut<'a>(&mut self, map: &'a mut rune::Tracked<HashMap<String, Transcript>>, id: &str) -> Option<&'a mut Transcript> {
        let cell = rune::Tracked::id(map);
        let before = rune::Tracked::version(map);
        let rows = &mut **map;
        if self.cell != cell || self.to != before || self.session != id {
            self.cell = cell;
            self.from = before;
            self.session.clear();
            self.session.push_str(id);
            self.low = usize::MAX;
        }
        self.to = before + 1;
        rows.get_mut(id)
    }

    fn touched(&mut self, at: usize) {
        self.low = self.low.min(at);
    }

    pub(crate) fn only(&self, cell: u32, from: u64, to: u64) -> Option<&str> {
        (cell == self.cell && self.from <= from && from < to && to == self.to).then_some(&self.session)
    }

    pub(crate) fn changed_from(&self, cell: u32, from: u64, to: u64, session: &str) -> Option<usize> {
        self.only(cell, from, to).map(|s| if s == session { self.low } else { usize::MAX })
    }

    pub(crate) fn from(&self) -> u64 {
        self.from
    }
}

fn touched_at(t: &Transcript, ty: &str, d: &serde_json::Value, len: usize) -> usize {
    let step = ty.starts_with("session.tool.")
        || matches!(ty, "session.text.delta" | "session.reasoning.delta" | "session.text.started" | "session.reasoning.started"
            | "session.text.ended" | "session.reasoning.ended" | "session.step.started" | "session.step.first-token"
            | "session.step.streamed" | "session.step.ended" | "session.step.failed" | "session.retry.scheduled");
    if step && let Some(mid) = d["assistantMessageID"].as_str() {
        return t.messages.iter().rposition(|m| m.id() == mid).map_or(0, |i| i.min(len));
    }
    if matches!(ty, "session.prompted" | "session.user.message") && t.messages.len() == len + 1 {
        return len;
    }
    0
}

impl App {
    pub(crate) fn transcript_changed_from(&self, session: &str, since: u64) -> Option<usize> {
        let (cell, now) = (rune::Tracked::id(&self.transcripts), rune::Tracked::version(&self.transcripts));
        self.transcript_edits.changed_from(cell, since, now, session)
    }

    pub(crate) fn family_transcript_version(&self, session: &str) -> (u32, u64) {
        let cell = rune::Tracked::id(&self.transcripts);
        let now = rune::Tracked::version(&self.transcripts);
        let root = self.root_of(session);
        let v = match self.transcript_edits.only(cell, self.transcript_edits.from(), now) {
            Some(edited) if self.root_of(edited) != root => self.transcript_edits.from(),
            _ => now,
        };
        (cell, v)
    }
}

pub enum Heard {
    Event(StreamEvent),
    Message(Box<Incoming>),
}

#[derive(Default)]
pub(crate) enum TailChange {
    #[default]
    None,
    Live { route: Route, from: Option<String> },
    Page,
}

pub(crate) static TAIL_CHANGE: opencode_kernel::Slot<TailChange> = opencode_kernel::Slot::new();

#[derive(Default)]
pub(crate) struct StreamGaps(pub(crate) HashMap<String, HashSet<String>>);

pub(crate) static STREAM_GAPS: opencode_kernel::Slot<StreamGaps> = opencode_kernel::Slot::new();

pub struct StreamEvent {
    pub ty: String,
    pub data: Value,
    pub done: Done,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub notice: Cell<Claim>,
    pub sound: Cell<Claim>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Claim {
    #[default]
    Open,
    Taken,
}

impl Claim {
    pub fn step(self, want: bool) -> (Claim, bool) {
        match (self, want) {
            (Claim::Open, true) => (Claim::Taken, true),
            (state, _) => (state, false),
        }
    }
}

impl StreamEvent {
    pub fn take(claim: &Cell<Claim>, want: bool) -> bool {
        let (next, take) = claim.get().step(want);
        claim.set(next);
        take
    }
}

#[derive(Default)]
pub struct Done {
    pub status: bool,
    pub running_child: bool,
    pub inbox: bool,
    pub queued_delivery: bool,
    pub steer_delivery: bool,
    pub revert: bool,
    pub info: bool,
    pub selected: Option<Box<pickers::Selection>>,
    pub transcript: bool,
    pub renamed: bool,
    pub project: bool,
    pub deleted: Vec<String>,
}

fn tail_event(ty: &str) -> bool {
    ty.starts_with("session.text.")
        || ty.starts_with("session.reasoning.")
        || ty.starts_with("session.tool.")
        || ty.starts_with("session.step.")
        || ty.starts_with("session.execution.")
        || ty.starts_with("session.compaction.")
        || ty.starts_with("session.inbox.")
        || matches!(ty, "session.retry.scheduled" | "session.user.message" | "session.prompted")
        || opencode_kit::model::is_notice_event(ty)
}

impl App {
    pub(crate) fn apply_shared(&mut self, m: Incoming) -> Heard {
        match m {
            Incoming::Event { ty, data } => {
                let done = self.apply_event_shared(&ty, &data);
                Heard::Event(StreamEvent { ty, data, done, notice: Cell::default(), sound: Cell::default() })
            }
            Incoming::Opened => {
                crate::reconnect::request_active(self, false);
                Heard::Message(Box::new(Incoming::Opened))
            }
            Incoming::Reconnected => {
                self.resync_shared();
                Heard::Message(Box::new(Incoming::Reconnected))
            }
            other => Heard::Message(Box::new(other)),
        }
    }

    pub(crate) fn apply_event(&mut self, ty: &str, data: &Value) -> bool {
        let Heard::Event(e) = self.apply_shared(Incoming::Event { ty: ty.to_owned(), data: data.clone() }) else { return false };
        self.react(&e)
    }

    pub(crate) fn live_event(&mut self, ty: String, data: Value, tx: &mut Tx) -> bool {
        let Heard::Event(e) = self.apply_shared(Incoming::Event { ty, data }) else { return false };
        self.react_live(&e, tx)
    }

    pub(crate) fn react_live(&mut self, e: &StreamEvent, tx: &mut Tx) -> bool {
        let ty = e.ty.as_str();
        if ty.starts_with("session.")
            && let Some(id) = e.data["sessionID"].as_str()
            && !id.is_empty()
            && self.queue.starts.has(id)
        {
            if ty == "session.deleted" {
                self.start_deleted(id, tx);
            } else {
                self.promote_start(id, None, tx);
            }
        }
        if !matches!(self.kernel.slots.untracked(&TAIL_CHANGE), TailChange::Page)
            && let Some(id) = e.data["sessionID"].as_str()
            && self.showing_here(id)
        {
            let smooth = session_view::TimelineHost::smooth_timeline(self);
            let item = &e.data["item"];
            let queue_open = e.done.inbox && !e.done.transcript && ((ty == "session.inbox.enqueued" && item["type"] == "user" && item["delivery"] == "queue") || (ty == "session.inbox.delivery.changed" && e.data["delivery"] == "queue"));
            let steer_open = e.done.inbox && !e.done.transcript && ((ty == "session.inbox.enqueued" && item["type"] == "user" && item["delivery"] == "steer") || (ty == "session.inbox.delivery.changed" && e.data["delivery"] == "steer"));
            let animate = smooth
                && (queue_open
                    || steer_open
                    || e.done.queued_delivery
                    || e.done.steer_delivery
                    || (e.done.transcript
                        && matches!(ty, "session.text.delta" | "session.reasoning.delta" | "session.reasoning.started" | "session.reasoning.ended" | "session.tool.input.started" | "session.tool.called" | "session.tool.success" | "session.tool.error")));
            if animate {
                tx.animated();
            }
            if smooth && (queue_open || e.done.queued_delivery) {
                tx.follow_edge();
            }
            if smooth && e.done.inbox {
                tx.unclipped_flights();
            }
            let at_end = e.data["sessionID"].as_str().is_some_and(|sid| self.timeline_fx.ends.at_end(sid));
            let from = if smooth && e.done.queued_delivery && at_end {
                if let Some(qid) = e.data["inboxID"].as_str() {
                    tx.motion(opencode_ui::roll::SLIDE);
                    let gate = session_view::TimelineHost::working_state(self).fades.pending_gate.clone();
                    tx.launch_gated(format!("queued-{qid}"), format!("u-{qid}/bubble"), gate);
                }
                e.data["inboxID"].as_str().map(|id| format!("u-{id}"))
            } else {
                None
            };
            let live = (e.done.transcript || e.done.inbox || e.done.status) && tail_event(ty);
            let is_none = !matches!(self.kernel.slots.untracked(&TAIL_CHANGE), TailChange::Live { .. } | TailChange::Page);
            if from.is_some() || (live && is_none) {
                let route = (*self.route).clone();
                *self.kernel.slots.get_mut(&TAIL_CHANGE) = TailChange::Live { route, from };
            }
        }
        self.react_with(e, Some(tx))
    }

    fn showing_here(&self, sid: &str) -> bool {
        matches!(&*self.route, Route::Session { server, id } if id == sid && *server == servers::runtime::current())
    }

    pub(crate) fn tail_moves(&mut self, sid: &str) {
        if !self.showing_here(sid) { return; }
        if matches!(self.kernel.slots.untracked(&TAIL_CHANGE), TailChange::Live { .. } | TailChange::Page) { return; }
        let route = (*self.route).clone();
        *self.kernel.slots.get_mut(&TAIL_CHANGE) = TailChange::Live { route, from: None };
    }

    pub(crate) fn tail_page(&mut self, sid: &str) {
        if self.showing_here(sid) { *self.kernel.slots.get_mut(&TAIL_CHANGE) = TailChange::Page; }
    }

    pub(crate) fn finish_tail_change(&mut self, tx: &mut Tx) {
        let TailChange::Live { route, from } = std::mem::take(self.kernel.slots.get_mut(&TAIL_CHANGE)) else { return };
        let Route::Session { id, .. } = &route else { return };
        let has_gap = self.kernel.slots.untracked(&STREAM_GAPS).0.get(id).is_some_and(|g| g.iter().any(|s| s != opencode_kit::model::UNSEEN));
        if *self.route != route || !self.timeline_fx.ends.at_end(id) || self.timeline_fx.ends.due(id) || has_gap { return; }
        let stack = format!("scroll-{id}/timeline");
        if !session_view::TimelineHost::smooth_timeline(self) {
            tx.grow_visible_tail(stack);
            return;
        }
        if let Some(from) = from { tx.grow_visible_tail_from(stack.clone(), from, "composer-dock/queue-room"); }
        tx.grow_visible_tail_with_ink(stack);
    }

    fn apply_event_shared(&mut self, ty: &str, data: &Value) -> Done {
        let sid = data["sessionID"].as_str().unwrap_or("").to_owned();
        let now = *self.now_ms;
        let running_child = ty == "session.execution.succeeded" && self.has_running_child(&sid);
        let mut done = Done { status: self.apply_status(ty, data, &sid), running_child, ..Done::default() };
        if ty.starts_with("session.inbox.") && !sid.is_empty() {
            let delivered = |of: fn(&opencode_kit::model::Inbox, &str) -> bool| ty == "session.inbox.delivered"
                && data["inboxID"].as_str().is_some_and(|id| self.inboxes.get(&sid).is_some_and(|i| of(i, id)));
            done.queued_delivery = delivered(|i, id| i.queued().any(|item| item.id == id));
            done.steer_delivery = delivered(|i, id| i.steering().any(|item| item.id == id));
            done.inbox = self.apply_inbox(ty, data, &sid);
        }
        if ty.starts_with("session.revert.") && !sid.is_empty() {
            done.revert = self.apply_revert(ty, data, &sid);
        }
        done.selected = self.apply_selected(ty, data, &sid);
        done.info = done.selected.is_some() | self.apply_created(ty, data, &sid, now) | self.apply_archive(ty, data, &sid);
        if ty == "session.deleted" && !sid.is_empty() {
            let (removed, deleted) = self.apply_deleted(&sid);
            (done.info, done.deleted) = (done.info | removed, deleted);
        }
        if ty == "session.usage.updated" {
            done.info |= self.usage_updated(&sid, data["cost"].as_f64());
        }
        let len = self.transcripts.get(&sid).map_or(0, |t| t.messages.len());
        if let Some(t) = self.transcript_edits.get_mut(&mut self.transcripts, &sid) {
            let (changed, reread) = if self.kernel.slots.untracked(&STREAM_GAPS).0.contains_key(&sid) {
                let gaps = self.kernel.slots.get_mut(&STREAM_GAPS);
                let Some(gapped) = gaps.0.get_mut(&sid) else { unreachable!("checked contains_key") };
                let res = t.apply_caught(ty, data, now, gapped);
                if gapped.is_empty() {
                    gaps.0.remove(&sid);
                }
                res
            } else {
                (t.apply(ty, data, now), false)
            };
            done.transcript = changed;
            if reread {
                self.reload_session(&sid);
            }
        }
        if done.transcript {
            let at = self.transcripts.get(&sid).map_or(0, |t| touched_at(t, ty, data, len));
            self.transcript_edits.touched(at);
        }
        if done.transcript && matches!(ty, "session.user.message" | "session.prompted")
            && let Some(id) = data["messageID"].as_str()
            && self.inboxes.get(&sid).is_some_and(|i| i.steering().any(|item| item.id == id))
            && let Some(item) = self.inboxes.get_mut(&sid).and_then(|i| i.remove(id))
        {
            if !item.files.is_empty() { opencode_kit::model::set_user_files(id, item.files); }
            done.inbox = true;
        }
        if ty == "session.renamed" && let Some(title) = data["title"].as_str()
            && let Some(session) = self.sessions.iter_mut().find(|s| s.id == sid) {
            session.title = title.to_owned();
            done.renamed = true;
        }
        if ty == "session.moved" && let Some(directory) = data["location"]["directory"].as_str()
            && let Some(session) = self.sessions.iter_mut().find(|s| s.id == sid) {
            if session.directory != directory {
                session.directory = directory.to_owned();
                done.info = true;
            }
            if let Some(project) = data["projectID"].as_str().filter(|p| !p.is_empty() && *p != session.project) {
                session.project = project.to_owned();
                done.info = true;
            }
        }
        if ty == "session.permissions"
            && let Some(session) = self.sessions.iter_mut().find(|s| s.id == sid) {
            session.browser = opencode_kit::model::BrowserGrant::of(&data["permissions"]);
        }
        if crate::recent_page::reloads_on(ty, data) {
            self.schedule_recent_reload();
        }
        if ty == "project.updated"
            && let Some(updated) = opencode_kit::model::parse_project(data)
        {
            match self.projects.iter_mut().find(|p| p.id == updated.id && updated.id != "global") {
                Some(p) => *p = updated,
                None => self.projects.push(updated),
            }
            self.sort_projects();
            done.project = true;
        }
        if matches!(ty, "project.removed" | "project.deleted" | "worktree.removed")
            && let Some(dir) = data["directory"].as_str().or_else(|| data["worktree"].as_str()).or_else(|| data["path"].as_str()).map(str::to_owned).or_else(|| {
                data["projectID"].as_str().or_else(|| data["id"].as_str()).and_then(|pid| self.projects.iter().find(|p| p.id == pid).map(|p| p.directory.clone()))
            })
        {
            crate::plugin_host::workspace_removed(&crate::plugin_host::services::session::server_id(crate::servers::runtime::active(self)), &dir);
        }
        done
    }

    fn apply_status(&mut self, ty: &str, data: &Value, sid: &str) -> bool {
        let id = |v: &Value| v.as_str().unwrap_or("").to_owned();
        match ty {
            "session.execution.started" => {
                self.stops.active_sync.note_execution(sid, true);
                if let Some(missing) = self.missing_ancestor(sid) {
                    self.fetch_info(&missing);
                }
                self.stops.forget(sid);
                crate::rewind::take_back::forget(self, sid);
                if let Some(s) = self.sessions.iter_mut().find(|s| s.id == sid) {
                    s.busy = Some(data["eventCreated"].as_i64().unwrap_or(*self.now_ms));
                }
                self.running.insert(sid.to_owned())
            }
            "session.execution.succeeded" | "session.execution.failed" | "session.execution.interrupted" => {
                self.stops.active_sync.note_execution(sid, false);
                let was = self.running.remove(sid);
                crate::stop::confirmed(self, sid);
                crate::rewind::take_back::run_ended(self, sid);
                if ty == "session.execution.interrupted" && data["reason"] == "shutdown" {
                    return was;
                }
                if let Some(s) = self.sessions.iter_mut().find(|s| s.id == sid) {
                    s.idle = Some(data["eventCreated"].as_i64().unwrap_or(*self.now_ms));
                }
                if let Source::Live { requests: Some(r), .. } = &*self.source {
                    r.send(Request::Info(sid.to_owned())).ok();
                }
                if self.pending.iter().any(|p| p.session() == sid) || self.requests.iter().any(|(s, _)| s == sid) {
                    self.reread_requests(sid);
                }
                true
            }
            "session.viewed" => {
                let idle = data["idle"].as_i64();
                self.sessions.iter_mut().find(|s| s.id == sid).is_some_and(|s| {
                    s.viewed = s.viewed.max(idle);
                    true
                })
            }
            "permission.asked" | "form.created" => {
                let parsed = if ty == "form.created" { opencode_kit::model::parse_form(data) } else { opencode_kit::model::parse_permission(data) };
                let Some(p) = parsed else { return false };
                self.request_reads.note_sse(p.id());
                self.add_pending(p)
            }
            "permission.replied" | "form.replied" | "form.cancelled" => {
                let rid = if ty == "permission.replied" { id(&data["requestID"]) } else { id(&data["id"]) };
                let had = self.requests.iter().any(|(_, r)| *r == rid) || self.pending.iter().any(|p| p.id() == rid);
                self.pending.retain(|p| p.id() != rid);
                self.requests.retain(|(_, r)| *r != rid);
                self.request_reads.forget_sse(&rid);
                crate::notifications::answered(self, &rid);
                had
            }
            _ => false,
        }
    }

    fn apply_revert(&mut self, ty: &str, data: &Value, sid: &str) -> bool {
        let Some(next) = crate::rewind::reported(ty, data) else {
            return false;
        };
        let mut changed = false;
        if let Some(info) = self.sessions.iter_mut().find(|i| i.id == sid) {
            changed |= std::mem::replace(&mut info.revert, next) != info.revert;
        }
        if ty == "session.revert.committed"
            && let Some(to) = data["to"].as_str()
            && let Some(inbox) = self.inboxes.get_mut(sid)
        {
            let before = inbox.items.len();
            inbox.items.retain(|i| i.id.as_str() < to);
            changed |= inbox.items.len() != before;
        }
        changed
    }

    fn shows_transcript(&self, sid: &str) -> bool {
        matches!(&*self.route, Route::Session { id: open, .. } if self.root_of(open) == self.root_of(sid))
    }

    pub(crate) fn react(&mut self, e: &StreamEvent) -> bool {
        self.react_with(e, None)
    }

    fn react_with(&mut self, e: &StreamEvent, tx: Option<&mut Tx>) -> bool {
        let (ty, data, done) = (e.ty.as_str(), &e.data, &e.done);
        let sid = data["sessionID"].as_str().unwrap_or("").to_owned();
        if matches!(*self.source, Source::Fixture) { self.fixture_run.served.record(ty, data); }
        crate::plugin_host::server_event(self, ty, data);
        let mut changed = self.note_agent(ty, data, &sid);
        changed |= done.status | self.status_landed(ty, data);
        changed |= self.note_review_event(ty, data);
        crate::files::watch::on_event(self, ty, data, &sid);
        if ty.starts_with("pty.") || ty.starts_with("persistent-pty.") {
            changed |= self.apply_pty_event(ty, data);
        }
        crate::notifications::event(self, e, &sid);
        crate::sounds::event(self, e, &sid);
        crate::speech::event(self, ty, data, &sid);
        if ty.starts_with("session.inbox.") && !sid.is_empty() {
            changed |= done.inbox | self.inbox_landed(ty, data, &sid);
            crate::background::admitted(self, ty, data, &sid);
        }
        if ty.starts_with("shell.") {
            changed |= crate::subagents::shells::event(self, ty, data);
        }
        if opencode_kit::model::is_job_event(ty) {
            changed |= crate::subagents::jobs::event(self, ty, data);
        }
        if ty.starts_with("session.revert.") && !sid.is_empty() {
            changed |= done.revert | self.revert_landed(ty, data, &sid);
        }
        if let Some(selected) = &done.selected {
            self.selected_landed(&sid, selected);
        }
        changed |= done.info;
        if ty == "session.moved" && done.info { self.note_tab_titles(); self.ensure_session_worktrees(&sid, true); }
        if matches!(ty, "session.archived" | "session.unarchived" | "session.deleted") { self.session_search.invalidate(); }
        if matches!(ty, "session.deleted" | "session.archived" | "session.unarchived" | "session.created" | "session.renamed" | "session.moved") {
            changed |= self.sync_home_project_sessions_event(&crate::servers::runtime::active(self).clone(), ty, data, &done.deleted);
        }
        if ty == "session.text.delta" && self.shows_transcript(&sid) {
            crate::telemetry::streamed(&self.window.id, &sid, data);
        }
        changed |= done.transcript && self.shows_transcript(&sid);
        if ty == "session.step.failed" {
            #[cfg(not(target_arch = "wasm32"))]
            let auto_rotate = self.infinite().auto_rotate;
            #[cfg(target_arch = "wasm32")]
            let auto_rotate = false;
            if !auto_rotate {
                changed |= crate::free_limit::on_step_failed(self, data);
            }
            crate::surfaces::infinite::on_step_failed(self, &sid, data);
            if matches!(&*self.route, Route::Session { id, .. } if id == &sid) {
                changed |= crate::connect::on_step_failed(self, data);
            }
        }
        if ty.starts_with("session.") && !sid.is_empty() {
            if ty == "session.step.started" {
                crate::surfaces::infinite::on_step_started(self, &sid);
                if self.route == Route::here(sid.clone()) {
                    self.reload_session(&sid);
                }
            }
        }
        if ty == "worktree.updated" && let Some(project) = data["projectID"].as_str() {
            self.worktree_updated(project);
        }
        if ty == "plugin.updated" {
            let loc = data["eventLocation"]["directory"].as_str();
            crate::settings::pages::extensions::on_plugin_updated(self);
            crate::settings::pages::project_extensions::on_updated(self, loc);
            #[cfg(not(target_arch = "wasm32"))]
            {
                let active_server = crate::servers::runtime::active(self).clone();
                crate::surfaces::browser::rpc::on_plugin_updated(self, &active_server);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if ty == opencode_kit::browser_rpc::CONTROL_EVENT {
            let active_server = crate::servers::runtime::active(self).clone();
            crate::surfaces::browser::rpc::on_control_event(self, &active_server, data);
            changed = true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if matches!(ty, "session.created" | "session.moved" | "session.deleted") && !sid.is_empty() {
            let active_server = crate::servers::runtime::active(self).clone();
            crate::surfaces::browser::rpc::on_session_lifecycle(self, &active_server, ty, &sid);
        }
        changed |= self.invalidate_catalogs_on_event(ty, data, tx);
        changed |= crate::session::meta::flags::on_sse_event(self, ty, data);
        if done.project { self.list_unlisted_worktrees(); }
        if done.project || done.renamed {
            self.session_search.invalidate();
            changed = true;
        }
        changed
    }

    fn status_landed(&mut self, ty: &str, data: &Value) -> bool {
        match ty {
            "vcs.branch.updated" => {
                let Some(dir) = data["eventLocation"]["directory"].as_str() else { return false };
                let branch = data["branch"].as_str().map(str::to_owned);
                let server = crate::servers::runtime::active(self).clone();
                self.sidebar_inbox.branches.updated(&server, dir, branch.clone());
                crate::view::location_card::branch_updated(self, &server, dir, branch.clone());
                self.note_review_branch_updated(dir, branch);
                true
            }
            "permission.asked" | "form.created" => {
                let id = if data["form"].is_object() { &data["form"]["id"] } else { &data["id"] };
                let at = data["eventCreated"].as_i64().unwrap_or(*self.now_ms);
                if let Some(id) = id.as_str() { self.sidebar_inbox.asked(id, at); }
                false
            }
            "permission.replied" | "form.replied" | "form.cancelled" => {
                let rid = if ty == "permission.replied" { &data["requestID"] } else { &data["id"] };
                let rid = rid.as_str().unwrap_or("");
                self.kernel.slots.get_mut(&crate::question::QUESTION).forget(rid);
                self.kernel.slots.get_mut(&crate::permission::PERMISSION_SENT).0.remove(rid);
                false
            }
            _ => false,
        }
    }

    fn revert_landed(&mut self, ty: &str, data: &Value, sid: &str) -> bool {
        let mut changed = false;
        if let Some(next) = crate::rewind::landed(self, ty, data, sid)
            && let Some(info) = self.sessions.iter_mut().find(|i| i.id == sid)
            && info.revert != next
        {
            info.revert = next;
            crate::windows::peer::touch(self);
            changed = true;
        }
        changed
    }
}

impl App {
    fn apply_created(&mut self, ty: &str, data: &Value, sid: &str, now: i64) -> bool {
        if ty != "session.created" || sid.is_empty() {
            return false;
        }
        let Some(parent) = data["parentID"].as_str().filter(|p| !p.is_empty()) else {
            return false;
        };
        if let Some(existing) = self.sessions.iter_mut().find(|s| s.id == sid) {
            if existing.parent.is_none() {
                existing.parent = Some(parent.to_owned());
                return true;
            }
            return false;
        }
        let created = data["eventCreated"].as_i64().unwrap_or(now);
        self.sessions.push(opencode_kit::model::SessionInfo {
            id: sid.to_owned(),
            parent: Some(parent.to_owned()),
            project: data["projectID"].as_str().unwrap_or("").to_owned(),
            title: data["title"].as_str().unwrap_or("").to_owned(),
            directory: data["location"]["directory"].as_str().unwrap_or("").to_owned(),
            updated: created,
            model: opencode_kit::model::ModelRef::parse(&data["model"]),
            agent: data["agent"].as_str().unwrap_or("").to_owned(),
            created,
            metadata: data["metadata"].clone(),
            browser: opencode_kit::model::BrowserGrant::of(&data["permissions"]),
            ..Default::default()
        });
        self.fetch_info(sid);
        true
    }

    fn apply_archive(&mut self, ty: &str, data: &Value, sid: &str) -> bool {
        if !matches!(ty, "session.archived" | "session.unarchived" | "session.metadata.updated") {
            return false;
        }
        if ty == "session.unarchived" {
            self.unarchive_session_locally(sid);
            if self.session(sid).is_none() { self.fetch_info(sid); return false; }
            return true;
        }
        let Some(i) = self.sessions.iter_mut().find(|i| i.id == sid) else { return false };
        match ty {
            "session.archived" => {
                i.archived = Some(data["eventCreated"].as_i64().unwrap_or(*self.now_ms));
                let info = i.clone();
                self.inbox_file(info);
            }
            "session.metadata.updated" => i.metadata = data["metadata"].clone(),
            _ => return false,
        }
        true
    }
}