use opencode_kit::client::Request;
use rune::Tx;

use crate::pickers::PickerHost as _;
use crate::tabs::Tab;
use crate::{App, Route, Source, flag};

impl App {
    pub fn open(&mut self, id: &str, tx: &mut Tx) {
        self.close_settings();
        if self.can_reveal_outside()
            && let Some(dir) = self.session(id).map(|s| s.directory.clone())
        {
            let _ = self.pinned_local_root(&dir);
        }
        if self.opening.as_ref().is_some_and(|o| o.id == id) { return; }
        let held = self.pages.has_pool() && self.route != Route::here(id.to_owned());
        if self.route != Route::here(id.to_owned()) { crate::telemetry::open_begin(id, held); }
        if held {
            self.begin_open(id, tx);
        } else {
            *self.opening = None;
            self.open_now(id, tx);
            self.open_page(id, tx);
            self.land_place(id, tx);
        }
    }

    pub fn open_in_background(&mut self, id: &str) {
        if self.tab_layout() == crate::layout_state::TabLayout::Inbox {
            return;
        }
        let root = self.root_of(id).to_owned();
        let here = crate::servers::runtime::active(self);
        if self.tabs.iter().any(|t| t.is(here, &root) && !t.is_draft()) {
            return;
        }
        let (title, directory) = self.session(&root).map(|s| (s.title.clone(), s.directory.clone())).unwrap_or_default();
        self.tabs.push(Tab::session(root, title, directory));
        self.save_tabs();
    }

    pub(crate) fn ensure_routed_session_tab(&mut self) {
        let Route::Session { id, server } = (*self.route).clone() else { return };
        let root = crate::servers::runtime::with_server(self, &server, |s| s.root_of(&id).to_owned())
            .unwrap_or_else(|| id.clone());
        if self.tabs.iter().any(|t| t.is(&server, &root) && !t.is_draft()) {
            return;
        }
        let (title, directory) = crate::servers::runtime::with_server(self, &server, |s| {
            s.session(&root)
                .or_else(|| s.inbox_archived().iter().find(|a| a.id == root))
                .map(|i| (i.title.clone(), i.directory.clone()))
        })
        .flatten()
        .unwrap_or_default();
        self.tabs.push(Tab::session(root, title, directory).on(server));
        self.save_tabs();
    }

    pub(crate) fn open_now(&mut self, id: &str, tx: &mut Tx) {
        if *self.route != Route::here(id.to_owned()) {
            crate::plugin_host::dormant::wake_for_route(self, id);
        }
        crate::telemetry::committed(id, false);
        self.close_picker(false);
        self.close_message_menu();
        self.close_fork_dialog(false);
        crate::subagents::shells::set_open(self, false);
        *self.kernel.slots.get_mut(&crate::todos::TODO_OPEN) = false;
        if self.route != Route::here(id.to_owned()) {
            self.timeline_fx.ends.reopen(id);
        }
        if *self.route != Route::here(id.to_owned()) {
            crate::shell::memory_reclaim::on_tab_switched(self);
        }
        *self.route = Route::here(id.to_owned());
        crate::narrow::follow_route(self, tx);
        crate::session_state::opened(self, id, tx);
        let _ = self.show_draft();
        let root = crate::launch::saved::page_tab::root_of(self, id).to_owned();
        if !crate::auto_focus_composer(tx) {
            self.composer.focused = false;
        } else if root == id && self.fixture_run.stage.is_none() && !self.dock_shown() {
            self.search.focused = false;
            self.kernel.slots.get_mut(&crate::find::FIND).input.focused = false;
            self.kernel.slots.get_mut(&crate::panels::SIDE).focus.blur();
            crate::plugin_host::blur_fields(self);
            self.composer.focused = true;
            tx.focus("prompt", tx.focus_visible());
        }
        crate::notifications::seen(self, &root);
        crate::windows::peer::touch(self);
        let here = crate::servers::runtime::active(self);
        if self.tab_layout() != crate::layout_state::TabLayout::Inbox && !self.tabs.iter().any(|t| t.is(here, &root) && !t.is_draft()) {
            let (title, directory) = self.session(&root).map(|s| (s.title.clone(), s.directory.clone())).unwrap_or_default();
            self.tabs.push(Tab::session(root.clone(), title, directory));
            self.save_tabs();
        }
        self.record_inbox_shown();
        if let Some(pid) = self.session(&root).and_then(|s| self.project_for_session(s)).map(|p| p.id.clone()) {
            self.touch_project(&pid);
        }
        crate::plugin_host::native::diff::prepare_route(self, id);
        session_view::jump::settle(self, tx);
        match &*self.source {
            Source::Live { .. } if self.queue.starts.has(id) => {}
            Source::Live { requests: Some(r), .. } => {
                if !self.pages.has_pool() { r.send(Request::Session(id.to_owned())).ok(); }
                r.send(Request::Inbox(id.to_owned())).ok();
                self.list_children(id);
                self.window_opened(id);
                self.read_open_requests(id);
                if let Some(dir) = self.session(id).map(|i| i.directory.clone()) {
                    crate::subagents::shells::list(self, &dir);
                    self.prefetch_review_vcs(&dir);
                }
                self.ensure_session_worktrees(id, false);
                crate::subagents::jobs::list(self, id);
            }
            Source::Live { .. } => {}
            Source::Fixture => self.start_stream_if_due(id),
        }
    }

    pub(crate) fn resync_shared(&mut self) {
        self.refresh_recent();
        crate::inbox_model::reset_archived(self);
        self.forget_refreshed_worktrees();
        crate::reconnect::request_active(self, true);
        let Source::Live { requests: Some(r), .. } = &*self.source else { return };
        r.send(Request::Sessions).ok();
        r.send(Request::Projects).ok();
        r.send(Request::DefaultDirectory).ok();
        self.forget_request_reads();
        let mut asked: Vec<(String, Option<String>)> = self
            .pending
            .iter()
            .map(|p| {
                let dir = (p.session() == "global").then(|| p.directory().map(str::to_owned)).flatten();
                (p.session().to_owned(), dir)
            })
            .chain(self.requests.iter().filter(|(s, _)| s != "global").map(|(s, _)| (s.clone(), None)))
            .collect();
        asked.sort();
        asked.dedup();
        for (id, dir) in asked {
            if id == "global" {
                self.read_global_forms(dir.as_deref());
            } else {
                self.read_requests(&id);
            }
        }
    }

    pub(crate) fn resync_view(&mut self) {
        crate::subagents::shells::forget_lists(self);
        crate::subagents::jobs::reset(self);
        let dir = match &*self.route { Route::Session { id, .. } => self.session(id).map(|i| i.directory.clone()), _ => None };
        if let Some(dir) = dir {
            crate::subagents::shells::list(self, &dir);
        }
        if let Route::Session { id, .. } = (*self.route).clone() {
            crate::subagents::jobs::list(self, &id);
        }
        let Source::Live { requests: Some(r), .. } = &*self.source else { return };
        if let Route::Session { id, .. } = (*self.route).clone() {
            r.send(Request::Inbox(id.clone())).ok();
            self.list_children(&id);
            self.read_open_requests(&id);
            self.reload_session(&id);
        }
        crate::reconnect::catch_up(self);
    }

    pub(crate) fn start_stream_if_due(&mut self, id: &str) {
        let stream = &self.fixture_run.fixture["stream"];
        if stream["session"].as_str() != Some(id) || stream["played"].as_bool() == Some(true) || flag("--no-stream") {
            return;
        }
        let at = *self.clock;
        for e in stream["events"].as_array().into_iter().flatten() {
            let t = at + e["t"].as_f64().unwrap_or(0.0);
            self.fixture_run.playback.push_back((t, e["type"].as_str().unwrap_or("").to_owned(), e["data"].clone()));
        }
        self.fixture_run.fixture["stream"]["played"] = true.into();
        self.wake_at_playback();
    }

    pub(crate) fn finish_stream(&mut self) {
        let events = self.fixture_run.fixture["stream"]["events"].as_array().cloned().unwrap_or_default();
        for e in events {
            self.apply_event(e["type"].as_str().unwrap_or(""), &e["data"]);
        }
        self.fixture_run.fixture["stream"]["played"] = true.into();
    }

    pub(crate) fn wake_at_playback(&self) {
        let Some(w) = (*self.waker).clone() else { return };
        let times: Vec<f64> = self.fixture_run.playback.iter().map(|e| e.0 - *self.clock).collect();
        wake_each(w, times.into_iter(), rune::time::Instant::now());
    }
}

fn wake_each(w: rune::Waker, mut times: std::vec::IntoIter<f64>, start: rune::time::Instant) {
    let Some(t) = times.next() else { return };
    let delay = std::time::Duration::from_secs_f64(t.max(0.0)).saturating_sub(start.elapsed());
    rune::task::spawn_after("fixture-playback", delay, move || {
        w();
        wake_each(w, times, start);
    })
    .ok();
}