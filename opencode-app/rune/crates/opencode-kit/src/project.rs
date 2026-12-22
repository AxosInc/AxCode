
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use serde_json::Value;

use crate::model::{Project, ProjectIcon};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocationInfo {
    pub directory: String,
    pub project_id: String,
    pub project_directory: String,
    pub canonical: String,
}

fn str_of(v: &Value) -> String {
    v.as_str().unwrap_or("").to_owned()
}

fn int_of(v: &Value) -> i64 {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).unwrap_or(0)
}

static SANDBOX_VERSION: AtomicU64 = AtomicU64::new(0);

fn sandbox_store() -> &'static Mutex<HashMap<String, Vec<String>>> {
    static STORE: OnceLock<Mutex<HashMap<String, Vec<String>>>> = OnceLock::new();
    STORE.get_or_init(Default::default)
}

pub fn project_sandboxes_version() -> u64 {
    SANDBOX_VERSION.load(Ordering::Acquire)
}

pub fn project_sandboxes(id: &str) -> Vec<String> {
    sandbox_store().lock().unwrap_or_else(PoisonError::into_inner).get(id).cloned().unwrap_or_default()
}

pub fn set_project_sandboxes(id: &str, sandboxes: Vec<String>) {
    if id.is_empty() {
        return;
    }
    let dirs_for_vcs = sandboxes.clone();
    let changed = {
        let mut store = sandbox_store().lock().unwrap_or_else(PoisonError::into_inner);
        if sandboxes.is_empty() {
            store.remove(id).is_some()
        } else if store.get(id).is_some_and(|old| old == &sandboxes) {
            false
        } else {
            store.insert(id.to_owned(), sandboxes);
            true
        }
    };
    if !dirs_for_vcs.is_empty() {
        let has_vcs = project_vcs(id).unwrap_or(true);
        let mut vcs = vcs_store().lock().unwrap_or_else(PoisonError::into_inner);
        for dir in dirs_for_vcs {
            vcs.insert(dir, has_vcs);
        }
    }
    if changed {
        SANDBOX_VERSION.fetch_add(1, Ordering::Release);
    }
}

pub fn add_project_sandbox(id: &str, sandbox: String) {
    if id.is_empty() || sandbox.is_empty() {
        return;
    }
    let norm = |d: &str| {
        let d = d.trim_end_matches(['/', '\\']).replace('\\', "/");
        if cfg!(windows) { d.to_lowercase() } else { d }
    };
    let needle = norm(&sandbox);
    let added = {
        let mut store = sandbox_store().lock().unwrap_or_else(PoisonError::into_inner);
        let entry = store.entry(id.to_owned()).or_default();
        if entry.iter().any(|existing| norm(existing) == needle) {
            false
        } else {
            entry.push(sandbox.clone());
            true
        }
    };
    let has_vcs = project_vcs(id).unwrap_or(true);
    record_directory_vcs(&sandbox, has_vcs);
    if added {
        SANDBOX_VERSION.fetch_add(1, Ordering::Release);
    }
}

fn git_store() -> &'static Mutex<HashMap<String, bool>> {
    static STORE: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    STORE.get_or_init(Default::default)
}

pub fn project_git(id: &str) -> bool {
    git_store().lock().unwrap_or_else(PoisonError::into_inner).get(id).copied().unwrap_or(false)
}

pub fn parse_worktrees(v: &Value, root: &str) -> Vec<String> {
    let items = v.get("data").unwrap_or(v).as_array().cloned().unwrap_or_default();
    let mut dirs: Vec<String> = Vec::new();
    for d in items.iter().filter_map(|i| i["directory"].as_str()) {
        if crate::path::trim(d) != crate::path::trim(root) && !dirs.iter().any(|x| crate::path::trim(x) == crate::path::trim(d)) {
            dirs.push(d.to_owned());
        }
    }
    dirs
}

pub fn parse_managed_worktrees(v: &Value, root: &str) -> Vec<String> {
    let items = v.get("data").unwrap_or(v).as_array().cloned().unwrap_or_default();
    let mut dirs: Vec<String> = Vec::new();
    for d in items.iter().filter(|i| i["strategy"].is_string()).filter_map(|i| i["directory"].as_str()) {
        if crate::path::trim(d) != crate::path::trim(root) && !dirs.iter().any(|x| crate::path::trim(x) == crate::path::trim(d)) {
            dirs.push(d.to_owned());
        }
    }
    dirs
}

pub fn parse_location(v: &Value) -> Option<LocationInfo> {
    let v = v.get("data").unwrap_or(v);
    let directory = str_of(&v["directory"]);
    let project = &v["project"];
    let project_directory = str_of(&project["directory"]);
    if directory.is_empty() && project_directory.is_empty() {
        return None;
    }
    let canonical = {
        let c = str_of(&project["canonical"]);
        if c.is_empty() {
            if project_directory.is_empty() { directory.clone() } else { project_directory.clone() }
        } else {
            c
        }
    };
    Some(LocationInfo {
        directory: if directory.is_empty() { project_directory.clone() } else { directory },
        project_id: str_of(&project["id"]),
        project_directory: if project_directory.is_empty() { canonical.clone() } else { project_directory },
        canonical,
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectMeta {
    pub name: String,
    pub start: String,
}

fn meta_store() -> &'static Mutex<HashMap<String, ProjectMeta>> {
    static STORE: OnceLock<Mutex<HashMap<String, ProjectMeta>>> = OnceLock::new();
    STORE.get_or_init(Default::default)
}

pub fn project_meta(id: &str) -> ProjectMeta {
    meta_store().lock().unwrap_or_else(PoisonError::into_inner).get(id).cloned().unwrap_or_default()
}

fn vcs_store() -> &'static Mutex<HashMap<String, bool>> {
    static STORE: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    STORE.get_or_init(Default::default)
}

fn project_vcs_store() -> &'static Mutex<HashMap<String, bool>> {
    static STORE: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    STORE.get_or_init(Default::default)
}

fn project_vcs(id: &str) -> Option<bool> {
    project_vcs_store().lock().unwrap_or_else(PoisonError::into_inner).get(id).copied()
}

pub fn record_directory_vcs(directory: &str, has_vcs: bool) {
    if directory.is_empty() {
        return;
    }
    vcs_store().lock().unwrap_or_else(PoisonError::into_inner).insert(directory.to_owned(), has_vcs);
}

pub fn directory_vcs(directory: &str) -> Option<bool> {
    let mut best = vcs_store()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|(root, vcs)| {
            if **vcs {
                crate::path::contains(root, directory)
            } else {
                crate::path::same(crate::path::trim(root), crate::path::trim(directory))
            }
        })
        .max_by_key(|(root, _)| crate::path::trim(root).len())
        .map(|(root, vcs)| (crate::path::trim(root).len(), *vcs));
    let sandbox_match = sandbox_store()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .flat_map(|(id, dirs)| dirs.iter().map(move |d| (id, d)))
        .filter(|(_, root)| crate::path::contains(root, directory))
        .max_by_key(|(_, root)| crate::path::trim(root).len())
        .map(|(id, root)| (crate::path::trim(root).len(), id.clone()));
    if let Some((len, proj_id)) = sandbox_match
        && best.is_none_or(|(best_len, _)| len > best_len)
    {
        best = Some((len, project_vcs(&proj_id).unwrap_or(true)));
    }
    best.map(|(_, vcs)| vcs)
}

pub fn parse_project(p: &Value) -> Option<Project> {
    let dir = p["canonical"].as_str().or_else(|| p["worktree"].as_str()).unwrap_or("").to_owned();
    if dir.is_empty() {
        return None;
    }
    let has_vcs = p["vcs"].as_str().is_some_and(|v| !v.is_empty());
    record_directory_vcs(&dir, has_vcs);
    let id = str_of(&p["id"]);
    if !id.is_empty() {
        project_vcs_store().lock().unwrap_or_else(PoisonError::into_inner).insert(id.clone(), has_vcs);
        git_store().lock().unwrap_or_else(PoisonError::into_inner).insert(id.clone(), p["vcs"].as_str() == Some("git"));
        let meta = ProjectMeta { name: p["name"].as_str().map(str::trim).unwrap_or("").to_owned(), start: p["commands"]["start"].as_str().unwrap_or("").to_owned() };
        meta_store().lock().unwrap_or_else(PoisonError::into_inner).insert(id.clone(), meta);
    }
    let fallback = Some(crate::path::basename(&dir)).filter(|n| !n.is_empty()).unwrap_or(&dir);
    let name = p["name"].as_str().map(str::trim).filter(|n| !n.is_empty()).unwrap_or(fallback).to_owned();
    if let Some(items) = p["sandboxes"].as_array() {
        let mut sandboxes: Vec<String> = items
            .iter()
            .filter_map(Value::as_str)
            .filter(|s| !s.is_empty() && !crate::path::same(crate::path::trim(s), crate::path::trim(&dir)))
            .map(str::to_owned)
            .collect();
        sandboxes.dedup();
        if !sandboxes.is_empty() {
            set_project_sandboxes(&id, sandboxes);
        }
    }
    Some(Project {
        id,
        name,
        directory: dir,
        active: Some(int_of(&p["time"]["active"])).filter(|a| *a > 0).unwrap_or_else(|| int_of(&p["time"]["updated"])),
        icon: ProjectIcon::parse(&p["icon"]),
    })
}
