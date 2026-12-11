
use std::collections::HashSet;

use opencode_kit::client::Request;
use opencode_kit::model::SessionInfo;

use crate::{App, Source};

impl App {
    pub fn session_cost(&self, id: &str) -> f64 {
        if self.sessions.len() >= crate::session_catalog::THRESHOLD {
            return self
                .kernel
                .slots
                .untracked(&crate::session_catalog::CATALOG)
                .lookup(&self.sessions, id)
                .map_or(0.0, |(_, cost)| cost);
        }
        let Some(info) = self.session(id) else { return 0.0 };
        if info.parent.is_some() {
            return info.cost;
        }
        let mut total = info.cost;
        let mut level = vec![id];
        for _ in 0..32 {
            let wide: HashSet<&str> = if level.len() > 8 { level.iter().copied().collect() } else { HashSet::new() };
            let member = |p: &str| if wide.is_empty() { level.contains(&p) } else { wide.contains(p) };
            let next: Vec<&SessionInfo> = self.sessions.iter().filter(|s| s.parent.as_deref().is_some_and(member)).collect();
            if next.is_empty() {
                break;
            }
            total += next.iter().map(|s| s.cost).sum::<f64>();
            level = next.iter().map(|s| s.id.as_str()).collect();
        }
        total
    }

    pub(crate) fn list_children(&self, id: &str) {
        if let Source::Live { requests: Some(r), .. } = &*self.source {
            r.send(Request::Children(id.to_owned())).ok();
        }
    }

    pub(crate) fn children_listed(&mut self, sessions: Vec<SessionInfo>) {
        for mut info in sessions {
            if rune::Tracked::untracked(&self.recent_page).would_record_info(&info) {
                self.recent_page.record_info(&info);
            }
            match self.sessions.iter_mut().find(|x| x.id == info.id) {
                Some(old) => {
                    info.viewed = info.viewed.max(old.viewed);
                    *old = info;
                }
                None => self.sessions.push(info),
            }
        }
    }

    pub(crate) fn usage_updated(&mut self, sid: &str, cost: Option<f64>) -> bool {
        let Some(cost) = cost else { return false };
        self.sessions.iter_mut().find(|s| s.id == sid).is_some_and(|s| std::mem::replace(&mut s.cost, cost) != cost)
    }
}