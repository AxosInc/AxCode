
use rune::{Anim, El, Tx};
use rune_kit::diff::{FileDiff, LineKind, Side, parse};
use serde_json::Value;

use opencode_kit::model::ToolStatus;

use crate::App;
use crate::palette::Pal;
use crate::review::REVIEW_KEY;
#[allow(unused_imports)]
pub use crate::review::{Anchor, Located, locate};

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Change { path: String, anchor: Option<Anchor> },
    File { path: String, lines: Option<(u32, u32)> },
}

impl Target {
    pub fn path(&self) -> &str {
        match self {
            Self::Change { path, .. } | Self::File { path, .. } => path,
        }
    }

    pub fn tooltip(&self) -> &'static str {
        match self {
            Self::Change { .. } => "Open change in sidebar",
            Self::File { lines: Some(_), .. } => "Open lines in sidebar",
            Self::File { .. } => "Open file in sidebar",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    pub session: String,
    pub step: String,
    pub tab: String,
    pub before: Option<String>,
}

pub fn target(name: &str, status: &ToolStatus, input: &Value, metadata: &Value, directory: &str) -> Option<Target> {
    if *status != ToolStatus::Completed {
        return None;
    }
    let path_of = |v: &Value| v["filePath"].as_str().or(v["path"].as_str()).or(v["file"].as_str()).map(str::to_owned);
    match name {
        "read" => {
            let path = relative(&path_of(input)?, directory)?;
            let offset = input["offset"].as_u64().map(|n| n.max(1) as u32);
            let lines = offset.map(|a| (a, input["limit"].as_u64().map_or(a, |n| a + (n.max(1) as u32) - 1)));
            Some(Target::File { path, lines })
        }
        "write" => Some(Target::File { path: relative(&path_of(input)?, directory)?, lines: None }),
        "edit" | "multiedit" => {
            let raw = path_of(input)?;
            let path = relative(&raw, directory)?;
            let anchor = metadata_anchor(metadata, &path, directory).or_else(|| edit_anchor(input));
            Some(Target::Change { path, anchor })
        }
        "patch" | "apply_patch" => {
            let first = metadata["files"].as_array().and_then(|fs| fs.iter().find_map(|f| path_of(f).or(f["relativePath"].as_str().map(str::to_owned))));
            let raw = first.or_else(|| patch_files(input["patchText"].as_str()?).into_iter().next())?;
            let path = relative(&raw, directory)?;
            let anchor = metadata_anchor(metadata, &path, directory).or_else(|| input["patchText"].as_str().and_then(|t| patch_text_anchor(t, &path)));
            Some(Target::Change { path, anchor })
        }
        _ => None,
    }
}

pub(crate) fn relative(path: &str, directory: &str) -> Option<String> {
    if path.is_empty()
        || path.starts_with(char::is_whitespace)
        || path.ends_with(char::is_whitespace)
        || browser_policy::is_raw_unc_href(path)
        || path.chars().any(|c| {
            let n = c as u32;
            c.is_control()
                || matches!(
                    n,
                    0x7f..=0x9f | 0x061c | 0x200b..=0x200f | 0x202a..=0x202e | 0x2060 | 0x2066..=0x2069 | 0xfeff
                )
        })
    {
        return None;
    }
    let raw_rel = if opencode_kit::path::is_absolute(path) {
        opencode_kit::path::strip_dir(path, directory)?
    } else {
        path
    };
    let fwd = raw_rel.replace('\\', "/");
    let mut s = fwd.as_str();
    while let Some(rest) = s.strip_prefix("./") {
        s = rest;
    }
    if s.is_empty()
        || s.starts_with('/')
        || s.contains(':')
        || opencode_kit::path::is_absolute(s)
        || browser_policy::is_raw_unc_href(s)
        || browser_policy::is_unc_or_device_path_for(s, true)
    {
        return None;
    }
    for seg in s.split('/') {
        if seg.is_empty()
            || seg == "."
            || seg == ".."
            || seg.ends_with(['.', ' '])
        {
            return None;
        }
        let stem = seg.split('.').next().unwrap_or(seg).trim_end();
        if browser_policy::is_windows_device_name(stem) {
            return None;
        }
    }
    let rel = crate::review::data::normalize_path(s);
    if rel.is_empty() || rel.starts_with('/') || rel.contains(':') || rel.split('/').any(|p| p == "..") {
        return None;
    }
    Some(rel)
}

fn metadata_anchor(metadata: &Value, path: &str, directory: &str) -> Option<Anchor> {
    let files = metadata["files"].as_array()?;
    let entry = files.iter().find(|f| {
        let p = f["file"].as_str().or(f["filePath"].as_str()).or(f["relativePath"].as_str()).unwrap_or("");
        relative(p, directory).as_deref() == Some(path)
    })?;
    let patch = entry["patch"].as_str().or(entry["diff"].as_str())?;
    parse(patch).iter().find_map(first_change)
}

fn first_change(fd: &FileDiff) -> Option<Anchor> {
    let lines = || fd.hunks.iter().flat_map(|h| &h.lines);
    let pick = |kind: LineKind, side: Side| {
        lines()
            .filter(|l| l.kind == kind)
            .find(|l| !l.text.trim().is_empty())
            .or_else(|| lines().find(|l| l.kind == kind))
            .map(|l| Anchor { side, text: l.text.clone(), near: l.number(side) })
    };
    pick(LineKind::Added, Side::New).or_else(|| pick(LineKind::Removed, Side::Old))
}

fn edit_anchor(input: &Value) -> Option<Anchor> {
    let (old, new) = (input["oldString"].as_str().unwrap_or(""), input["newString"].as_str().unwrap_or(""));
    let fresh = |a: &str, b: &str| {
        let seen: Vec<&str> = b.lines().collect();
        a.lines().find(|l| !l.trim().is_empty() && !seen.contains(l)).map(str::to_owned)
    };
    fresh(new, old)
        .map(|text| Anchor { side: Side::New, text, near: None })
        .or_else(|| fresh(old, new).map(|text| Anchor { side: Side::Old, text, near: None }))
}

fn patch_files(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.strip_prefix("*** Update File: ").or_else(|| l.strip_prefix("*** Add File: ")))
        .map(|p| p.trim().to_owned())
        .collect()
}

fn patch_text_anchor(text: &str, path: &str) -> Option<Anchor> {
    let mut inside = false;
    let (mut added, mut removed) = (None, None);
    for l in text.lines() {
        if let Some(p) = l.strip_prefix("*** ") {
            if inside && (added.is_some() || removed.is_some()) {
                break;
            }
            let named = p.split_once(": ").map(|(_, f)| f.trim());
            inside = named.is_some_and(|f| f == path || f.ends_with(&format!("/{path}")));
            continue;
        }
        if !inside {
            continue;
        }
        if let Some(t) = l.strip_prefix('+').filter(|t| !t.trim().is_empty()) {
            added = Some(t.to_owned());
            break;
        }
        if removed.is_none()
            && let Some(t) = l.strip_prefix('-').filter(|t| !t.trim().is_empty())
        {
            removed = Some(t.to_owned());
        }
    }
    added
        .map(|text| Anchor { side: Side::New, text, near: None })
        .or_else(|| removed.map(|text| Anchor { side: Side::Old, text, near: None }))
}

pub fn action(s: &App, p: &Pal, session: &str, call: &session_view::tools::Call) -> Option<El> {
    let directory = s.session(session).map(|i| i.directory.as_str()).unwrap_or("");
    let (id, name, status, input, metadata) = (call.id, call.name, call.status, call.input, call.metadata);
    if matches!(name, "edit" | "multiedit" | "write" | "patch" | "apply_patch") {
        return None;
    }
    let t = target(name, status, input, metadata, directory)?;
    let step = id.to_owned();
    let ink = if s.tool_step_showing(id) { p.text } else { p.icon_muted };
    Some(rune::row()
        .key(format!("open-{id}"))
        .role("button")
        .label(format!("{} {}", crate::turns::tool_title(name), t.path()))
        .help(t.tooltip())
        .size(24.0, 24.0)
        .center()
        .radius(6.0)
        .hover(p.hover)
        .press(p.pressed)
        .hover_motion(Anim::INSTANT, Anim::INSTANT)
        .group_opacity(if session_view::style::hover_none() { 1.0 } else { 0.0 }, 1.0)
        .child(rune::icon(&rune_theme_opencode::icons::SIDEBAR, 14.0).color(ink))
        .on_press_tx({
            let (step, t) = (step.clone(), t.clone());
            move |s: &mut App, tx: &mut Tx| s.open_tool_step(&step, t.clone(), tx)
        })
        .on_double_press_tx(move |s: &mut App, tx: &mut Tx| {
            if !s.tool_step_showing(&step) {
                s.open_tool_step(&step, t.clone(), tx);
            }
        }))
}

impl App {
    pub fn tool_step_target(&self, id: &str) -> Option<Target> {
        let sid = self.active_session_id()?;
        let directory = self.session(sid).map(|i| i.directory.as_str()).unwrap_or("");
        self.transcripts.get(sid)?.messages.iter().find_map(|m| match m {
            opencode_kit::model::Message::Assistant(a) => a.parts.iter().find_map(|p| match p {
                opencode_kit::model::Part::Tool { id: i, name, status, input, metadata, .. } if i == id => target(name, status, input, metadata, directory),
                _ => None,
            }),
            _ => None,
        })
    }

    pub fn press_tool_step(&mut self, id: &str, tx: &mut Tx) {
        if let Some(t) = self.tool_step_target(id) {
            self.open_tool_step(id, t, tx);
        }
    }

    pub fn tool_step_showing(&self, step: &str) -> bool {
        self.workspace_panes.tool_open.as_ref().is_some_and(|o| o.step == step && self.showing(o))
    }

    fn showing(&self, o: &Opened) -> bool {
        self.active_session_id() == Some(o.session.as_str())
            && self.side_open()
            && self.resolve_side_region().and_then(|r| r.active.clone()).as_deref() == Some(o.tab.as_str())
    }

    pub fn open_tool_step(&mut self, step: &str, target: Target, tx: &mut Tx) {
        tx.keep_on_screen(format!("tool-{step}"));
        if self.tool_step_showing(step) {
            self.dismiss_tool_step(tx);
            return;
        }
        let Some(sid) = self.active_session_id().map(str::to_owned) else { return };
        let was = crate::panels::panes_shown(self);
        let before = match self.workspace_panes.tool_open.take().filter(|o| self.showing(o)) {
            Some(o) => o.before,
            None if self.side_open() => self.resolve_side_region().and_then(|r| r.active.clone()),
            None => None,
        };
        let tab = match target {
            Target::Change { path, anchor } => self.open_change(&sid, &path, anchor.as_ref(), tx),
            Target::File { path, lines } => {
                self.open_workspace_file_at(&path, false, lines, tx);
                crate::files::data::file_tab_key(&path)
            }
        };
        self.kernel.slots.get_mut(&crate::panels::SIDE).focus.blur();
        *self.workspace_panes.tool_open = Some(Opened { session: sid, step: step.to_owned(), tab, before });
        crate::panels::state::finish_show_pane_tab(self, was, tx);
    }

    fn open_change(&mut self, sid: &str, path: &str, anchor: Option<&Anchor>, tx: &mut Tx) -> String {
        self.show_pane_tab(tx, |s| s.show_side_tab(sid, REVIEW_KEY, None));
        self.ensure_session_review(sid);
        let Some(sr) = self.kernel.slots.get_mut(&crate::review::REVIEW).sessions.get_mut(sid) else { return REVIEW_KEY.to_owned() };
        if let crate::review::Load::Loading { focus } = &mut sr.load {
            *focus = Some((path.to_owned(), anchor.cloned()));
            return REVIEW_KEY.to_owned();
        }
        if self.focus_review_change(sid, path, anchor, tx) {
            return REVIEW_KEY.to_owned();
        }
        let line = anchor.and_then(|a| a.near).map(|n| (n, n));
        self.open_workspace_file_at(path, false, line, tx);
        crate::files::data::file_tab_key(path)
    }

    pub fn focus_review_change(&mut self, sid: &str, path: &str, anchor: Option<&Anchor>, tx: &mut Tx) -> bool {
        crate::review::focus_change(self, sid, path, anchor, tx)
    }

    pub(crate) fn tool_view_open(&self) -> bool {
        self.workspace_panes.tool_open.as_ref().is_some_and(|o| self.showing(o))
    }

    pub fn dismiss_tool_step(&mut self, tx: &mut Tx) -> bool {
        let Some(o) = self.workspace_panes.tool_open.take() else { return false };
        if !self.showing(&o) {
            return false;
        }
        tx.keep_on_screen(format!("tool-{}", o.step));
        match o.before {
            Some(tab) => {
                self.select_side_tab(&tab, tx);
                self.kernel.slots.get_mut(&crate::panels::SIDE).focus.blur();
            }
            None => {
                self.session_side_mut(&o.session).visibility.step(false);
                self.kernel.slots.get_mut(&crate::panels::SIDE).focus.blur();
            }
        }
        true
    }
}