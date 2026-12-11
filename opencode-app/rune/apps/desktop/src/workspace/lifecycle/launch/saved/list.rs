
use std::collections::HashSet;

use opencode_kit::model::{BrowserGrant, Project, SessionInfo};
use serde_json::{Value, json};

use crate::App;

const GLOBAL: &str = "opencode.global.dat";
const KEY: &str = "rune.launch.list";
const VERSION: u64 = 1;
const SESSIONS: usize = crate::home_search::HOME_SESSION_LIMIT;
const ICON_MAX: usize = 4096;

#[derive(Debug)]
pub struct SavedList {
    sessions: HashSet<String>,
}

impl SavedList {
    pub(crate) fn retire(self, sessions: &mut Vec<SessionInfo>) {
        sessions.retain(|s| !self.sessions.contains(&s.id));
    }
}

pub(crate) fn restore(s: &mut App) -> bool {
    if !s.persists() || !crate::servers::runtime::active(s).is_sidecar() || !s.sessions.is_empty() || s.launch.saved_list.is_some() || !super::super::boot::reached() {
        return false;
    }
    let Some(saved) = crate::storage::json(GLOBAL, KEY).filter(|v| v["v"].as_u64() == Some(VERSION)) else { return false };
    let projects = opencode_kit::model::parse_projects(&saved["projects"]);
    let mut sessions = opencode_kit::model::parse_sessions(&saved["sessions"]);
    if sessions.is_empty() {
        return false;
    }
    sessions.iter_mut().for_each(|x| x.browser = BrowserGrant::Unread);
    rune::marks::mark("state.list");
    let ids = sessions.iter().map(|x| x.id.clone()).collect();
    *s.projects = projects;
    s.sessions_listed(sessions);
    let used = match &*s.source {
        crate::Source::Live { server, .. } => crate::tabs::load_projects(&server.base).unwrap_or_default(),
        crate::Source::Fixture => Vec::new(),
    };
    s.init_used_projects(Some(used));
    s.sort_projects();
    s.launch.saved_list = Some(SavedList { sessions: ids });
    true
}

pub(crate) fn save(s: &App) {
    let own = crate::servers::runtime::active(s);
    if !s.persists() || !own.is_sidecar() || s.launch.saved_list.is_some() || !matches!(s.launch.phase(own.as_str()), Some(super::super::Phase::Connected)) {
        return;
    }
    let tabs: HashSet<&str> = s.tabs.iter().filter(|t| !t.is_draft()).map(|t| t.id.as_str()).collect();
    let mut roots: Vec<&SessionInfo> = s.sessions.iter().filter(|x| x.parent.is_none() && x.archived.is_none()).collect();
    roots.sort_by_key(|x| (std::cmp::Reverse(s.recent_page.time(x)), &x.id));
    let newest: HashSet<&str> = roots.iter().take(SESSIONS).map(|x| x.id.as_str()).collect();
    let sessions: Vec<Value> = s.sessions.iter().filter(|x| newest.contains(x.id.as_str()) || tabs.contains(x.id.as_str())).map(session_json).collect();
    if sessions.is_empty() {
        return;
    }
    let projects: Vec<Value> = s.projects.iter().map(project_json).collect();
    let value = json!({ "v": VERSION, "projects": projects, "sessions": sessions });
    crate::storage::set_json(GLOBAL, KEY, &value);
}

fn session_json(x: &SessionInfo) -> Value {
    let mut time = json!({ "created": x.created, "updated": x.updated });
    for (key, at) in [("idle", x.idle), ("viewed", x.viewed), ("busy", x.busy), ("archived", x.archived)] {
        if let Some(at) = at {
            time[key] = at.into();
        }
    }
    let mut v = json!({
        "id": x.id,
        "projectID": x.project,
        "title": x.title,
        "location": { "directory": x.directory },
        "time": time,
        "model": { "id": x.model.id, "providerID": x.model.provider, "variant": x.model.variant },
        "cost": x.cost,
        "agent": x.agent,
    });
    if let Some(parent) = &x.parent {
        v["parentID"] = parent.as_str().into();
    }
    if let Some(outcome) = &x.outcome {
        v["outcome"] = outcome.as_str().into();
    }
    if let Some(message) = &x.revert {
        v["revert"] = json!({ "messageID": message });
    }
    if !x.metadata.is_null() {
        v["metadata"] = x.metadata.clone();
    }
    v
}

fn project_json(p: &Project) -> Value {
    let meta = opencode_kit::model::project_meta(&p.id);
    let small = |url: &str| if url.len() <= ICON_MAX { url } else { "" }.to_owned();
    let mut v = json!({
        "id": p.id,
        "worktree": p.directory,
        "time": { "active": p.active },
        "icon": { "url": small(&p.icon.url), "override": small(&p.icon.override_url), "color": p.icon.color },
        "sandboxes": opencode_kit::model::project_sandboxes(&p.id),
        "commands": { "start": meta.start },
    });
    if !meta.name.is_empty() {
        v["name"] = meta.name.into();
    }
    if opencode_kit::model::project_git(&p.id) {
        v["vcs"] = "git".into();
    } else if opencode_kit::project::directory_vcs(&p.directory) == Some(true) {
        v["vcs"] = "other".into();
    }
    v
}