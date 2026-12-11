use opencode_kit::model::Message;
use rune::Tx;
use serde_json::Value;

use crate::pickers::PickerHost as _;
use crate::tabs::{self, ClosedTab, Tab, TabKind};
use crate::{App, Route, TabStatus, shortcuts};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NavSurface {
    Narrow,
    Inbox,
    Customize,
    Recent,
    ConsolidatedList,
    ConsolidatedSections,
    ConsolidatedTabs,
    TabGroups,
    Sections,
    NewNavSessions,
    NewNavTabs,
    PlainTabs,
}

fn extend_unique(order: &mut Vec<String>, items: impl IntoIterator<Item = String>) {
    for uid in items {
        if !order.contains(&uid) {
            order.push(uid);
        }
    }
}

impl App {
    pub(crate) fn save_tabs(&mut self) {
        let here = crate::servers::runtime::active(self).clone();
        for t in self.tabs.iter_mut().filter(|t| t.kind == TabKind::Session && t.server == here) {
            if let Some(s) = self.sessions.iter().find(|s| s.id == t.id) {
                t.title = s.title.clone();
                t.directory = s.directory.clone();
            }
        }
        if self.persists() {
            let (mut list, info): (Vec<_>, serde_json::Map<String, Value>) = self.tabs.iter().map(Tab::to_doc).fold((Vec::new(), serde_json::Map::new()), |(mut list, mut info), (tab, i)| {
                if !i.is_empty() {
                    info.insert(tab.key().encode(), i.to_json());
                }
                list.push(tab.to_json());
                (list, info)
            });
            list.extend(self.kernel.slots.get(&crate::restore::RESTORE).unread_tabs.iter().cloned());
            crate::windows::store::save(&self.window, "tabs", &Value::Array(list));
            crate::windows::store::save(&self.window, "tabs.info", &Value::Object(info));
        }
    }

    pub(crate) fn note_tab_titles(&mut self) {
        let here = crate::servers::runtime::active(self).clone();
        let stale = self.tabs.iter().filter(|t| t.kind == TabKind::Session && t.server == here).any(|t| {
            self.sessions.iter().find(|s| s.id == t.id).is_some_and(|s| s.title != t.title || s.directory != t.directory)
        });
        if stale {
            self.save_tabs();
        }
    }

    pub(crate) fn tab_visible(&self, tab: &Tab) -> bool {
        !crate::servers::registry::is_hidden(self, &tab.server)
    }

    pub(crate) fn set_server_hidden_tx(&mut self, key: &opencode_kit::servers::ServerKey, hidden: bool, tx: &mut Tx) {
        if hidden && !crate::servers::registry::can_hide(self, key) {
            return;
        }
        crate::projects::home::set_hidden(key, hidden);
        if hidden {
            self.leave_hidden_server(tx);
        }
    }

    pub(crate) fn leave_hidden_server(&mut self, tx: &mut Tx) {
        if self.previewed_tab().and_then(|uid| self.tab(uid)).is_some_and(|t| !self.tab_visible(t)) {
            self.clear_preview(tx);
        }
        let hidden_route = match &*self.route {
            Route::Session { server, .. } => crate::servers::registry::is_hidden(self, server),
            Route::Draft(id) => self.tabs.iter().any(|t| t.is_draft() && t.id == *id && !self.tab_visible(t)),
            Route::Home | Route::Automations => false,
        };
        if hidden_route {
            let next = self
                .gestures
                .home_return_tab
                .as_deref()
                .and_then(|uid| self.tabs.iter().find(|t| t.uid() == uid && self.tab_visible(t)).map(Tab::uid))
                .or_else(|| self.tabs.iter().rev().find(|t| self.tab_visible(t)).map(Tab::uid));
            match next {
                Some(uid) => self.select_tab(&uid, tx),
                None => self.go_home(tx),
            }
        }
        let active = crate::servers::runtime::active(self).clone();
        if crate::servers::registry::is_hidden(self, &active)
            && let Some(first) = crate::servers::registry::visible(self).first()
        {
            crate::servers::runtime::switch(self, &first.key());
        }
    }

    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.tabs.len() || to >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.save_tabs();
    }

    pub fn reorder_visible_tabs(&mut self, visible_indices: &[usize], from: usize, to: usize) {
        if from >= visible_indices.len() || to >= visible_indices.len() || from == to {
            return;
        }
        if visible_indices.len() == self.tabs.len() {
            self.move_tab(visible_indices[from], visible_indices[to]);
            return;
        }
        let mut slots = visible_indices.to_vec();
        slots.sort_unstable();
        let mut ordered: Vec<Tab> = visible_indices.iter().filter_map(|&i| self.tabs.get(i).cloned()).collect();
        if ordered.len() != visible_indices.len() {
            return;
        }
        let moved = ordered.remove(from);
        ordered.insert(to, moved);
        for (slot, tab) in slots.into_iter().zip(ordered) {
            if let Some(dest) = self.tabs.get_mut(slot) {
                *dest = tab;
            }
        }
        self.save_tabs();
    }

    pub fn root_of<'a>(&'a self, id: &'a str) -> &'a str {
        self.ancestors(id).last().unwrap_or(id)
    }

    pub fn tab_status(&self, id: &str) -> Option<TabStatus> {
        match self.tab(id) {
            Some(t) if !t.is_draft() => self.tab_status_of(t),
            _ => self.status_here(id),
        }
    }

    pub fn tab_status_of(&self, t: &Tab) -> Option<TabStatus> {
        if t.server != *crate::servers::runtime::active(self) {
            return self.checkout.snap(&t.server, &t.id);
        }
        self.status_here(&t.id)
    }

    fn status_here(&self, id: &str) -> Option<TabStatus> {
        let marks = self.marks(id);
        if marks.busy {
            return Some(TabStatus::Busy);
        }
        if self.route == Route::here(id.to_owned()) && !crate::session_menu::unread::manual(self, crate::servers::runtime::active(self), id) {
            return None;
        }
        if marks.attention {
            return Some(TabStatus::Attention);
        }
        let info = self.session(id).filter(|_| marks.unread)?;
        Some(if info.outcome.as_deref() == Some("failed") { TabStatus::Failed } else { TabStatus::Unread })
    }

    pub(crate) fn tab_at(&self, key: &str) -> Option<usize> {
        let here = crate::servers::runtime::active(self);
        self.tabs
            .iter()
            .position(|t| t.uid() == key)
            .or_else(|| self.tabs.iter().position(|t| t.id == key && (t.is_draft() || t.server == *here)))
            .or_else(|| self.tabs.iter().position(|t| t.id == key))
    }

    pub(crate) fn tab(&self, key: &str) -> Option<&Tab> {
        self.tab_at(key).map(|i| &self.tabs[i])
    }

    pub(crate) fn toggle_home(&mut self, tx: &mut Tx) -> bool {
        if self.project_navigation() {
            crate::view::home::browse::open(self, tx);
            return true;
        }
        if self.route == Route::Home && !self.settings_open() {
            if let Some(uid) = self.gestures.home_return_tab.take()
                && self.tabs.iter().any(|tab| tab.uid() == uid && self.tab_visible(tab))
            {
                self.select_tab(&uid, tx);
            }
            return false;
        }
        self.go_home(tx);
        true
    }

    pub(crate) fn toggle_sidebar(&mut self, tx: &mut Tx) -> bool {
        if !self.shows_sidebar() {
            return false;
        }
        if self.side_open()
            && let Some(crate::panels::EdgeFlightEffect::WakeAfter(after)) = self
                .kernel
                .slots
                .get_mut(&crate::panels::SIDE)
                .edge_flight
                .step(crate::panels::EdgeFlightEvent::Started { now: *self.clock })
        {
            tx.wake_after(after);
        }
        *self.sidebar_open = !*self.sidebar_open;
        let event = if *self.sidebar_open { crate::layout_state::PeekEvent::DockOpened } else { crate::layout_state::PeekEvent::DockClosed };
        self.peek_event(event, *self.clock);
        if self.peek_state().due().is_some() {
            tx.wake_after(std::time::Duration::from_secs_f64(crate::layout_state::PEEK_HANDOFF_TIMEOUT));
        }
        true
    }

    pub(crate) fn sidebar_shown_w(&self) -> f32 {
        if *self.sidebar_open && self.shows_sidebar() { *self.sidebar_w } else { 0.0 }
    }

    pub fn draft_dir(&self) -> &str {
        match &*self.route {
            Route::Draft(id) => self.tabs.iter().find(|t| t.id == *id).map_or(self.default_dir.as_str(), |t| t.directory.as_str()),
            _ => &self.default_dir,
        }
    }

    pub fn set_draft_dir(&mut self, dir: String) {
        if self.can_reveal_outside() && !dir.is_empty() {
            let _ = self.pinned_local_root(&dir);
        }
        crate::view::draft_location::picked(self, &dir);
        self.forget_new_worktree();
        self.note_destination(&dir, "default");
        let open = match &*self.route {
            Route::Draft(id) => self.tabs.iter_mut().find(|t| t.id == *id && t.directory != dir),
            _ => None,
        };
        if let Some(tab) = open {
            tab.directory = dir.clone();
            self.save_tabs();
        }
        *self.default_dir = dir;
    }

    pub(crate) fn uses_drafts_section(&self) -> bool {
        match self.tab_layout() {
            crate::layout_state::TabLayout::Inbox => true,
            crate::layout_state::TabLayout::Vertical => match self.settings.sidebar_organize.effective() {
                crate::settings::Organize::Recent => true,
                crate::settings::Organize::Consolidated => self.settings.navigation() == crate::settings::Navigation::List,
                _ => false,
            },
            _ => false,
        }
    }

    fn prune_empty_drafts(&mut self, keep: Option<&str>) {
        let stale: Vec<String> = self
            .tabs
            .iter()
            .filter(|t| t.is_draft() && keep != Some(t.id.as_str()) && !self.draft_has_content(&t.id))
            .map(|t| t.id.clone())
            .collect();
        if stale.is_empty() {
            return;
        }
        self.tabs.retain(|t| !stale.iter().any(|id| t.is_draft() && t.id == *id));
        for id in stale {
            self.forget_draft_history(&id);
            let r = self.kernel.slots.get_mut(&crate::restore::RESTORE);
            r.drafts.remove(&id);
            r.parked.remove(&id);
            self.kernel.slots.get_mut(&crate::add_menu::ADD_MENU).park(id, session_view::composer::mode::Mode::Normal);
        }
    }

    pub(crate) fn open_draft_tab(&mut self) -> String {
        let dir = (*self.default_dir).clone();
        let here = crate::servers::runtime::active(self).clone();
        let id = if self.uses_drafts_section() {
            let current_empty = match &*self.route {
                Route::Draft(id) if !self.draft_has_content(id) => {
                    self.tabs.iter().find(|t| t.is_draft() && t.id == *id && t.server == here).map(|t| t.id.clone())
                }
                _ => None,
            };
            self.prune_empty_drafts(current_empty.as_deref());
            if let Some(id) = current_empty {
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.is_draft() && t.id == id)
                    && tab.directory != dir
                {
                    tab.directory = dir.clone();
                    self.forget_new_worktree();
                }
                id
            } else {
                let id = tabs::draft_id();
                self.tabs.push(Tab::draft(id.clone(), dir.clone()));
                *self.route = Route::Draft(id.clone());
                id
            }
        } else {
            let id = tabs::draft_id();
            self.tabs.push(Tab::draft(id.clone(), dir.clone()));
            *self.route = Route::Draft(id.clone());
            id
        };
        let _ = self.show_draft();
        self.apply_default_destination();
        if let Some(pid) = self.project_at(&dir).map(|p| p.id.clone()) {
            self.touch_project(&pid);
        }
        self.composer.focused = self.fixture_run.stage.is_none() && !session_view::style::touch_controls();
        self.save_tabs();
        id
    }

    pub fn select_tab(&mut self, key: &str, tx: &mut Tx) {
        let Some(tab) = self.tab(key).cloned() else { return self.open(key, tx) };
        let changing = self.current_tab().as_deref() != Some(tab.uid().as_str());
        if changing && (tab.is_draft() || tab.server != *crate::servers::runtime::active(self)) {
            crate::shell::memory_reclaim::on_tab_switched(self);
        }
        crate::servers::runtime::switch(self, &tab.server);
        if !tab.is_draft() {
            return self.open(&tab.id, tx);
        }
        self.close_settings();
        self.close_picker(false);
        *self.opening = None;
        *self.route = Route::Draft(tab.id);
        let _ = self.show_draft();
        if !crate::auto_focus_composer(tx) {
            self.composer.focused = false;
        } else if self.fixture_run.stage.is_none() {
            self.search.focused = false;
            self.kernel.slots.get_mut(&crate::find::FIND).input.focused = false;
            self.kernel.slots.get_mut(&crate::panels::SIDE).focus.blur();
            crate::plugin_host::blur_fields(self);
            self.composer.focused = true;
            tx.focus("prompt", tx.focus_visible());
        }
        tx.settle();
    }

    pub(crate) fn promote_draft(&mut self, id: &str, directory: &str) -> Option<String> {
        let Route::Draft(draft) = (*self.route).clone() else { return None };
        let idx = self.tabs.iter().position(|t| t.id == draft)?;
        if self.tab_layout() == crate::layout_state::TabLayout::Inbox {
            self.tabs.remove(idx);
        } else {
            self.tabs[idx] = Tab::session(id, "", directory);
        }
        self.forget_draft_history(&draft);
        self.save_tabs();
        Some(draft)
    }

    pub(crate) fn demote_session(&mut self, id: &str, draft: &str, directory: &str) {
        let back = Tab::draft(draft, directory);
        match self.tabs.iter_mut().find(|t| t.id == id) {
            Some(tab) => *tab = back,
            None if self.route == Route::here(id.to_owned()) => self.tabs.push(back),
            None => return,
        }
        self.save_tabs();
    }

    pub fn close_tab(&mut self, key: &str, tx: &mut Tx) {
        tx.instant();
        let Some(i) = self.tab_at(key) else { return };
        crate::tabs::groups::remember_auto(self);
        let uid = self.tabs[i].uid();
        let shown = self.current_tab().as_deref() == Some(uid.as_str());
        let next_visible = if shown {
            crate::tabs::groups::next_visible_after_closing(self, &uid)
                .or_else(|| crate::tabs::sections::next_visible_after_closing(self, &uid))
        } else {
            None
        };
        let tab = self.tabs.remove(i);
        let (id, server, closed_session) = (tab.id.clone(), tab.server.clone(), tab.kind == TabKind::Session);
        match tab.kind {
            TabKind::Session => {
                crate::servers::runtime::with_server(self, &server, |s| s.forget_history(|s, x| s.root_of(x) == id));
                let prompted = crate::servers::runtime::with_server(self, &server, |s| s.prompted(&id)).unwrap_or(false);
                self.gestures.closed.push(ClosedTab { tab, index: i, prompted });
                *self.gestures.tab_closed_ms = Some(*self.now_ms);
            }
            TabKind::Draft if self.draft_has_content(&id) => {
                self.forget_draft_history(&id);
                if shown {
                    self.park_shown_draft();
                }
                let now = *self.now_ms;
                self.gestures.closed.push_draft(ClosedTab { tab, index: i, prompted: false }, now);
                *self.gestures.tab_closed_ms = Some(now);
                crate::undo::offer(self, opencode_i18n::t!("rune.undo.draftClosed"), crate::undo::Undoable::DraftTab { draft: id.clone() });
            }
            TabKind::Draft => {
                self.forget_draft_history(&id);
                let r = self.kernel.slots.get_mut(&crate::restore::RESTORE);
                r.drafts.remove(&id);
                r.parked.remove(&id);
                self.kernel.slots.get_mut(&crate::add_menu::ADD_MENU).park(id.clone(), session_view::composer::mode::Mode::Normal);
                if shown {
                    self.drop_shown_draft();
                }
            }
        }
        if shown {
            let fallback_next = self.tabs[i..]
                .iter()
                .find(|t| self.tab_visible(t))
                .or_else(|| self.tabs[..i].iter().rev().find(|t| self.tab_visible(t)))
                .map(Tab::uid);
            match next_visible.or(fallback_next) {
                Some(next) => self.select_tab(&next, tx),
                None => {
                    self.close_picker(false);
                    self.go_home(tx);
                    tx.blur();
                }
            }
        }
        if closed_session {
            crate::shell::memory_reclaim::on_tab_closed(self, &server, &id, shown);
            let still_open = self.tabs.iter().any(|t| !t.is_draft() && t.id == id)
                || matches!(&*self.route, Route::Session { id: rid, .. } if rid == &id);
            if !still_open {
                self.hibernate_browser_tabs_for_session(&id);
            }
        }
        self.save_tabs();
    }

    pub(crate) fn reopen_tab(&mut self, tx: &mut Tx) {
        let side = self.panel_session_id().and_then(|sid| self.kernel.slots.get(&crate::panels::SIDE).sessions.get(sid)).and_then(|s| s.closed.first()).map(|c| c.closed_ms);
        if side.is_some_and(|side| self.gestures.tab_closed_ms.is_none_or(|tab| side >= tab)) && self.reopen_closed_side_tab(None, tx) {
            return;
        }
        if self.tab_layout() == crate::layout_state::TabLayout::Inbox {
            return;
        }
        self.reopen_closed(None, false, tx);
    }

    pub(crate) fn reopen_closed(&mut self, target: Option<&str>, append: bool, tx: &mut Tx) {
        let visible: std::collections::BTreeSet<_> = crate::servers::registry::visible(self).into_iter().map(|e| e.key()).collect();
        let hidden = crate::projects::home::hidden();
        let Some(entry) = self.gestures.closed.take_skip(&self.tabs, target, |e| hidden.contains(&e.tab.server) && !visible.contains(&e.tab.server)) else { return };
        let at = if append { self.tabs.len() } else { entry.index.min(self.tabs.len()) };
        let (id, uid, draft) = (entry.tab.id.clone(), entry.tab.uid(), entry.tab.is_draft());
        crate::servers::runtime::switch(self, &entry.tab.server);
        self.tabs.insert(at, entry.tab);
        if draft { self.select_tab(&uid, tx) } else { self.open(&id, tx) }
        self.save_tabs();
    }

    pub(crate) fn put_back_closed(&mut self, target: &str) {
        let Some(entry) = self.gestures.closed.take(&self.tabs, Some(target)) else { return };
        let at = entry.index.min(self.tabs.len());
        self.tabs.insert(at, entry.tab);
        self.save_tabs();
    }

    fn prompted(&self, id: &str) -> bool {
        match self.transcripts.get(id) {
            Some(t) => t.messages.iter().any(|m| matches!(m, Message::User { .. })),
            None => self.session(id).is_some(),
        }
    }

    fn forget_draft_history(&mut self, draft: &str) {
        self.sync_history();
        self.nav.forget(|p| matches!(&p.route, Route::Draft(id) if id == draft));
    }

    pub(crate) fn tab_summaries(&self) -> Vec<opencode_runtime::TabSummary> {
        self.tabs.iter().map(Tab::summary).collect()
    }

    pub(crate) fn current_tab(&self) -> Option<String> {
        match &*self.route {
            Route::Draft(id) => self.tabs.iter().find(|t| t.id == *id).map(Tab::uid),
            Route::Session { id, server } => {
                let root = self.root_of(id);
                self.tabs.iter().find(|t| t.id == root && !t.is_draft() && t.server == *server).map(Tab::uid)
            }
            Route::Home | Route::Automations => None,
        }
    }

    pub(crate) fn nav_surface(&self) -> NavSurface {
        if self.narrow() {
            return NavSurface::Narrow;
        }
        if self.settings.new_navigation_enabled() {
            return match self.settings.new_navigation.mode {
                crate::settings::new_navigation::NavMode::Sessions => NavSurface::NewNavSessions,
                crate::settings::new_navigation::NavMode::Tabs => NavSurface::NewNavTabs,
            };
        }
        match self.tab_layout() {
            crate::layout_state::TabLayout::Inbox => NavSurface::Inbox,
            crate::layout_state::TabLayout::Vertical => match self.settings.sidebar_organize.effective() {
                crate::settings::Organize::Customize => NavSurface::Customize,
                crate::settings::Organize::Recent => NavSurface::Recent,
                crate::settings::Organize::Consolidated if self.settings.navigation() == crate::settings::Navigation::List => {
                    NavSurface::ConsolidatedList
                }
                crate::settings::Organize::Consolidated if crate::tabs::sections::on(self) => NavSurface::ConsolidatedSections,
                crate::settings::Organize::Consolidated => NavSurface::ConsolidatedTabs,
                crate::settings::Organize::List if crate::tabs::groups::on(self) => NavSurface::TabGroups,
                crate::settings::Organize::List | crate::settings::Organize::Projects if crate::tabs::sections::on(self) => NavSurface::Sections,
                crate::settings::Organize::List | crate::settings::Organize::Projects => NavSurface::PlainTabs,
            },
            crate::layout_state::TabLayout::Horizontal => {
                if self.settings.navigation_prototype() {
                    NavSurface::ConsolidatedTabs
                } else {
                    NavSurface::PlainTabs
                }
            }
        }
    }

    pub(crate) fn nav_order(&self) -> Vec<String> {
        let plain = || self.tabs.iter().filter(|t| self.tab_visible(t)).map(Tab::uid).collect::<Vec<_>>();
        match self.nav_surface() {
            NavSurface::Inbox => {
                let ui = self.kernel.slots.get(&crate::restore::RESTORE).inbox;
                let drafts = crate::view::inbox::draft_ids(self);
                self.inbox_order().visible_uids(ui, &drafts)
            }
            NavSurface::Customize => crate::view::sidebar::customized::visible_uids(self),
            NavSurface::Recent => crate::view::sidebar::recent::recent_visible_uids(self),
            NavSurface::ConsolidatedList => crate::view::sidebar::recent::consolidated_list_visible_uids(self),
            NavSurface::ConsolidatedSections => {
                let mut order = crate::tabs::pins::visible_uids(self);
                if let Some(rest) = crate::tabs::sections::visible_uids(self) {
                    extend_unique(&mut order, rest);
                }
                order
            }
            NavSurface::ConsolidatedTabs => {
                let mut order = crate::tabs::pins::visible_uids(self);
                let rest = match crate::tabs::auto_groups::groups(self) {
                    Some(groups) => crate::tabs::auto_groups::visible_uids(&groups, &self.tabs),
                    None => self
                        .tabs
                        .iter()
                        .filter(|t| self.tab_visible(t) && !crate::tabs::pins::holds(self, t))
                        .map(Tab::uid)
                        .collect(),
                };
                extend_unique(&mut order, rest);
                order
            }
            NavSurface::TabGroups => crate::tabs::groups::visible_uids(self).unwrap_or_else(plain),
            NavSurface::Sections => crate::tabs::sections::visible_uids(self).unwrap_or_else(plain),
            NavSurface::NewNavSessions => crate::shell::navigation::list::visible_uids(self),
            NavSurface::NewNavTabs => crate::shell::navigation::tabs::visible_uids(self),
            NavSurface::Narrow | NavSurface::PlainTabs => plain(),
        }
    }

    pub(crate) fn nav_current(&self) -> Option<String> {
        match (&*self.route, self.nav_surface()) {
            (_, NavSurface::Narrow) => self.current_tab(),
            (Route::Session { id, server }, NavSurface::Customize) if !self.settings_open() => {
                let here = crate::servers::runtime::active(self);
                if self.project_state.customize.show.subagents
                    && server == here
                    && self
                        .session(id)
                        .is_some_and(|i| i.parent.is_some() && i.archived.is_none() && !crate::view::is_automation(&i.title))
                {
                    return Some(tabs::session_uid(server, id));
                }
                Some(tabs::session_uid(server, self.root_of(id)))
            }
            (
                Route::Session { id, server },
                NavSurface::Inbox
                | NavSurface::Recent
                | NavSurface::ConsolidatedList
                | NavSurface::ConsolidatedSections
                | NavSurface::ConsolidatedTabs
                | NavSurface::NewNavSessions
                | NavSurface::NewNavTabs,
            ) if !self.settings_open() => Some(tabs::session_uid(server, self.root_of(id))),
            _ => self.current_tab(),
        }
    }

    fn resolve_session_uid(&self, uid: &str) -> Option<(opencode_kit::servers::ServerKey, String)> {
        if let Some(t) = self.tab(uid)
            && !t.is_draft()
        {
            return Some((t.server.clone(), t.id.clone()));
        }
        if (self.settings.navigation_prototype() || self.settings.new_navigation_enabled())
            && let Some(r) = crate::tabs::pins::visible_refs(self).into_iter().find(|r| r.uid() == uid)
        {
            return Some((r.server, r.session_id));
        }
        let here = crate::servers::runtime::active(self);
        self.sessions
            .iter()
            .chain(self.inbox_archived())
            .find(|s| tabs::session_uid(here, &s.id) == uid)
            .map(|s| (here.clone(), s.id.clone()))
    }

    fn nav_select(&mut self, id: &str, tx: &mut Tx) {
        if self.nav_surface() == NavSurface::Inbox {
            if self.tab(id).is_some_and(Tab::is_draft) {
                self.select_tab(id, tx);
            } else {
                self.open_inbox_session(id, tx);
            }
            return;
        }
        if self.tab(id).is_some() {
            self.select_tab(id, tx);
            return;
        }
        if let Some((server, sid)) = self.resolve_session_uid(id) {
            crate::servers::runtime::switch(self, &server);
            self.open(&sid, tx);
            return;
        }
        self.select_tab(id, tx);
    }

    pub(crate) fn select_nth(&mut self, n: usize, tx: &mut Tx) {
        if let Some(id) = self.nav_order().get(n).cloned() {
            self.nav_select(&id, tx);
            if self.nav_surface() == NavSurface::Inbox {
                crate::view::inbox::reveal(self, &id, tx);
            }
        }
    }

    pub(crate) fn select_adjacent(&mut self, offset: i32, tx: &mut Tx) {
        let order = self.nav_order();
        let order: Vec<&str> = order.iter().map(String::as_str).collect();
        let current = self.nav_current();
        if let Some(id) = shortcuts::adjacent(&order, current.as_deref(), offset, |_| true) {
            self.nav_select(&id, tx);
        }
    }

    pub(crate) fn select_unread(&mut self, offset: i32, tx: &mut Tx) {
        let order = self.nav_order();
        let Some(current) = self.nav_current().filter(|c| order.contains(c)) else { return };
        let order: Vec<&str> = order.iter().map(String::as_str).collect();
        let inbox_unread: Option<Vec<String>> = (self.nav_surface() == NavSurface::Inbox).then(|| {
            let ui = self.kernel.slots.get(&crate::restore::RESTORE).inbox;
            let unread = |e: &&crate::inbox_model::Entry<'_>| matches!(e.status, crate::inbox_model::InboxStatus::Done | crate::inbox_model::InboxStatus::Failed);
            self.inbox_sections().rows(ui).into_iter().filter(unread).map(|e| e.key()).collect()
        });
        let dot = |k: &str| match &inbox_unread {
            Some(unread) => unread.iter().any(|u| u == k),
            None => {
                let status = match self.tab(k) {
                    Some(t) if !t.is_draft() => self.tab_status_of(t),
                    Some(_) => None,
                    None => self.resolve_session_uid(k).and_then(|(server, sid)| {
                        if server == *crate::servers::runtime::active(self) {
                            self.status_here(&sid)
                        } else {
                            self.checkout.snap(&server, &sid)
                        }
                    }),
                };
                matches!(status, Some(TabStatus::Attention | TabStatus::Unread | TabStatus::Failed))
            }
        };
        if let Some(id) = shortcuts::adjacent(&order, Some(&current), offset, dot) {
            self.nav_select(&id, tx);
        }
    }
}