
use std::cell::Cell;
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use opencode_kernel::Slot;
use opencode_kit::model::Project;
use opencode_kit::servers::ServerKey;
use rune::Tracked;
use serde_json::json;

use crate::layout_state::TabLayout;
use crate::settings::TabGrouping;
use crate::tabs::{Tab, pins};
use crate::{App, TabStatus};

pub static AUTO_GROUPS: Slot<AutoGroups> = Slot::new();

const ROW: &str = "tabs.autoGroups";
const OTHER: &str = "other";

#[derive(Default)]
pub struct AutoGroups {
    pub collapsed: BTreeMap<String, bool>,
    checked: Cell<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Project,
    Server,
    Other,
}

pub struct Group {
    pub key: String,
    pub kind: Kind,
    pub server: Option<ServerKey>,
    pub spans_servers: bool,
    pub collapsed: bool,
    pub all: Vec<usize>,
    pub tabs: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Busy,
    Attention,
    Unread,
}

struct Item<'a> {
    index: usize,
    server: &'a ServerKey,
    project: Option<&'a str>,
}

fn build(grouping: TabGrouping, servers: usize, items: &[Item], collapsed: &BTreeMap<String, bool>, current: Option<usize>) -> Option<Vec<Group>> {
    if grouping == TabGrouping::None || (grouping == TabGrouping::Server && servers < 2) {
        return None;
    }
    let mut buckets: Vec<(String, Vec<&Item>)> = Vec::new();
    for item in items {
        let key = match (grouping, item.project) {
            (TabGrouping::Server, _) => format!("server:{}", item.server.as_str()),
            (_, Some(project)) => format!("project:{}\0{project}", item.server.as_str()),
            (_, None) => OTHER.to_owned(),
        };
        match buckets.iter_mut().find(|(k, _)| *k == key) {
            Some((_, rows)) => rows.push(item),
            None => buckets.push((key, vec![item])),
        }
    }
    buckets.sort_by_key(|(key, _)| key == OTHER);
    let groups = buckets
        .iter()
        .map(|(key, rows)| {
            let kind = match (key == OTHER, grouping) {
                (true, _) => Kind::Other,
                (false, TabGrouping::Server) => Kind::Server,
                (false, _) => Kind::Project,
            };
            let folded = kind != Kind::Other && collapsed.get(key).copied().unwrap_or(false);
            let all: Vec<usize> = rows.iter().map(|row| row.index).collect();
            Group {
                key: key.clone(),
                kind,
                server: (kind != Kind::Other).then(|| rows[0].server.clone()),
                spans_servers: kind == Kind::Project && buckets.iter().filter(|(k, others)| k != OTHER && others[0].project == rows[0].project).count() > 1,
                collapsed: folded,
                tabs: if folded { all.iter().copied().filter(|&i| Some(i) == current).collect() } else { all.clone() },
                all,
            }
        })
        .collect();
    Some(groups)
}

fn grouped_order(count: usize, groups: &[Group]) -> Vec<usize> {
    let grouped: Vec<usize> = groups.iter().filter(|g| g.kind != Kind::Other).flat_map(|g| g.all.iter().copied()).collect();
    let mut member = vec![false; count];
    for &i in &grouped {
        member[i] = true;
    }
    let mut next = grouped.into_iter();
    (0..count).map(|i| if member[i] { next.next().unwrap_or(i) } else { i }).collect()
}

pub fn project_of<'a>(s: &'a App, t: &'a Tab) -> Option<&'a Project> {
    if t.server != *crate::servers::runtime::active(s) {
        return s.checkout.project(&t.server, &t.id);
    }
    if t.is_draft() {
        return s.project_at(&t.directory);
    }
    match s.session(&t.id) {
        Some(info) => s.project_for_session(info),
        None if t.directory.is_empty() => None,
        None => s.project_at(&t.directory),
    }
}

fn grouped(s: &App, collapse: bool) -> Option<Vec<Group>> {
    let grouping = s.settings.tab_grouping();
    if grouping == TabGrouping::None {
        return None;
    }
    let servers = if grouping == TabGrouping::Server { crate::servers::registry::visible(s).len() } else { 0 };
    let items: Vec<Item> = s
        .tabs
        .iter()
        .enumerate()
        .filter(|(_, t)| s.tab_visible(t) && !pins::holds(s, t))
        .map(|(index, t)| Item { index, server: &t.server, project: project_of(s, t).map(|p| p.id.as_str()) })
        .collect();
    if !collapse {
        return build(grouping, servers, &items, &BTreeMap::new(), None);
    }
    let current = if s.settings_open() { None } else { s.current_tab().and_then(|uid| s.tab_at(&uid)) };
    build(grouping, servers, &items, &s.kernel.slots.get(&AUTO_GROUPS).collapsed, current)
}

pub fn groups(s: &App) -> Option<Vec<Group>> {
    if s.narrow() {
        return None;
    }
    grouped(s, s.tab_layout() != TabLayout::Horizontal)
}

pub fn visible_uids(groups: &[Group], tabs: &[Tab]) -> Vec<String> {
    groups
        .iter()
        .flat_map(|g| g.tabs.iter().copied())
        .filter_map(|i| tabs.get(i).map(Tab::uid))
        .collect()
}


pub fn mark(s: &App, g: &Group) -> Option<Mark> {
    if !g.collapsed {
        return None;
    }
    let here = crate::servers::runtime::active(s);
    let marks: Vec<Mark> = g
        .all
        .iter()
        .filter_map(|&i| s.tabs.get(i))
        .filter(|t| !t.is_draft())
        .filter_map(|t| {
            if t.server == *here && s.marks(&t.id).attention {
                return Some(Mark::Attention);
            }
            Some(match s.tab_status_of(t)? {
                TabStatus::Busy => Mark::Busy,
                TabStatus::Attention => Mark::Attention,
                TabStatus::Unread | TabStatus::Failed => Mark::Unread,
            })
        })
        .collect();
    [Mark::Busy, Mark::Attention, Mark::Unread].into_iter().find(|m| marks.contains(m))
}

pub fn restore(s: &mut App) {
    let ns = opencode_storage::window_namespace(&s.window.id);
    let collapsed: BTreeMap<String, bool> = crate::storage::json(&ns, ROW)
        .and_then(|v| v["collapsed"].as_object().map(|o| o.iter().filter_map(|(k, b)| Some((k.clone(), b.as_bool()?))).collect()))
        .unwrap_or_default();
    s.kernel.slots.get_mut(&AUTO_GROUPS).collapsed = collapsed;
}

pub fn toggle(s: &mut App, key: &str) {
    let collapsed = &mut s.kernel.slots.get_mut(&AUTO_GROUPS).collapsed;
    let next = !collapsed.get(key).copied().unwrap_or(false);
    collapsed.insert(key.to_owned(), next);
    if s.persists() {
        crate::windows::store::save(&s.window, ROW, &json!({ "collapsed": s.kernel.slots.get(&AUTO_GROUPS).collapsed }));
    }
}

fn inputs(s: &App) -> u64 {
    let mut h = DefaultHasher::new();
    (
        Tracked::version(&s.tabs),
        Tracked::version(&s.sessions),
        Tracked::version(&s.projects),
        Tracked::version(&s.settings),
        Tracked::version(&s.checkout),
        s.kernel.slots.version(&pins::PINS),
        crate::servers::runtime::version(),
    )
        .hash(&mut h);
    crate::servers::runtime::active(s).hash(&mut h);
    h.finish()
}

pub fn poll(s: &mut App) -> bool {
    if s.settings.tab_grouping() == TabGrouping::None {
        return false;
    }
    let seen = inputs(s);
    if s.kernel.slots.untracked(&AUTO_GROUPS).checked.replace(seen) == seen {
        return false;
    }
    let Some(groups) = grouped(s, false) else { return false };
    let order = grouped_order(s.tabs.len(), &groups);
    if order.iter().enumerate().all(|(at, &from)| at == from) {
        return false;
    }
    let tabs: Vec<Tab> = order.into_iter().map(|i| s.tabs[i].clone()).collect();
    *s.tabs = tabs;
    s.save_tabs();
    true
}