
use std::collections::BTreeSet;

use opencode_search::query::percent_encode;
use serde_json::json;

use crate::{FilesHost, TreeLoadEvent, TreeRefresh, TreeRefreshEvent};

pub type Watches = std::collections::HashMap<(String, String), BTreeSet<String>>;

pub fn watch(host: &mut dyn FilesHost, sid: &str, path: &str) -> bool {
    let Some(dir) = directory(host, sid, path) else { return false };
    host.files_mut()
        .watches
        .entry((dir.clone(), path.to_owned()))
        .or_default()
        .insert(sid.to_owned());
    send(host, "POST", &dir, path);
    true
}

pub fn unwatch(host: &mut dyn FilesHost, sid: &str, path: &str) {
    let Some(dir) = directory(host, sid, path) else { return };
    let key = (dir.clone(), path.to_owned());
    let empty = {
        let Some(holders) = host.files_mut().watches.get_mut(&key) else { return };
        holders.remove(sid);
        holders.is_empty()
    };
    if empty {
        host.files_mut().watches.remove(&key);
        send(host, "DELETE", &dir, path);
    }
}

pub fn forget_session(host: &mut dyn FilesHost, sid: &str) {
    host.files_mut().forget_video_auth_session(sid);
    let held: Vec<(String, String)> = host
        .files()
        .watches
        .iter()
        .filter(|(_, sids)| sids.contains(sid))
        .map(|(k, _)| k.clone())
        .collect();
    for (dir, path) in held {
        let key = (dir.clone(), path.clone());
        let empty = host.files_mut().watches.get_mut(&key).is_some_and(|holders| {
            holders.remove(sid);
            holders.is_empty()
        });
        if empty {
            host.files_mut().watches.remove(&key);
            send(host, "DELETE", &dir, &path);
        }
    }
}

pub fn connected(host: &mut dyn FilesHost) {
    for (sid, path) in open_tabs(host) {
        watch(host, &sid, &path);
    }
    let primary = host
        .files_tree_shown_session()
        .or_else(|| host.active_session_id().map(str::to_owned));
    let other_sessions: Vec<String> = host
        .files()
        .sessions
        .keys()
        .filter(|sid| primary.as_deref() != Some(sid.as_str()))
        .cloned()
        .collect();
    if let Some(sid) = primary {
        let tracked = host.files().sessions.contains_key(&sid)
            || host.files_tree_shown_session().as_deref() == Some(sid.as_str());
        if tracked {
            crate::ops::refresh_workspace_tree(host, &sid, true);
        }
    }
    if !other_sessions.is_empty() {
        let pane = host.files_mut();
        for sid in other_sessions {
            if let Some(ws) = pane.sessions.get_mut(&sid) {
                if ws.tree_load.is_ready() {
                    ws.tree_refresh.step(TreeRefreshEvent::MarkStale);
                } else {
                    ws.tree_load.step(TreeLoadEvent::ResetFailed);
                }
            }
        }
    }
}

pub fn on_event(host: &mut dyn FilesHost, ty: &str, data: &serde_json::Value, event_sid: &str) {
    if ty == "filesystem.changed" {
        changed(host, data);
        return;
    }
    if !host.is_live() {
        return;
    }
    let mutates = match ty {
        "session.step.ended" | "session.execution.succeeded" | "session.revert.committed" => true,
        "session.tool.success" => tool_may_mutate_files(data),
        _ => false,
    };
    if mutates {
        notify_workspace_tree(host, event_sid, data["eventLocation"]["directory"].as_str());
    }
}

fn tool_may_mutate_files(data: &serde_json::Value) -> bool {
    if data["metadata"]["filediff"].is_object() || data["metadata"]["files"].is_array() {
        return true;
    }
    match data["name"].as_str() {
        Some(name) => !matches!(
            name.to_ascii_lowercase().as_str(),
            "read" | "glob" | "grep" | "list" | "ls" | "webfetch" | "websearch" | "todoread" | "skill" | "question"
        ),
        None => false,
    }
}

fn same_directory(a: &str, b: &str) -> bool {
    opencode_kit::path::contains(a, b) && opencode_kit::path::contains(b, a)
}

fn notify_workspace_tree(host: &mut dyn FilesHost, event_sid: &str, event_dir: Option<&str>) {
    let target_dir = event_dir
        .filter(|d| !d.is_empty())
        .or_else(|| {
            (!event_sid.is_empty())
                .then(|| host.session_directory(event_sid))
                .flatten()
                .filter(|d| !d.is_empty())
        })
        .map(str::to_owned);
    let matching: Vec<String> = host
        .files()
        .sessions
        .iter()
        .filter(|(sid, ws)| {
            if !ws.tree_load.is_ready() {
                return false;
            }
            if !event_sid.is_empty() && sid.as_str() == event_sid {
                return true;
            }
            let Some(target) = target_dir.as_deref() else {
                return false;
            };
            host.session_directory(sid)
                .filter(|d| !d.is_empty())
                .is_some_and(|d| same_directory(d, target))
        })
        .map(|(sid, _)| sid.clone())
        .collect();
    if matching.is_empty() {
        return;
    }
    let shown_tree = host.files_tree_shown_session();
    for sid in matching {
        if shown_tree.as_deref() == Some(sid.as_str()) {
            crate::ops::refresh_workspace_tree(host, &sid, false);
        } else if let Some(ws) = host.files_mut().sessions.get_mut(&sid) {
            ws.tree_refresh.step(TreeRefreshEvent::MarkStale);
        }
    }
}

pub fn changed(host: &mut dyn FilesHost, data: &serde_json::Value) {
    let Some(file) = data["file"].as_str() else {
        notify_workspace_tree(host, "", data["eventLocation"]["directory"].as_str());
        return;
    };
    let mut reads = Vec::new();
    let mut refresh_sessions = Vec::new();
    let event = data["event"].as_str().unwrap_or("");
    for (sid, ws) in host.files().sessions.iter() {
        let Some(path) = host
            .session_directory(sid)
            .and_then(|dir| super::data::relative_path(file, dir))
        else {
            continue;
        };
        if path == ".git" || path.starts_with(".git/") {
            continue;
        }
        if ws.docs.contains_key(&path) {
            reads.push((sid.clone(), path.clone()));
        }
        let structural = event != "change"
            || (!ws.known_files.contains(&path) && !ws.known_dirs.contains(&path));
        if structural && ws.tree_load.is_ready() {
            refresh_sessions.push(sid.clone());
        }
    }
    for (sid, path) in reads {
        reload(host, &sid, &path);
    }
    let shown_tree = host.files_tree_shown_session();
    for sid in refresh_sessions {
        if shown_tree.as_deref() == Some(sid.as_str()) {
            crate::ops::refresh_workspace_tree(host, &sid, false);
        } else if let Some(ws) = host.files_mut().sessions.get_mut(&sid) {
            ws.tree_refresh.step(TreeRefreshEvent::MarkStale);
        }
    }
}

pub fn reload(host: &mut dyn FilesHost, sid: &str, path: &str) {
    if host.active_session_id() != Some(sid) {
        host.files_mut().reads.outdate(sid, path);
        return;
    }
    super::trace::changed(sid, path);
    if super::video::is_video(path) {
        let pane = host.files_mut();
        pane.reads.clear(sid, path);
        pane.forget_video_auth(sid, path);
        if let Some(ws) = pane.sessions.get_mut(sid) {
            ws.videos.remove(path);
            ws.docs.remove(path);
        }
        crate::ops::ensure_file_loaded(host, sid, path);
        return;
    }
    crate::ops::read_file(host, sid, path, true);
}

pub fn shown(host: &mut dyn FilesHost, sid: &str) {
    if host.files_tree_shown_session().as_deref() == Some(sid)
        && host
            .files()
            .sessions
            .get(sid)
            .is_some_and(|w| w.tree_load.is_ready() && w.tree_refresh == TreeRefresh::Stale)
    {
        crate::ops::refresh_workspace_tree(host, sid, false);
    }
    let mut stale = host.files().reads.stale_in(sid);
    if stale.is_empty() {
        return;
    }
    let first = host.active_file_tab().and_then(|(_, path)| path);
    stale.sort_by_key(|p| Some(p) != first.as_ref());
    for path in stale {
        reload(host, sid, &path);
    }
}

pub fn reread(host: &mut dyn FilesHost) {
    for (sid, path) in open_tabs(host) {
        if host.files().sessions.get(&sid).is_some_and(|w| w.docs.contains_key(&path)) {
            reload(host, &sid, &path);
        }
    }
}

pub fn open_tabs(host: &dyn FilesHost) -> Vec<(String, String)> {
    let shown = host.active_file_tab().and_then(|(sid, path)| Some((sid, path?)));
    let mut tabs: Vec<(String, String)> = shown.iter().cloned().collect();
    for (sid, path) in host.all_open_file_tabs() {
        if shown.as_ref() != Some(&(sid.clone(), path.clone())) {
            tabs.push((sid, path));
        }
    }
    tabs
}

fn directory(host: &dyn FilesHost, sid: &str, path: &str) -> Option<String> {
    if !host.is_live() || path.is_empty() || crate::data::is_outside(path) {
        return None;
    }
    host.session_directory(sid)
        .filter(|d| !d.is_empty())
        .map(str::to_owned)
}

fn send(host: &dyn FilesHost, method: &'static str, directory: &str, path: &str) {
    let Some(server) = host.live_server().cloned() else { return };
    let path = path.to_owned();
    let url = format!("/api/experimental/fs/watch?location%5Bdirectory%5D={}", percent_encode(directory));
    drop(rune::task::spawn("file-watch", move || {
        drop(server.write(method, &url, Some(json!({ "path": path }))));
    }));
}