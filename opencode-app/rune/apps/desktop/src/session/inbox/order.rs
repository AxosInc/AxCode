
use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use opencode_kit::servers::ServerKey;
use rune::Tracked;

use crate::App;
use crate::inbox_model::{Entry, RECENT_LIMIT, Sections};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Current,
    Needs,
    Recent,
    Working,
    Archived,
}

impl Group {
    pub const ALL: [Group; 5] = [Group::Current, Group::Needs, Group::Recent, Group::Working, Group::Archived];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Folds {
    pub recent: bool,
    pub working: bool,
    pub archived: bool,
}

impl From<crate::restore::InboxUi> for Folds {
    fn from(ui: crate::restore::InboxUi) -> Folds {
        Folds { recent: ui.recent_expanded, working: ui.working_expanded, archived: ui.archived_expanded }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub server: ServerKey,
    pub id: String,
    pub directory: String,
    pub working: bool,
    pub key: String,
}

impl Shown {
    pub fn uid(&self) -> &str {
        self.key.strip_prefix("ib-").unwrap_or(&self.key)
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Order {
    pub rows: Vec<Shown>,
    pub groups: [Range<usize>; 5],
    pub pinned: usize,
    pub more: bool,
    pub open: Option<usize>,
    pub selected_working: Option<usize>,
    pub selected_archived: Option<usize>,
    pub generation: u64,
}

impl Order {
    pub fn group(&self, g: Group) -> &[Shown] {
        &self.rows[self.groups[g as usize].clone()]
    }

    pub fn shows(&self, g: Group, folds: Folds) -> Vec<usize> {
        let range = self.groups[g as usize].clone();
        match g {
            Group::Recent if !folds.recent => range.take(self.pinned + RECENT_LIMIT).collect(),
            Group::Working if !folds.working => self.selected_working.into_iter().collect(),
            Group::Archived if !folds.archived => self.selected_archived.into_iter().collect(),
            Group::Current => {
                let folded = |at: &usize| !self.shows(Group::Recent, folds).contains(at) && !self.shows(Group::Archived, folds).contains(at);
                range.chain(self.open.filter(folded)).collect()
            }
            _ => range.collect(),
        }
    }

    pub fn visible_uids(&self, ui: crate::restore::InboxUi, drafts: &[String]) -> Vec<String> {
        let folds = Folds::from(ui);
        let mut out = Vec::with_capacity(drafts.len() + self.rows.len());
        out.extend(drafts.iter().cloned());
        let mut push_group = |g: Group| {
            out.extend(self.shows(g, folds).into_iter().map(|at| self.rows[at].uid().to_owned()));
        };
        push_group(Group::Current);
        push_group(Group::Needs);
        push_group(Group::Recent);
        match ui.working_placement {
            crate::restore::WorkingPlacement::Inline => {
                push_group(Group::Working);
                push_group(Group::Archived);
            }
            crate::restore::WorkingPlacement::Shelf => {
                push_group(Group::Archived);
                push_group(Group::Working);
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    fn of(app: &App, sections: &Sections<'_>) -> Order {
        let mut rows = Vec::new();
        let mut groups: [Range<usize>; 5] = Default::default();
        for (g, entries) in [&sections.current, &sections.needs, &sections.recent, &sections.working, &sections.archived].into_iter().enumerate() {
            let start = rows.len();
            rows.extend(entries.iter().map(shown));
            groups[g] = start..rows.len();
        }
        let open = [(Group::Recent, &sections.recent), (Group::Archived, &sections.archived)]
            .into_iter()
            .find_map(|(g, entries)| entries.iter().position(|e| app.inbox_selected(e)).map(|k| groups[g as usize].start + k));
        let selected_working = sections
            .working
            .iter()
            .position(|e| app.inbox_selected(e))
            .map(|k| groups[Group::Working as usize].start + k);
        let selected_archived = sections
            .archived
            .iter()
            .position(|e| app.inbox_selected(e))
            .map(|k| groups[Group::Archived as usize].start + k);
        GENERATION.set(GENERATION.get() + 1);
        Order { rows, groups, pinned: sections.pinned, more: sections.more, open, selected_working, selected_archived, generation: GENERATION.get() }
    }
}

pub fn inbox_successor(keys: &[String], key: &str, available: impl Fn(&str) -> bool) -> Option<String> {
    let index = keys.iter().position(|k| k == key)?;
    keys[index + 1..]
        .iter()
        .find(|k| available(k))
        .or_else(|| keys[..index].iter().rev().find(|k| available(k)))
        .cloned()
}

fn shown(e: &Entry<'_>) -> Shown {
    Shown { server: e.server.clone(), id: e.session.id.clone(), directory: e.session.directory.clone(), working: e.status == crate::inbox_model::InboxStatus::Working, key: format!("ib-{}", e.key()) }
}

thread_local! {
    static GENERATION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}


#[derive(Default)]
pub struct Kept(RefCell<Option<(u64, Rc<Order>)>>);

impl App {
    pub(crate) fn record_inbox_shown(&mut self) {
        if self.tab_layout() != crate::layout_state::TabLayout::Inbox {
            return;
        }
        let Some(current) = self.nav_current() else { return };
        let keys = self.nav_order();
        if !keys.contains(&current) {
            return;
        }
        let (server, sid) = self.inbox_target(&current);
        let archived = if server == *crate::servers::runtime::active(self) {
            self.session(&sid).is_some_and(|s| s.archived.is_some()) || self.inbox_archived().iter().any(|a| a.id == sid)
        } else {
            self.sidebar_inbox.servers.iter().find(|(s, _)| s == &server).is_some_and(|(_, rows)| rows.iter().any(|r| r.session.id == sid && r.session.archived.is_some()))
                || self.sidebar_inbox.archives.get(&server).is_some_and(|a| a.list.iter().any(|s| s.id == sid))
        };
        if archived && self.sidebar_inbox.shown.as_ref().is_some_and(|(k, _)| k == &current) {
            return;
        }
        self.sidebar_inbox.shown = Some((current, keys));
        let card_order = super::focus::visible_card_keys(self);
        self.sidebar_inbox.focus.note_order(card_order);
    }

    pub(crate) fn pick_inbox_successor(&self, server: &ServerKey, gone: &[String]) -> Option<String> {
        if self.tab_layout() != crate::layout_state::TabLayout::Inbox {
            return None;
        }
        let (shown_key, shown_keys) = self.sidebar_inbox.shown.as_ref()?;
        let is_gone = |k: &str| {
            let (s, id) = self.inbox_target(k);
            s == *server && gone.iter().any(|g| g == &id)
        };
        if !is_gone(shown_key) {
            return None;
        }
        let visible: std::collections::HashSet<String> = self.nav_order().into_iter().collect();
        inbox_successor(shown_keys, shown_key, |k| {
            visible.contains(k) && !is_gone(k) && !self.tab(k).is_some_and(crate::tabs::Tab::is_draft)
        })
    }

    pub(crate) fn on_server_inbox_removed(&mut self, server: &ServerKey, id: &str, deleted: &[String], archived: bool, tx: &mut rune::Tx) -> bool {
        if self.tab_layout() != crate::layout_state::TabLayout::Inbox {
            return false;
        }
        let open_gone = matches!(
            &*self.route,
            crate::Route::Session { id: open, server: on } if on == server && (open == id || deleted.iter().any(|d| d == open) || self.root_of(open) == id)
        );
        let tab = self.tabs.iter().find(|t| t.is(server, id) && !t.is_draft()).map(crate::tabs::Tab::uid);
        if !open_gone {
            if let Some(uid) = tab {
                self.close_tab(&uid, tx);
            }
            return false;
        }
        let single = [id.to_owned()];
        let gone = if deleted.is_empty() { &single[..] } else { deleted };
        if let Some(next) = self.pick_inbox_successor(server, gone) {
            self.open_inbox_session(&next, tx);
            if let Some(uid) = tab {
                self.close_tab(&uid, tx);
            } else {
                self.tabs.retain(|t| t.is_draft() || !t.is(server, id));
                self.save_tabs();
            }
            return true;
        }
        if archived {
            if let Some(uid) = tab {
                self.close_tab(&uid, tx);
            } else {
                self.go_home(tx);
            }
            return true;
        }
        false
    }

    pub fn inbox_order(&self) -> Rc<Order> {
        let key = self.inbox_order_key();
        if let Some((k, order)) = &*self.sidebar_inbox.order.0.borrow()
            && *k == key
        {
            return order.clone();
        }
        let order = Rc::new(Order::of(self, &self.inbox_sections_with(true, true)));
        *self.sidebar_inbox.order.0.borrow_mut() = Some((key, order.clone()));
        order
    }

    fn inbox_order_key(&self) -> u64 {
        let mut h = DefaultHasher::new();
        (
            Tracked::version(&self.sessions),
            Tracked::version(&self.recent_page),
            Tracked::version(&self.running),
            Tracked::version(&self.requests),
            Tracked::version(&self.pending),
            self.kernel.slots.version(&crate::permission::PERMISSION_SENT),
            Tracked::version(&self.inboxes),
            Tracked::version(&self.projects),
            Tracked::version(&self.settings),
            self.kernel.slots.version(&crate::settings::SETTINGS_SCREEN),
            Tracked::version(&self.route),
            self.kernel.slots.version(&crate::session_menu::MENUS),
        )
            .hash(&mut h);
        self.kernel.slots.version(&crate::tabs::pins::PINS).hash(&mut h);
        self.kernel.slots.get(&crate::restore::RESTORE).inbox_server_cutoffs.hash(&mut h);
        crate::servers::runtime::active(self).hash(&mut h);
        crate::servers::runtime::version().hash(&mut h);
        let inbox = &*self.sidebar_inbox;
        inbox.asked.len().hash(&mut h);
        inbox.asked.iter().fold(0u64, |acc, kv| {
            let mut one = DefaultHasher::new();
            kv.hash(&mut one);
            acc ^ one.finish()
        }).hash(&mut h);
        self.inbox_archived().iter().map(|a| (&a.id, &a.title, a.archived)).for_each(|a| a.hash(&mut h));
        inbox.other_servers_hash(&mut h);
        h.finish()
    }
}