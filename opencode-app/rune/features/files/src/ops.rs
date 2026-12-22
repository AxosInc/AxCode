
use opencode_code_view::prepared::Prior;
use opencode_kit::client::Server;
use rune::Tx;
use rune::time::Instant;

use crate::data::{
    fetch_live_dir, fetch_live_find, file_tab_key, load_fixture_workspace, parse_path_and_line,
    rank_file_query,
};
use crate::{
    DirBatch, FilesHost, FilesJob, FilesReply, TreeLoadEffect, TreeLoadEvent, TreeRefreshEffect,
    TreeRefreshEvent, code_paths, delimited, html, narrow, video, watch,
};

pub fn execute_job(server: &Server, job: FilesJob) -> FilesReply {
    match job {
        FilesJob::CheckCodePath { session_id, doc_path, code, directory, target } => {
            let exists = code_paths::execute_check_code_path(server, &directory, &target);
            FilesReply::CodePathChecked { session_id, doc_path, code, exists }
        }
        FilesJob::ResolveCodeLink { session_id, directory, path, code, lines } => {
            let target = code_paths::execute_resolve_code_link(server, &directory, &path);
            FilesReply::CodeLinkResolved { session_id, code, lines, target }
        }
    }
}

pub fn apply_reply(host: &mut dyn FilesHost, reply: FilesReply, tx: &mut Tx) {
    match reply {
        FilesReply::CodePathChecked { session_id, doc_path, code, exists } => {
            code_paths::apply_code_path_checked(host, &session_id, &doc_path, code, exists, tx);
        }
        FilesReply::CodeLinkResolved { session_id, code, lines, target } => {
            code_paths::apply_code_link_resolved(host, &session_id, &code, lines, target, tx);
        }
    }
}

pub(crate) fn spawn_dir_batch(
    host: &dyn FilesHost,
    server: Server,
    session_id: String,
    directory: String,
    dirs: Vec<String>,
    is_refresh: bool,
) {
    let (sender, waker) = (host.files().dir_results.0.clone(), host.files().waker.clone());
    drop(rune::task::spawn("file-dir-list", move || {
        let mut results = Vec::with_capacity(dirs.len());
        for rel in dirs {
            let entries = fetch_live_dir(&server, &directory, &rel);
            results.push((rel, entries));
        }
        if sender.send(DirBatch { session_id, is_refresh, results }).is_ok()
            && let Some(w) = waker
        {
            w();
        }
    }));
}

pub fn ensure_workspace_files(host: &mut dyn FilesHost, session_id: &str) {
    if host.files().sessions.get(session_id).is_some_and(|w| w.tree_load.is_ready()) {
        return;
    }
    let Some(srv) = host.live_server().cloned() else {
        let Some(fixture) = host.fixture_root().filter(|v| !v.is_null()) else {
            return;
        };
        let (files, contents) = load_fixture_workspace(fixture);
        let pane = host.files_mut();
        let wrap = pane.wrap;
        let waker = pane.waker.clone();
        let ws = pane.sessions.entry(session_id.to_owned()).or_default();
        ws.known_files = files;
        ws.reindex(waker.as_ref());
        ws.expanded_dirs.insert("src".into());
        ws.expanded_dirs.insert("src/net".into());
        for (path, text) in contents {
            if !ws.docs.contains_key(&path) {
                if let Some(table) = delimited::Table::parse(&path, &text) {
                    ws.tables.insert(path.clone(), table.into());
                }
                if let Some(page) = html::Page::parse(&path, &text) {
                    ws.html.insert(path.clone(), page);
                }
                ws.docs.insert(path.clone(), wrap.doc(&path, &text));
            }
        }
        ws.tree_load.step(TreeLoadEvent::Loaded);
        ws.rebuild_tree();
        return;
    };
    let Some(directory) = host
        .session_directory(session_id)
        .filter(|d| !d.is_empty())
        .map(str::to_owned)
    else {
        return;
    };
    let now = Instant::now();
    if host
        .files()
        .sessions
        .get(session_id)
        .is_some_and(|w| !w.tree_load.can_request_live(now))
    {
        return;
    }
    let effect = {
        let ws = host.files_mut().sessions.entry(session_id.to_owned()).or_default();
        ws.tree_load.step(TreeLoadEvent::RequestLive(now))
    };
    if effect == TreeLoadEffect::FetchRoot {
        spawn_dir_batch(host, srv, session_id.to_owned(), directory, vec![String::new()], false);
    }
}

pub fn retry_workspace_files(host: &mut dyn FilesHost, session_id: &str) {
    let Some(srv) = host.live_server().cloned() else {
        ensure_workspace_files(host, session_id);
        return;
    };
    let Some(directory) = host
        .session_directory(session_id)
        .filter(|d| !d.is_empty())
        .map(str::to_owned)
    else {
        return;
    };
    let effect = {
        let ws = host.files_mut().sessions.entry(session_id.to_owned()).or_default();
        ws.tree_load.step(TreeLoadEvent::RetryNow)
    };
    if effect == TreeLoadEffect::FetchRoot {
        spawn_dir_batch(host, srv, session_id.to_owned(), directory, vec![String::new()], false);
    }
}

pub fn refresh_workspace_tree(host: &mut dyn FilesHost, session_id: &str, force: bool) {
    let Some(srv) = host.live_server().cloned() else {
        return;
    };
    let Some(directory) = host
        .session_directory(session_id)
        .filter(|d| !d.is_empty())
        .map(str::to_owned)
    else {
        return;
    };
    let ready = host
        .files()
        .sessions
        .get(session_id)
        .is_some_and(|w| w.tree_load.is_ready());
    if !ready {
        if force {
            retry_workspace_files(host, session_id);
        } else {
            ensure_workspace_files(host, session_id);
        }
        return;
    }
    let now = Instant::now();
    let event = if force { TreeRefreshEvent::Force(now) } else { TreeRefreshEvent::Request(now) };
    let dirs = {
        let Some(ws) = host.files_mut().sessions.get_mut(session_id) else { return };
        if ws.tree_refresh.step(event) != TreeRefreshEffect::Run {
            return;
        }
        collect_refresh_dirs(&ws.expanded_dirs)
    };
    spawn_dir_batch(host, srv, session_id.to_owned(), directory, dirs, true);
}

pub(crate) fn collect_refresh_dirs(expanded: &std::collections::BTreeSet<String>) -> Vec<String> {
    let mut dirs = Vec::with_capacity(1 + expanded.len());
    dirs.push(String::new());
    dirs.extend(expanded.iter().cloned());
    dirs
}

pub fn on_tree_shown(host: &mut dyn FilesHost, session_id: &str) {
    if host.files().sessions.get(session_id).is_some_and(|w| w.tree_load.is_ready()) {
        refresh_workspace_tree(host, session_id, false);
    } else {
        retry_workspace_files(host, session_id);
    }
}

pub fn toggle_workspace_dir(host: &mut dyn FilesHost, dir_path: &str) {
    let Some(sid) = host.active_session_id().map(str::to_owned) else { return };
    let is_live = host.is_live();
    let need_fetch = {
        let ws = host.files_mut().sessions.entry(sid.clone()).or_default();
        if ws.expanded_dirs.contains(dir_path) {
            ws.expanded_dirs.remove(dir_path);
            ws.rebuild_tree();
            false
        } else {
            ws.expanded_dirs.insert(dir_path.to_owned());
            ws.rebuild_tree();
            is_live && !ws.listed_dirs.contains(dir_path)
        }
    };
    if need_fetch && let Some(srv) = host.live_server().cloned() {
        let Some(directory) = host
            .session_directory(&sid)
            .filter(|d| !d.is_empty())
            .map(str::to_owned)
        else {
            return;
        };
        spawn_dir_batch(host, srv, sid, directory, vec![dir_path.to_owned()], false);
    }
}

pub fn relist_workspace_dir(host: &mut dyn FilesHost, sid: &str, dir: &str) {
    let Some(server) = host.live_server().cloned() else { return };
    let Some(directory) = host
        .session_directory(sid)
        .filter(|d| !d.is_empty())
        .map(str::to_owned)
    else {
        return;
    };
    spawn_dir_batch(host, server, sid.to_owned(), directory, vec![dir.to_owned()], false);
}

pub fn ensure_file_loaded(host: &mut dyn FilesHost, session_id: &str, path: &str) {
    ensure_workspace_files(host, session_id);
    let already = host
        .files()
        .sessions
        .get(session_id)
        .and_then(|w| w.docs.get(path))
        .is_some_and(|d| !matches!(d.content(), opencode_code_view::Content::Loading | opencode_code_view::Content::Failed { .. }))
        && !host.files().reads.stale(session_id, path);
    if already {
        return;
    }
    let Some(server) = host.live_server().cloned() else {
        let Some(fixture) = host.fixture_root().filter(|v| !v.is_null()) else {
            return;
        };
        let (_, contents) = load_fixture_workspace(fixture);
        let pane = host.files_mut();
        let wrap = pane.wrap;
        let waker = pane.waker.clone();
        let ws = pane.sessions.entry(session_id.to_owned()).or_default();
        if !crate::data::is_outside(path) && ws.known_files.insert(path.to_owned()) {
            ws.reindex(waker.as_ref());
        }
        let mut doc = wrap.doc(path, "");
        ws.invalidate_document(path);
        if let Some(txt) = contents.get(path) {
            doc.set_text(txt);
            if let Some(table) = delimited::Table::parse(path, txt) {
                ws.tables.insert(path.to_owned(), table.into());
            }
            if let Some(page) = html::Page::parse(path, txt) {
                ws.html.insert(path.to_owned(), page);
            }
        } else {
            doc.set_missing();
        }
        ws.docs.insert(path.to_owned(), doc);
        ws.rebuild_tree();
        return;
    };

    let Some(directory) = host
        .session_directory(session_id)
        .filter(|d| !d.is_empty())
        .map(str::to_owned)
    else {
        let pane = host.files_mut();
        let wrap = pane.wrap;
        pane.sessions
            .entry(session_id.to_owned())
            .or_default()
            .docs
            .entry(path.to_owned())
            .or_insert_with(|| wrap.doc(path, ""));
        return;
    };

    if video::is_video(path) && host.files().reads.stale(session_id, path) {
        let pane = host.files_mut();
        pane.forget_video_auth(session_id, path);
        if let Some(ws) = pane.sessions.get_mut(session_id) {
            ws.videos.remove(path);
        }
    }
    let failed = host
        .files()
        .sessions
        .get(session_id)
        .and_then(|w| w.videos.get(path))
        .is_some_and(video::FileVideo::failed)
        || host.files().video_auth_failed(session_id, path);
    if video::is_video(path) && !failed {
        let video_dir = if server.is_local() {
            host.session_physical_directory(session_id)
                .unwrap_or_else(|| directory.clone())
        } else {
            directory.clone()
        };
        if let Some(source) = video::source(Some(&server), &video_dir, path) {
            let pane = host.files_mut();
            pane.reads.clear(session_id, path);
            let wrap = pane.wrap;
            let clip = video::FileVideo::new(&source, pane.waker.clone());
            let ws = pane.sessions.entry(session_id.to_owned()).or_default();
            let mut doc = wrap.doc(path, "");
            doc.set_binary(0);
            ws.docs.insert(path.to_owned(), doc);
            ws.videos.insert(path.to_owned(), clip);
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if server.is_local() {
            let pane = host.files_mut();
            pane.reads.clear(session_id, path);
            let wrap = pane.wrap;
            let ws = pane.sessions.entry(session_id.to_owned()).or_default();
            ws.videos.remove(path);
            let mut doc = wrap.doc(path, "");
            doc.set_missing();
            ws.docs.insert(path.to_owned(), doc);
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if server.has_auth() {
            let pane = host.files_mut();
            pane.reads.clear(session_id, path);
            let wrap = pane.wrap;
            let waker = pane.waker.clone();
            if pane.auth_videos.start(&server, &video_dir, session_id, path, waker) {
                let ws = pane.sessions.entry(session_id.to_owned()).or_default();
                ws.docs.entry(path.to_owned()).or_insert_with(|| wrap.doc(path, ""));
                return;
            }
        }
    }

    {
        let pane = host.files_mut();
        let wrap = pane.wrap;
        let ws = pane.sessions.entry(session_id.to_owned()).or_default();
        if !ws.docs.get(path).is_some_and(|d| !matches!(d.content(), opencode_code_view::Content::Loading | opencode_code_view::Content::Failed { .. })) {
            ws.docs.insert(path.to_owned(), wrap.doc(path, ""));
        }
    }
    read_file(host, session_id, path, false);
}

pub fn read_file(host: &mut dyn FilesHost, sid: &str, path: &str, force: bool) {
    if !host.is_live() {
        return;
    }
    let loaded = host
        .files()
        .sessions
        .get(sid)
        .and_then(|w| w.docs.get(path))
        .is_some_and(|d| !matches!(d.content(), opencode_code_view::Content::Loading | opencode_code_view::Content::Failed { .. }));
    if let Some(attempt) = host.files_mut().reads.ask(sid, path, force, loaded) {
        start_read(host, sid, path, attempt);
    }
}

pub fn start_read(host: &mut dyn FilesHost, sid: &str, path: &str, attempt: u64) {
    let Some(server) = host.live_server().cloned() else { return };
    let Some(directory) = host
        .session_directory(sid)
        .filter(|d| !d.is_empty())
        .map(str::to_owned)
    else {
        host.files_mut().reads.abandon(sid, path);
        return;
    };
    let (find, prior) = {
        let doc = host.files().sessions.get(sid).and_then(|w| w.docs.get(path));
        let find = doc.and_then(|d| d.find_query());
        let prior = doc.map_or_else(|| Prior::initial(path), |d| d.prior());
        (find, prior)
    };
    host.files_mut()
        .reads
        .start(&server, &directory, sid, path, attempt, find, prior);
}

pub fn open_html_in_browser(host: &mut dyn FilesHost, sid: &str, path: &str, tx: &mut Tx) {
    host.open_workspace_preview(sid, path, tx);
}

pub fn open_workspace_file_or_page(host: &mut dyn FilesHost, path: &str, preview: bool, tx: &mut Tx) {
    let Some(sid) = host.active_session_id().map(str::to_owned) else { return };
    if host.opens_as_page(path) {
        open_html_in_browser(host, &sid, path, tx);
    } else {
        open_workspace_file_for_session(host, &sid, path, preview, None, true, tx);
    }
}

pub fn open_workspace_file(
    host: &mut dyn FilesHost,
    path: &str,
    preview: bool,
    line: Option<u32>,
    tx: &mut Tx,
) {
    open_workspace_file_at(host, path, preview, line.map(|n| (n, n)), tx);
}

pub fn open_workspace_file_at(
    host: &mut dyn FilesHost,
    path: &str,
    preview: bool,
    lines: Option<(u32, u32)>,
    tx: &mut Tx,
) {
    let Some(sid) = host.active_session_id().map(str::to_owned) else { return };
    open_workspace_file_for_session(host, &sid, path, preview, lines, true, tx);
}

pub fn open_workspace_file_for_session(
    host: &mut dyn FilesHost,
    sid: &str,
    path: &str,
    preview: bool,
    lines: Option<(u32, u32)>,
    steal_focus: bool,
    tx: &mut Tx,
) {
    if lines.is_none() && !crate::data::is_virtual_skill(path) && host.opens_as_page(path) {
        host.open_workspace_preview(sid, path, tx);
        return;
    }
    open_workspace_file_in_viewer(host, sid, path, preview, lines, steal_focus, false, tx);
}

pub fn open_workspace_file_viewer(
    host: &mut dyn FilesHost,
    sid: &str,
    path: &str,
    preview: bool,
    lines: Option<(u32, u32)>,
    steal_focus: bool,
    tx: &mut Tx,
) {
    open_workspace_file_in_viewer(host, sid, path, preview, lines, steal_focus, false, tx);
}

pub fn prepare_preview_reload(host: &mut dyn FilesHost, sid: &str, path: &str) -> bool {
    if video::is_video(path) {
        let pane = host.files_mut();
        pane.reads.clear(sid, path);
        pane.forget_video_auth(sid, path);
        if let Some(ws) = pane.sessions.get_mut(sid) {
            ws.videos.remove(path);
            ws.docs.remove(path);
        }
        return false;
    }
    let pane = host.files_mut();
    let running = pane.reads.running(sid, path);
    let Some(ws) = pane.sessions.get_mut(sid) else {
        return running;
    };
    let has_content = ws.docs.get(path).is_some_and(|d| d.content().has_content());
    if ws
        .docs
        .get(path)
        .is_some_and(|d| d.content().is_missing() || d.content().is_failed())
    {
        ws.invalidate_document(path);
    }
    has_content || running
}

pub fn open_workspace_file_source(
    host: &mut dyn FilesHost,
    sid: &str,
    path: &str,
    preview: bool,
    lines: Option<(u32, u32)>,
    steal_focus: bool,
    tx: &mut Tx,
) {
    open_workspace_file_in_viewer(host, sid, path, preview, lines, steal_focus, true, tx);
}

#[allow(clippy::too_many_arguments)]
fn open_workspace_file_in_viewer(
    host: &mut dyn FilesHost,
    sid: &str,
    path: &str,
    preview: bool,
    lines: Option<(u32, u32)>,
    steal_focus: bool,
    force_source: bool,
    tx: &mut Tx,
) {
    ensure_file_loaded(host, sid, path);
    let outside = crate::data::is_outside(path);
    if !outside {
        watch::watch(host, sid, path);
    }
    let ws = host.files_mut().sessions.entry(sid.to_owned()).or_default();
    if force_source {
        ws.close_preview(path);
        ws.md.entry(path.to_owned()).or_default().mode.step(crate::markdown::PreviewModeEvent::ShowSource);
    }
    ws.narrow = ws.narrow.step(narrow::NarrowFilesEvent::Opened);
    ws.push_recent(path);
    let parts: Vec<&str> = if outside { Vec::new() } else { path.split('/').collect() };
    for i in 0..parts.len().saturating_sub(1) {
        ws.expanded_dirs.insert(parts[..=i].join("/"));
    }
    ws.rebuild_tree();
    ws.tree.select(path);

    if let Some((start, end)) = lines {
        if let Some(doc) = ws.docs.get_mut(path)
            && !doc.content().is_loading()
        {
            let scroll_key = format!("file-code-{sid}-{path}-scroll");
            doc.scroll_to_lines(&scroll_key, start, end, tx);
        } else {
            ws.pending_jump.insert(path.to_owned(), (start, end));
        }
    }
    host.open_side_tab(sid, &file_tab_key(path), preview, steal_focus, true, tx);
}

pub fn filtered_sidebar_files(host: &dyn FilesHost, session_id: &str) -> Vec<String> {
    filtered_files(host, session_id, &host.files().filter.text)
}

pub fn filtered_files(host: &dyn FilesHost, session_id: &str, query: &str) -> Vec<String> {
    let q = query.trim();
    let Some(ws) = host.files().sessions.get(session_id) else {
        return Vec::new();
    };
    let mut pool: Vec<String> = ws.search.found().to_vec();
    let (clean, _) = parse_path_and_line(q);
    let local = ws.local_files(clean.trim(), 100);
    if pool.is_empty() {
        return local;
    }
    for f in local {
        if !pool.contains(&f) {
            pool.push(f);
        }
    }
    rank_file_query(&pool, q)
}

pub fn submit_files_filter(host: &mut dyn FilesHost, tx: &mut Tx) {
    let Some(sid) = host.active_session_id().map(str::to_owned) else { return };
    let filtered = filtered_sidebar_files(host, &sid);
    let pick = host
        .files()
        .sessions
        .get(&sid)
        .and_then(|w| w.highlighted_filter_path.clone())
        .filter(|p| filtered.contains(p))
        .or_else(|| filtered.first().cloned());
    if let Some(path) = pick {
        host.files_mut().filter.focused = false;
        open_workspace_file_or_page(host, &path, false, tx);
    }
}

pub fn request_sidebar_file_search(host: &mut dyn FilesHost) {
    let Some(sid) = host.active_session_id().map(str::to_owned) else { return };
    let q = host.files().filter.text.clone();
    request_file_search(host, &sid, &q);
}

pub fn request_file_search(host: &mut dyn FilesHost, session_id: &str, query: &str) {
    let (sid, q) = (session_id.to_owned(), query.trim().to_owned());
    if q.is_empty() {
        return;
    }
    let Some(srv) = host.live_server().cloned() else { return };
    let asked = {
        let ws = host.files_mut().sessions.entry(sid.clone()).or_default();
        ws.search.ask(&q)
    };
    if !asked {
        return;
    }
    let directory = host.session_directory(&sid).unwrap_or_default().to_owned();
    host.files_mut()
        .find_fetch
        .request((sid, directory, q), move |(sid, dir, q)| {
            let found = fetch_live_find(&srv, &dir, &q, 100);
            (sid, q, found)
        });
}