
#![forbid(unsafe_code)]

pub mod home;
pub mod host;
pub mod import;
pub mod jobs;
pub mod remote_picker;
pub mod sidebar;

use std::collections::{BTreeMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use opencode_kit::client::{DEFAULT_SERVER, Write};
use opencode_kit::model::{LocationInfo, Project, ProjectIcon, SessionInfo};
use opencode_kit::path;
use opencode_kit::servers::ServerKey;
use rune::{FileDialogOptions, Tx};
use serde_json::{Map, Value, json};

pub use host::{
    DefaultSelection, FileDialogDone, FolderDialogDone, ListedServer, ProjectsHost, TabSummary, on_server,
};
pub use jobs::{ProjectsJob, ProjectsReply, RemoteRequest, apply_reply, execute_import, execute_job, execute_remote};

use host::storage_update_host;

pub const REMOTE_PICKER_OVERLAY_ID: &str = "dialog.remote_picker";

#[derive(Default)]
pub struct ProjectsState {
    pub used: Vec<String>,
    pub home_menu_open: bool,
    pub trigger_w: f32,
    pub import: import::Import,
    opened: u32,
    pub organize_collapsed: bool,
    pub organize_expanded: HashSet<String>,
    pub organize_order: BTreeMap<String, Vec<String>>,
    pub customize: sidebar::Customize,
    pub recent: sidebar::Recent,
}

impl ProjectsState {
    pub fn home_sync_stamp(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.used.hash(&mut h);
        self.organize_order.hash(&mut h);
        self.organize_expanded.len().hash(&mut h);
        let mut expanded_xor = 0u64;
        for k in &self.organize_expanded {
            let mut eh = DefaultHasher::new();
            k.hash(&mut eh);
            expanded_xor ^= eh.finish();
        }
        expanded_xor.hash(&mut h);
        h.finish()
    }

    pub fn sorted_organize_expanded(&self) -> Vec<&String> {
        let mut ids: Vec<&String> = self.organize_expanded.iter().collect();
        ids.sort();
        ids
    }

    pub fn organize_json(&self) -> Value {
        let expanded: Map<String, Value> = self
            .sorted_organize_expanded()
            .into_iter()
            .map(|k| (k.clone(), Value::Bool(true)))
            .collect();
        json!({ "projectsCollapsed": self.organize_collapsed, "expanded": expanded, "order": self.organize_order })
    }

    pub fn restore_organize(&mut self, v: &Value) {
        let strings = |v: &Value| {
            v.as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| Some(s.as_str()?.to_owned()))
                .collect::<Vec<_>>()
        };
        let own = ServerKey::SIDECAR;
        self.organize_collapsed = v["projectsCollapsed"].as_bool().unwrap_or(false);
        self.organize_expanded = match &v["expanded"] {
            Value::Object(m) => m.iter().filter(|(_, on)| on.as_bool() == Some(true)).map(|(k, _)| k.clone()).collect(),
            list => strings(list).into_iter().map(|id| format!("{own}:{id}")).collect(),
        };
        self.organize_order = match &v["order"] {
            Value::Object(m) => m.iter().map(|(k, ids)| (k.clone(), strings(ids))).collect(),
            Value::Array(_) => std::iter::once((own.to_owned(), strings(&v["order"]))).collect(),
            _ => BTreeMap::new(),
        };
    }
}

pub fn clean_dir(raw: &str) -> String {
    path::trim(raw.trim()).to_owned()
}

pub fn folder_name(dir: &str) -> String {
    Some(path::basename(dir)).filter(|n| !n.is_empty()).unwrap_or(dir).to_owned()
}

fn synthetic_project_id(dir: &str) -> String {
    let mut h = DefaultHasher::new();
    dir.hash(&mut h);
    format!("local_{:016x}", h.finish())
}

fn used_projects_scope(host: &dyn ProjectsHost, server_base: &str) -> String {
    let active = host.active_server();
    if !active.is_sidecar() {
        return active.scope().to_string();
    }
    let own = host.own_server_base();
    let key = if own.as_deref() == Some(server_base) || server_base == DEFAULT_SERVER {
        ServerKey::sidecar()
    } else {
        ServerKey::new(server_base)
    };
    key.scope().to_string()
}

pub fn load_used_projects(host: &dyn ProjectsHost, server_base: &str) -> Option<Vec<String>> {
    let v = host.storage_read_json(home::GLOBAL, "server")?;
    let list = v["usedProjectIDs"].get(used_projects_scope(host, server_base))?.as_array()?;
    Some(list.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
}

pub fn init_used_projects(host: &mut dyn ProjectsHost, saved: Option<Vec<String>>) {
    let mut seen = HashSet::new();
    let mut used = Vec::new();
    fn push(seen: &mut HashSet<String>, used: &mut Vec<String>, id: &str) {
        if !id.is_empty() && seen.insert(id.to_owned()) {
            used.push(id.to_owned());
        }
    }
    if let Some(ids) = saved {
        for id in ids {
            push(&mut seen, &mut used, &id);
        }
    } else {
        let h: &dyn ProjectsHost = host;
        let tab_projects: Vec<String> = h
            .tabs()
            .iter()
            .filter_map(|t| {
                h.session(&t.id)
                    .and_then(|s| project_for_session(h, s))
                    .or_else(|| project_at(h, &t.directory))
                    .map(|p| p.id.clone())
            })
            .collect();
        for id in tab_projects {
            push(&mut seen, &mut used, &id);
        }
        let session_projects: Vec<String> = h
            .sessions()
            .iter()
            .filter_map(|s| project_for_session(h, s).map(|p| p.id.clone()))
            .collect();
        for id in session_projects {
            push(&mut seen, &mut used, &id);
        }
        if used.is_empty() {
            let all: Vec<String> = h.projects().iter().map(|p| p.id.clone()).collect();
            for id in all {
                push(&mut seen, &mut used, &id);
            }
        }
    }
    host.project_state_mut().used = used;
}

pub fn touch_project(host: &mut dyn ProjectsHost, id: &str) {
    if id.is_empty() {
        return;
    }
    let now = host.now_ms();
    if let Some(p) = host.projects_mut().iter_mut().find(|p| p.id == id) {
        p.active = p.active.max(now);
    }
    let used = &mut host.project_state_mut().used;
    used.retain(|x| x != id);
    used.insert(0, id.to_owned());
    save_used_projects(host);
}

pub fn save_used_projects(host: &mut dyn ProjectsHost) {
    let Some(base) = host.live_server().map(|s| s.base.clone()) else { return };
    if !host.persists() {
        return;
    }
    let scope = used_projects_scope(host, &base);
    let ids = host.project_state().used.clone();
    storage_update_host(host, home::GLOBAL, "server", |m| {
        let used = m.entry("usedProjectIDs").or_insert_with(|| Value::Object(Map::new()));
        if let Some(used) = used.as_object_mut() {
            used.insert(scope, json!(ids));
        }
    });
}

pub fn unique_projects(host: &dyn ProjectsHost) -> Vec<&Project> {
    let mut by_activity: Vec<&Project> = host.projects().iter().collect();
    by_activity.sort_by_key(|p| std::cmp::Reverse(p.active));
    let mut seen_dirs = HashSet::new();
    by_activity
        .into_iter()
        .filter(|p| seen_dirs.insert(opencode_servers::home::same_directory_key(&p.directory)))
        .collect()
}

pub fn used_projects(host: &dyn ProjectsHost) -> Vec<&Project> {
    let projects = host.projects();
    let used_dirs: HashSet<String> = host
        .project_state()
        .used
        .iter()
        .filter_map(|id| projects.iter().find(|p| &p.id == id))
        .map(|p| opencode_servers::home::same_directory_key(&p.directory))
        .collect();
    unique_projects(host)
        .into_iter()
        .filter(|p| used_dirs.contains(&opencode_servers::home::same_directory_key(&p.directory)))
        .collect()
}

pub fn last_used_project(host: &dyn ProjectsHost) -> Option<&Project> {
    let projects = host.projects();
    host.project_state().used.iter().find_map(|id| projects.iter().find(|p| &p.id == id))
}

pub fn organized_projects(host: &dyn ProjectsHost) -> Vec<&Project> {
    let used = used_projects(host);
    let active = host.active_server();
    let order = host.project_state().organize_order.get(active.as_str()).map_or(&[][..], Vec::as_slice);
    let mut list: Vec<&Project> = order.iter().filter_map(|id| used.iter().find(|p| &p.id == id).copied()).collect();
    list.extend(used.iter().filter(|p| !order.contains(&p.id)).copied());
    list
}

pub fn other_projects(host: &dyn ProjectsHost) -> Vec<&Project> {
    let used_dirs: HashSet<String> = used_projects(host).into_iter().map(|p| opencode_servers::home::same_directory_key(&p.directory)).collect();
    let mut seen = HashSet::new();
    host.projects()
        .iter()
        .filter(|p| {
            let d = opencode_servers::home::same_directory_key(&p.directory);
            !used_dirs.contains(&d) && seen.insert(d)
        })
        .collect()
}

pub fn hide_project(host: &mut dyn ProjectsHost, id: &str, tx: &mut Tx) {
    tx.instant();
    let dir = host.project(id).map(|p| opencode_servers::home::same_directory_key(&p.directory));
    let active_server = host.active_server();
    let was_selected = dir.as_deref().is_some_and(|d| {
        let sel = home::selection(host);
        sel.server.as_ref() == Some(&active_server)
            && sel.directory.as_deref().is_some_and(|sd| opencode_servers::home::same_directory_key(sd) == d)
    });
    let drop_ids: HashSet<String> = host
        .projects()
        .iter()
        .filter(|p| p.id == id || dir.as_deref().is_some_and(|d| opencode_servers::home::same_directory_key(&p.directory) == d))
        .map(|p| p.id.clone())
        .collect();
    {
        let st = host.project_state_mut();
        st.used.retain(|x| !drop_ids.contains(x) && x != id);
        st.home_menu_open = false;
    }
    save_used_projects(host);
    if was_selected {
        home::focus(host, &active_server);
    }
}

pub fn toggle_home_project(host: &mut dyn ProjectsHost, id: &str, tx: &mut Tx) {
    tx.instant();
    let server = host.active_server();
    if let Some(dir) = host.project(id).map(|p| p.directory.clone()) {
        home::toggle(host, &server, &dir);
    }
    host.project_state_mut().home_menu_open = false;
}

pub fn clear_home_project(host: &mut dyn ProjectsHost, tx: &mut Tx) {
    tx.instant();
    let server = home::server(host);
    home::focus(host, &server);
    host.project_state_mut().home_menu_open = false;
}

pub fn project_at<'a>(host: &'a dyn ProjectsHost, dir: &str) -> Option<&'a Project> {
    project_exactly_at(host, dir, "").or_else(|| project_containing(host, dir))
}

pub fn project_for_session<'a>(host: &'a dyn ProjectsHost, s: &SessionInfo) -> Option<&'a Project> {
    project_for_session_in(host, s, &s.directory)
}

pub fn project_for_session_in<'a>(host: &'a dyn ProjectsHost, s: &SessionInfo, dir: &str) -> Option<&'a Project> {
    let by_id = || (!s.project.is_empty() && s.project != "global").then(|| host.project(&s.project)).flatten();
    project_exactly_at(host, dir, &s.project)
        .or_else(by_id)
        .or_else(|| project_containing(host, dir))
}

fn project_exactly_at<'a>(host: &'a dyn ProjectsHost, dir: &str, id: &str) -> Option<&'a Project> {
    let dir = path::trim(dir.trim());
    if dir.is_empty() {
        return None;
    }
    let at = |p: &&Project| path::same(path::trim(&p.directory), dir) || host.has_worktree_at(p, dir);
    host.project(id).filter(at).or_else(|| host.projects().iter().find(at))
}

fn project_containing<'a>(host: &'a dyn ProjectsHost, dir: &str) -> Option<&'a Project> {
    let dir = clean_dir(dir);
    host.projects()
        .iter()
        .filter(|p| p.id != "global" && path::contains(&p.directory, &dir))
        .max_by_key(|p| p.directory.len())
}

pub fn open_project_dialog(host: &mut dyn ProjectsHost, tx: &mut Tx) {
    tx.instant();
    let restore_composer = host.before_open_project_dialog();
    host.project_state_mut().home_menu_open = false;
    let options = FileDialogOptions { title: opencode_i18n::t!("command.project.open").into(), ..Default::default() };
    host.open_folder_dialog(
        options,
        tx,
        Box::new(move |h, result, tx| match result {
            Ok(Some(path)) => open_project_dir(h, &path.to_string_lossy(), true, tx),
            Ok(None) => {
                if restore_composer {
                    h.restore_composer_focus();
                }
            }
            Err(e) => h.toast_fail(opencode_i18n::t!("rune.status.folderPickerFailed"), &e),
        }),
    );
}

pub fn open_project_dir(host: &mut dyn ProjectsHost, raw_dir: &str, start_session: bool, tx: &mut Tx) {
    let dir = clean_dir(raw_dir);
    if dir.is_empty() {
        return;
    }
    host.set_draft_dir(dir.clone());
    if host.is_live() && !host.is_stage() {
        if host.write_server(Write::OpenProject { directory: dir, start_session }) {
            host.set_status("Opening project…".into());
        }
        return;
    }
    tx.instant();
    let id = ensure_local_project(host, &dir, None);
    touch_project(host, &id);
    host.sort_projects();
    if start_session {
        let ses = make_fixture_session(host, &id, &dir);
        let sid = ses.id.clone();
        host.ensure_transcript(&sid);
        if let Some(sessions) = host.sessions_mut() {
            sessions.insert(0, ses);
        }
        host.sort_projects();
        host.open_session_now(&sid, tx);
    }
}

pub fn apply_project_opened(
    host: &mut dyn ProjectsHost,
    location: LocationInfo,
    projects: Vec<Project>,
    session: Option<SessionInfo>,
    tx: &mut Tx,
) {
    tx.instant();
    *host.projects_mut() = projects;
    let dir = clean_dir(if location.directory.is_empty() { &location.project_directory } else { &location.directory });
    let root = clean_dir(if location.canonical.is_empty() { &dir } else { &location.canonical });
    let project_id = if !location.project_id.is_empty()
        && location.project_id != "global"
        && host.projects().iter().any(|p| p.id == location.project_id)
    {
        location.project_id.clone()
    } else {
        ensure_local_project(host, if root == "/" { &dir } else { &root }, Some(&location.project_id))
    };
    if !dir.is_empty() {
        host.set_draft_dir(dir.clone());
    }
    touch_project(host, &project_id);
    let server_label = host
        .live_server()
        .map(|s| s.base.trim_start_matches("http://").to_owned())
        .unwrap_or_else(|| DEFAULT_SERVER.trim_start_matches("http://").to_owned());
    host.set_status(format!("Live · {server_label}"));
    if let Some(mut info) = session {
        if info.project.is_empty() || info.project == "global" {
            info.project.clone_from(&project_id);
        }
        if info.directory.is_empty() {
            info.directory = dir;
        }
        let sid = info.id.clone();
        host.ensure_transcript(&sid);
        if let Some(sessions) = host.sessions_mut() {
            match sessions.iter_mut().find(|s| s.id == sid) {
                Some(old) => *old = info,
                None => sessions.insert(0, info),
            }
        }
        host.sort_projects();
        host.open_session_now(&sid, tx);
    } else {
        host.sort_projects();
    }
}

pub fn refresh_projects(host: &dyn ProjectsHost) {
    host.request_projects();
}

fn ensure_local_project(host: &mut dyn ProjectsHost, dir: &str, preferred_id: Option<&str>) -> String {
    if let Some(existing) = project_at(host, dir) {
        return existing.id.clone();
    }
    let id = preferred_id
        .filter(|id| !id.is_empty() && *id != "global")
        .map(str::to_owned)
        .unwrap_or_else(|| synthetic_project_id(dir));
    let name = folder_name(dir);
    let active = host.now_ms();
    host.projects_mut().push(Project {
        id: id.clone(),
        name,
        directory: dir.to_owned(),
        active,
        icon: ProjectIcon::default(),
    });
    id
}

fn make_fixture_session(host: &mut dyn ProjectsHost, project_id: &str, directory: &str) -> SessionInfo {
    let opened = {
        let st = host.project_state_mut();
        st.opened += 1;
        st.opened
    };
    let selection = host.default_selection();
    let now = host.now_ms();
    SessionInfo {
        id: format!("ses_fxopen{opened:04}aaaaaaaaaaaaaa"),
        parent: None,
        project: project_id.to_owned(),
        title: String::new(),
        directory: directory.to_owned(),
        updated: now,
        model: selection.model,
        cost: 0.0,
        idle: None,
        viewed: Some(now),
        agent: selection.agent,
        created: now,
        outcome: None,
        revert: None,
        ..Default::default()
    }
}