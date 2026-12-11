
use std::collections::VecDeque;
use std::path::Path;

use browser_pane::policy::is_raw_unc_href;
use browser_pane::policy::preview::{is_html_path, preview_path_valid, relative_to_root, root_is_windows};
use opencode_kit::browser_rpc::{Outcome, failure_code};
use rune::Tx;
use serde_json::json;

use super::session::SessionAttachment;
use crate::{App, Route};

const MAX_PENDING_PREVIEWS: usize = 64;

const REFUSED_MSG: &str = "The workspace file is outside this session's workspace or cannot be read.";
const MISSING_MSG: &str = "The workspace file no longer exists or cannot be read by this session.";

#[derive(Default)]
pub(super) enum PendingPreviews {
    #[default]
    Empty,
    Queued(VecDeque<String>),
}

pub(super) enum PreviewEvent {
    Requested { path: String, on_screen: bool, case_insensitive: bool },
    SessionReady,
    Reset,
}

pub(super) enum PreviewEffect {
    None,
    Open(Vec<String>),
}

fn same_path(a: &str, b: &str, case_insensitive: bool) -> bool {
    if case_insensitive { a.eq_ignore_ascii_case(b) } else { a == b }
}

impl PendingPreviews {
    pub(super) fn has_queued(&self) -> bool {
        matches!(self, Self::Queued(_))
    }

    pub(super) fn step(&mut self, event: PreviewEvent) -> PreviewEffect {
        match event {
            PreviewEvent::Requested { path, on_screen: true, case_insensitive } => {
                let mut paths = match std::mem::take(self) {
                    Self::Empty => Vec::with_capacity(1),
                    Self::Queued(q) => q.into_iter().filter(|p| !same_path(p, &path, case_insensitive)).collect(),
                };
                paths.push(path);
                PreviewEffect::Open(paths)
            }
            PreviewEvent::Requested { path, on_screen: false, case_insensitive } => {
                match self {
                    Self::Empty => {
                        let mut q = VecDeque::with_capacity(1);
                        q.push_back(path);
                        *self = Self::Queued(q);
                    }
                    Self::Queued(q) => {
                        if !q.iter().any(|p| same_path(p, &path, case_insensitive)) {
                            if q.len() >= MAX_PENDING_PREVIEWS {
                                q.pop_front();
                            }
                            q.push_back(path);
                        }
                    }
                }
                PreviewEffect::None
            }
            PreviewEvent::SessionReady => match std::mem::take(self) {
                Self::Empty => PreviewEffect::None,
                Self::Queued(q) => PreviewEffect::Open(q.into_iter().collect()),
            },
            PreviewEvent::Reset => {
                *self = Self::Empty;
                PreviewEffect::None
            }
        }
    }
}

fn session_dir<'a>(att: &'a SessionAttachment, app: &'a App) -> &'a str {
    app.session(&att.session_id)
        .map(|info| info.directory.as_str())
        .filter(|d| !d.is_empty())
        .unwrap_or(&att.location.directory)
}

fn workspace_uses_windows(dir: &str) -> bool {
    if dir.is_empty() { cfg!(windows) } else { root_is_windows(dir) }
}

pub(super) fn is_html_preview_request(att: &SessionAttachment, app: &App, raw_path: &str) -> bool {
    let trimmed = raw_path.trim();
    let win_rules = workspace_uses_windows(session_dir(att, app));
    if trimmed.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("file:"))
        && let Some(decoded) = decode_file_url_for(trimmed, win_rules)
    {
        return is_html_path(&decoded);
    }
    let clean = trimmed.split(['?', '#']).next().unwrap_or(trimmed).trim();
    is_html_path(clean)
}

pub(super) fn is_on_screen_ready(app: &App, att: &SessionAttachment) -> bool {
    matches!(&*app.route, Route::Session { server, id } if *server == att.server_key && id == &att.session_id)
        && app
            .session(&att.session_id)
            .is_some_and(|info| !info.directory.is_empty())
}

fn decode_file_url_for(trimmed: &str, win_rules: bool) -> Option<String> {
    let rest = trimmed.get(..7).filter(|s| s.eq_ignore_ascii_case("file://")).map(|_| &trimmed[7..])?;
    let slash = rest.find('/')?;
    let auth = &rest[..slash];
    if !auth.is_empty() && !auth.eq_ignore_ascii_case("localhost") {
        return None;
    }
    let raw = rest[slash..].split(['?', '#']).next().unwrap_or("");
    let bytes = raw.as_bytes();
    let mut decoded_bytes = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hi = (bytes.get(i + 1).copied()? as char).to_digit(16)? as u8;
            let lo = (bytes.get(i + 2).copied()? as char).to_digit(16)? as u8;
            let b = (hi << 4) | lo;
            if b == 0 {
                return None;
            }
            decoded_bytes.push(b);
            i += 3;
        } else {
            decoded_bytes.push(bytes[i]);
            i += 1;
        }
    }
    let decoded = String::from_utf8(decoded_bytes).ok()?;
    if decoded.chars().any(char::is_control) {
        return None;
    }
    if win_rules {
        let b = decoded.as_bytes();
        if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
            return Some(decoded[1..].to_owned());
        }
        return None;
    }
    decoded.starts_with('/').then_some(decoded)
}

fn normalize_absolute(raw: &str, win_rules: bool) -> Option<String> {
    let fwd = raw.replace('\\', "/");
    let (prefix, rest) = if win_rules {
        let b = fwd.as_bytes();
        if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'/' {
            return None;
        }
        (&fwd[..2], &fwd[3..])
    } else {
        ("", fwd.strip_prefix('/')?)
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in rest.split('/') {
        match seg {
            "" | "." => {}
            ".." => { parts.pop()?; }
            other => parts.push(other),
        }
    }
    Some(format!("{prefix}/{}", parts.join("/")))
}

fn match_workspace_root(att: &SessionAttachment, app: &App, dir: &str, candidate: &str) -> Option<(String, String)> {
    if let Some(rel) = relative_to_root(candidate, dir) {
        return Some((dir.to_owned(), rel));
    }
    if att.server_key.is_sidecar() && att.server.is_local() {
        if let Some(pinned) = app.pinned_local_root(dir)
            && let Some(rel) = relative_to_root(candidate, &pinned)
        {
            return Some((pinned, rel));
        }
        for root in app.browser_file_roots(Some(&att.session_id)) {
            if let Some(rel) = relative_to_root(candidate, &root) {
                return Some((root, rel));
            }
        }
    }
    None
}

fn resolve_file_preview_path(att: &SessionAttachment, app: &App, raw_path: &str) -> Result<(String, String), &'static str> {
    let dir = session_dir(att, app);
    let win_rules = workspace_uses_windows(dir);
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || is_raw_unc_href(trimmed) {
        return Err(REFUSED_MSG);
    }
    let (matched_root, rel) = if trimmed.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("file:")) {
        let local = decode_file_url_for(trimmed, win_rules).ok_or(REFUSED_MSG)?;
        let norm = normalize_absolute(&local, win_rules).ok_or(REFUSED_MSG)?;
        match_workspace_root(att, app, dir, &norm).ok_or(REFUSED_MSG)?
    } else {
        let clean = trimmed.split(['?', '#']).next().unwrap_or(trimmed).trim();
        if clean.is_empty() || is_raw_unc_href(clean) {
            return Err(REFUSED_MSG);
        }
        if opencode_kit::path::is_absolute(clean) {
            let norm = normalize_absolute(clean, win_rules).ok_or(REFUSED_MSG)?;
            match_workspace_root(att, app, dir, &norm).ok_or(REFUSED_MSG)?
        } else {
            let fwd = clean.replace('\\', "/");
            let mut parts: Vec<&str> = Vec::new();
            for seg in fwd.split('/') {
                match seg {
                    "" | "." => {}
                    ".." => { parts.pop().ok_or(REFUSED_MSG)?; }
                    other => parts.push(other),
                }
            }
            let rel = parts.join("/");
            if !preview_path_valid(&rel, win_rules) {
                return Err(REFUSED_MSG);
            }
            (dir.to_owned(), rel)
        }
    };
    if is_html_path(&rel) {
        return Err(REFUSED_MSG);
    }
    if att.server_key.is_sidecar() && att.server.is_local() && !matched_root.is_empty() && !Path::new(&matched_root).join(&rel).is_file() {
        return Err(MISSING_MSG);
    }
    Ok((matched_root, rel))
}

pub(super) fn request(att: &mut SessionAttachment, app: &mut App, raw_path: &str, tx: &mut Tx) -> Outcome {
    let (_, rel) = match resolve_file_preview_path(att, app, raw_path) {
        Ok(resolved) => resolved,
        Err(msg) => return Outcome::fail(failure_code::PREVIEW_UNAVAILABLE, msg),
    };
    let on_screen = is_on_screen_ready(app, att);
    let case_insensitive = workspace_uses_windows(session_dir(att, app));
    let effect = att.pending_previews.step(PreviewEvent::Requested {
        path: rel,
        on_screen,
        case_insensitive,
    });
    let _ = apply_effect(app, &att.session_id, effect, tx);
    Outcome::ok(json!({ "path": raw_path }), Vec::new())
}

pub(super) fn flush(att: &mut SessionAttachment, app: &mut App, tx: &mut Tx) -> bool {
    if !att.pending_previews.has_queued() || !is_on_screen_ready(app, att) {
        return false;
    }
    let effect = att.pending_previews.step(PreviewEvent::SessionReady);
    apply_effect(app, &att.session_id, effect, tx)
}

fn apply_effect(app: &mut App, sid: &str, effect: PreviewEffect, tx: &mut Tx) -> bool {
    match effect {
        PreviewEffect::None => false,
        PreviewEffect::Open(paths) => {
            for path in paths {
                open_preview_file(app, sid, &path, tx);
            }
            true
        }
    }
}

fn open_preview_file(app: &mut App, sid: &str, path: &str, tx: &mut Tx) {
    let force_refresh = crate::files::prepare_preview_reload(app, sid, path);
    app.keeping_keyboard(|s| {
        s.open_workspace_file_viewer(sid, path, false, None, false, tx);
    });
    if force_refresh {
        crate::files::read_file(app, sid, path, true);
    }
}