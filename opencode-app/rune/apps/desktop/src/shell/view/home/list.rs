
use std::collections::{HashMap, HashSet};

use opencode_kit::model::{Project, SessionInfo};
use opencode_i18n::t;
use rune::Tx;

use crate::App;

const AUTOMATIONS: &[(&str, &str)] = &[("flow:", "Flow")];

const LIMIT: usize = crate::home_search::HOME_SESSION_LIMIT;

pub(crate) fn automation(title: &str) -> Option<&'static str> {
    AUTOMATIONS.iter().find(|(prefix, _)| title.starts_with(prefix)).map(|(_, name)| *name)
}

pub(crate) fn is_automation(title: &str) -> bool {
    automation(title).is_some()
}

pub(crate) struct Fold<'a> {
    pub name: &'static str,
    pub sessions: Vec<&'a SessionInfo>,
    pub running: usize,
    pub total: usize,
}

pub(crate) struct Group<'a> {
    pub title: &'static str,
    pub day: usize,
    pub rows: Vec<&'a SessionInfo>,
    pub folds: Vec<Fold<'a>>,
}

impl Group<'_> {
    pub fn shown_ids(&self, open: bool) -> impl Iterator<Item = &str> {
        let folded = self.folds.iter().filter(move |_| open).flat_map(|f| f.sessions.iter());
        self.rows.iter().chain(folded).map(|s| s.id.as_str())
    }
}

pub(crate) use crate::home_search::HomeHold as Hold;

impl App {
    pub(crate) fn home_groups(&self, selected: Option<&Project>) -> Vec<Group<'_>> {
        if self.settings.navigation_prototype() && !self.search.text.trim().is_empty() {
            return self.home_groups_in(self.home_search_results(selected));
        }
        self.home_groups_in(self.home_roots(selected).collect())
    }

    fn home_groups_in<'a>(&'a self, roots: Vec<&'a SessionInfo>) -> Vec<Group<'a>> {
        let day = |ms: i64| {
            let t = rune::LocalTime::at(ms);
            (t.year, t.month, t.day)
        };
        let (today, yesterday) = (day(*self.now_ms), day(*self.now_ms - 86_400_000));
        let hold = self.kernel.slots.get(&crate::home_search::HOME_SEARCH).hold.at();
        let bucket = |ses: &SessionInfo| {
            if let Some(&(_, b)) = hold.and_then(|h| h.get(&ses.id)) {
                return b;
            }
            match day(self.recent_page.active_ms(ses)) {
                d if d == today => 0,
                d if d == yesterday => 1,
                _ => 2,
            }
        };
        let busy = self.busy_roots();
        let mut rows: [Vec<&SessionInfo>; 3] = Default::default();
        let mut folds: [Vec<Fold<'_>>; 3] = Default::default();
        let mut people = 0;
        for ses in roots {
            let b = bucket(ses);
            match automation(&ses.title) {
                None if people < LIMIT => {
                    people += 1;
                    rows[b].push(ses);
                }
                None => {}
                Some(name) => {
                    let idx = match folds[b].iter().position(|f| f.name == name) {
                        Some(i) => i,
                        None => {
                            folds[b].push(Fold { name, sessions: vec![], running: 0, total: 0 });
                            folds[b].len() - 1
                        }
                    };
                    let fold = &mut folds[b][idx];
                    fold.total += 1;
                    fold.running += busy.contains(ses.id.as_str()) as usize;
                    fold.sessions.push(ses);
                }
            }
        }
        if let Some(h) = hold {
            let place = |ses: &&SessionInfo| h.get(&ses.id).map_or(usize::MAX, |&(at, _)| at);
            for list in rows.iter_mut().chain(folds.iter_mut().flat_map(|f| f.iter_mut().map(|f| &mut f.sessions))) {
                list.sort_by_key(place);
            }
        }
        for fold in folds.iter_mut().flatten() {
            fold.sessions.truncate(LIMIT);
        }
        let rest = if rows[0].is_empty() && folds[0].is_empty() && rows[1].is_empty() && folds[1].is_empty() {
            t!("sidebar.project.recentSessions")
        } else {
            t!("home.sessions.group.older")
        };
        let titles = [t!("home.sessions.group.today"), t!("home.sessions.group.yesterday"), rest];
        rows.into_iter()
            .zip(folds)
            .zip(titles)
            .enumerate()
            .filter(|(_, ((rows, folds), _))| !rows.is_empty() || !folds.is_empty())
            .map(|(day, ((rows, folds), title))| Group { title, day, rows, folds })
            .collect()
    }

    fn busy_roots(&self) -> HashSet<&str> {
        let inboxes = self.inboxes.iter().filter(|(_, i)| !i.items.is_empty() || i.compaction.is_some()).map(|(id, _)| id);
        self.running.iter().chain(inboxes).map(|id| self.root_of(id)).collect()
    }

    pub(crate) fn hold_home_order(&mut self, inside: bool, tx: &mut Tx) {
        let cur = std::mem::take(&mut self.kernel.slots.get_mut(&crate::home_search::HOME_SEARCH).hold);
        let next = match cur {
            Hold::Holding { at } | Hold::Leaving { at } if inside => Hold::Holding { at },
            Hold::Holding { at } | Hold::Leaving { at } => Hold::Leaving { at },
            Hold::Free if inside => Hold::Holding { at: self.home_order() },
            Hold::Free => Hold::Free,
        };
        self.kernel.slots.get_mut(&crate::home_search::HOME_SEARCH).hold = next;
        if !inside {
            tx.wake_after(std::time::Duration::ZERO);
        }
        tx.live_only();
    }

    fn home_order(&self) -> HashMap<String, (usize, usize)> {
        let selected = self.home_selected();
        let mut at = HashMap::new();
        for group in self.home_groups(selected) {
            for ses in group.rows.iter().chain(group.folds.iter().flat_map(|f| &f.sessions)) {
                let n = at.len();
                at.insert(ses.id.clone(), (n, group.day));
            }
        }
        at
    }

    pub(crate) fn toggle_home_automations(&mut self) {
        let r = self.kernel.slots.get_mut(&crate::restore::RESTORE);
        r.inbox.home_automations = !r.inbox.home_automations;
    }
}