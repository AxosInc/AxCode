
pub mod codemode;
mod console;
mod details;
mod diff;
pub mod error;
mod execute;
mod files;
mod lists;
mod log;
pub mod script;
pub(crate) mod plain;

use std::borrow::Cow;
use std::hash::{Hash, Hasher};

use opencode_kit::model::{self, ToolStatus};
use rune::{El, col, el, row, text};
use serde_json::Value;

use crate::TimelineHost;
use crate::focus::FocusExt;
use crate::palette::Pal;
use crate::style::{HOVER_FADE, TOOL_CODE, UI, arrow, readable};

pub use console::{console_open, follow as shell_follow};
pub use details::overlay as details_overlay;
pub use files::{draws_card as file_draws_card, group as file_group, is_file_tool, shut_group};
pub use execute::script_output_text;
pub use lists::{read_group, skill_group, skill_name};
pub use plain::strip_ansi;

pub(crate) fn preview_words<S: TimelineHost>(p:&Pal, head:&str)->El {log::visible::<S>(p,head,TOOL_CODE,p.muted,true,20.0)}

pub(crate) fn raw_output<S: TimelineHost>(s: &S, session: &str, id: &str) -> Option<String> {
    console::with_call(s, session, id, |c| console::current_output(s, &c).to_owned())
}

pub const TEXT_CONTEXT: u32 = 4;

#[derive(Clone, Copy)]
pub struct Call<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub status: &'a ToolStatus,
    pub input: &'a Value,
    pub metadata: &'a Value,
}

#[derive(Clone, Copy)]
pub struct Ctx<'a> {
    pub session: &'a str,
    pub live: bool,
    pub sticky: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Pending,
    Running,
    Stopped,
    Completed,
    Errored,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fold {
    Collapsed,
    Expanded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    pub phase: Phase,
    pub fold: Fold,
    pub shutting: bool,
}

impl Display {
    pub fn of<S: TimelineHost>(s: &S, cx: Ctx, c: &Call, opens: bool) -> Self {
        let phase = match c.status {
            ToolStatus::Pending if cx.live => Phase::Pending,
            ToolStatus::Running if cx.live => Phase::Running,
            ToolStatus::Pending | ToolStatus::Running => Phase::Stopped,
            ToolStatus::Completed => Phase::Completed,
            ToolStatus::Error => Phase::Errored,
        };
        let disclosure = key(c.id);
        let open = opens && crate::disclosure::is_open(s, &disclosure, default_open(s, c));
        let shutting = opens && !open && crate::disclosure::is_shutting(s, &disclosure);
        let fold = if open { Fold::Expanded } else { Fold::Collapsed };
        Display { phase, fold, shutting }
    }

    pub fn busy(self) -> bool {
        matches!(self.phase, Phase::Pending | Phase::Running)
    }

    pub fn open(self) -> bool {
        self.fold == Fold::Expanded
    }

    pub fn mounted(self) -> bool {
        self.open() || self.shutting
    }
}

pub fn default_open<S: TimelineHost>(s: &S, c: &Call) -> bool {
    let d = s.timeline_detail();
    let category = crate::detail::tool_category(c.name);
    if d.placement(category) == crate::detail::Placement::Hidden && crate::detail::failed(c.name, c.status, c.metadata) {
        return true;
    }
    category == crate::detail::Category::Shell && c.name != "execute" && d.expanded(category)
}

pub fn busy(status: &ToolStatus, live: bool) -> bool {
    live && matches!(status, ToolStatus::Pending | ToolStatus::Running)
}

pub fn key(id: &str) -> String {
    format!("tool:{id}")
}

pub fn sub_key(id: &str, part: impl std::fmt::Display) -> String {
    format!("tool:{id}/{part}")
}

pub fn shows_body<S: TimelineHost>(s: &S, cx: Ctx, c: &Call) -> bool {
    shows_body_with(s, cx, c, false)
}

pub fn shows_body_with<S: TimelineHost>(s: &S, cx: Ctx, c: &Call, after_changes: bool) -> bool {
    let cx = if opencode_kit::model::shell_message(c.metadata) { Ctx { live: true, ..cx } } else { cx };
    let stopped_shell = matches!(c.name, "shell" | "bash") && crate::activity::rules::stopped(c.status, c.metadata);
    let script_error = c.name == "execute" && c.metadata["scriptError"].as_bool() == Some(true);
    if *c.status == ToolStatus::Error && (script_error || c.name != "execute") && !stopped_shell {
        return crate::disclosure::is_open(s, &key(c.id), default_open(s, c));
    }
    match c.name {
        "shell" if opencode_kit::model::shell_message(c.metadata) => {
            let has_err = matches!(c.metadata["status"].as_str(), Some("timeout" | "killed"))
                || (c.metadata["status"].as_str() == Some("exited") && c.metadata["exit"].as_i64().is_some_and(|e| e != 0));
            has_err || matches!(log::Excerpt::new(console::current_output(s, c)), log::Excerpt::Ends { .. }) || Display::of(s, cx, c, true).open()
        }
        "shell" | "bash" => matches!(log::Excerpt::new(console::current_output(s, c)), log::Excerpt::Ends { .. }) || Display::of(s, cx, c, true).open(),
        "execute" if s.full_codemode(cx.session) && !s.flatten_code_mode() => {
            let call = if crate::activity::rules::stopped(c.status, c.metadata) {
                Call { status: &ToolStatus::Completed, ..*c }
            } else {
                *c
            };
            execute::shows_flat_body(&call, after_changes)
        }
        "execute" => false,
        "edit" | "multiedit" | "write" | "patch" | "apply_patch" => files::draws_card(c),
        "websearch" => {
            let out = output(c);
            let opens = !busy(c.status, cx.live) && (out.len() > 8192 || !plain::urls(out).is_empty());
            Display::of(s, cx, c, opens).open()
        }
        name if crate::turns::codemode::split_tool_namespace(name).is_some() => {
            let repeat = crate::turns::codemode::repeat_count_of(c.metadata);
            let opens = codemode::mcp_expandable_in(c.input, name, repeat, lists::column(cx.session));
            Display::of(s, cx, c, opens).open()
        }
        _ => false,
    }
}

pub fn view<S: TimelineHost>(s: &S, p: &Pal, cx: Ctx, c: &Call) -> El {
    view_with(s, p, cx, c, false)
}

pub fn view_with<S: TimelineHost>(s: &S, p: &Pal, cx: Ctx, c: &Call, after_changes: bool) -> El {
    let cx = if opencode_kit::model::shell_message(c.metadata) { Ctx { live: true, ..cx } } else { cx };
    let build = || {
        let stopped_shell = matches!(c.name, "shell" | "bash") && crate::activity::rules::stopped(c.status, c.metadata);
        let script_error = c.name == "execute" && c.metadata["scriptError"].as_bool() == Some(true);
        if *c.status == ToolStatus::Error && (script_error || c.name != "execute") && !stopped_shell {
            return error::card(s, p, cx.session, c);
        }
        match c.name {
            "shell" if opencode_kit::model::shell_message(c.metadata) => shell_message(s, p, cx, c),
            "shell" | "bash" => console::shell(s, p, cx, c),
            "execute" if s.full_codemode(cx.session) && !s.flatten_code_mode() => {
                if crate::activity::rules::stopped(c.status, c.metadata) {
                    let call = Call { status: &ToolStatus::Completed, ..*c };
                    execute::execute(s, p, cx, &call, after_changes)
                } else {
                    execute::execute(s, p, cx, c, after_changes)
                }
            }
            "execute" => codemode::script_tool(s, p, cx, c),
            crate::turns::codemode::CODEMODE_SEARCH_TOOL => codemode::codemode_search_tool(s, p, cx, c),
            crate::turns::codemode::CODEMODE_LLM_TOOL => codemode::codemode_llm_tool(s, p, cx, c),
            "edit" | "multiedit" | "write" | "patch" | "apply_patch" => files::group(s, p, cx, &[*c]),
            "read" if crate::turns::codemode::repeat_count_of(c.metadata).is_some() => codemode::repeated_read_tool(s, p, cx, c),
            "read" => lists::read(s, p, cx, c),
            "list" | "glob" | "grep" => lists::search(s, p, cx, c),
            "webfetch" => lists::webfetch(s, p, cx, c),
            "websearch" => lists::websearch(s, p, cx, c),
            "skill" => lists::skill_group(s, p, cx, &[*c]),
            name if crate::turns::codemode::split_tool_namespace(name).is_some() => codemode::mcp_tool(s, p, cx, c),
            _ => lists::generic(s, p, cx, c),
        }
    };
    cached_with(s, p, cx, &[*c], after_changes, build)
}

fn shell_message<S: TimelineHost>(s: &S, p: &Pal, cx: Ctx, c: &Call) -> El {
    let call = col().key("shell-message");
    let call = if Display::of(s, cx, c, true).open() { call.self_start() } else { call.w_full() };
    let call = call.child(console::shell(s, p, cx, c));
    let error = match c.metadata["status"].as_str() {
        Some("timeout") => opencode_i18n::t!("ui.tool.shell.timeout").to_string(),
        Some("killed") => opencode_i18n::t!("ui.tool.shell.cancelled").to_string(),
        Some("exited") if c.metadata["exit"].as_i64().is_some_and(|e| e != 0) => {
            opencode_i18n::t!("ui.tool.shell.exit", code = c.metadata["exit"].to_string()).to_string()
        }
        _ => return call,
    };
    let id = format!("{}-error", c.id);
    let metadata = opencode_kit::model::tool_error_metadata(&error);
    let failed = Call { id: &id, name: c.name, status: &ToolStatus::Error, input: c.input, metadata: &metadata };
    let wide = error::shut_width(s, cx.session, &failed).min(lists::column(cx.session));
    call.min_w(wide).child(error::card_with(s, p, cx.session, &failed, false, 24.0))
}

pub fn cached<S: TimelineHost>(s: &S, p: &Pal, cx: Ctx, calls: &[Call], build: impl FnOnce() -> El) -> El {
    cached_with(s, p, cx, calls, false, build)
}

fn cached_with<S: TimelineHost>(s: &S, p: &Pal, cx: Ctx, calls: &[Call], after_changes: bool, build: impl FnOnce() -> El) -> El {
    let Some(first) = calls.first() else { return col() };
    if !s.reduced_motion() && calls.iter().any(|c| busy(c.status, cx.live)) {
        return build();
    }
    let mut h = std::hash::DefaultHasher::new();
    (cx.session, cx.live, cx.sticky.to_bits(), crate::scroller::device_scale().to_bits(), p.theme, p.generation, p.dark, opencode_i18n::locale().id(), crate::style::hover_none(), s.reduced_motion(), s.session_directory(cx.session), s.timeline_detail()).hash(&mut h);
    let flatten = s.flatten_code_mode();
    let flat = s.full_codemode(cx.session) && !flatten;
    (s.full_codemode(cx.session), flatten, after_changes).hash(&mut h);
    let copied = crate::copied::current(s);
    for c in calls {
        (c.id, c.name, std::mem::discriminant(c.status), s.tool_row_action_version(c.id)).hash(&mut h);
        fingerprint(c.input, &mut h);
        if c.name == "execute" {
            let (_, shown) = execute::shown_calls(s, c.id);
            fingerprint_execute_metadata(c, shown, flat, &mut h);
        } else {
            fingerprint(c.metadata, &mut h);
        }
        console::follow(c, |_| false).and_then(|(id, _)| s.shell_output(id)).map(str::len).hash(&mut h);
        s.expanded().stamp(&key(c.id)).hash(&mut h);
        copied.iter().filter(|k| k.contains(c.id)).for_each(|k| k.hash(&mut h));
    }
    rune::memo(format!("tm-{}", first.id), h.finish(), || col().w_full().child(build()))
}

fn fingerprint_execute_metadata(c: &Call, shown: usize, flat: bool, h: &mut impl Hasher) {
    let Some(o) = c.metadata.as_object() else {
        fingerprint(c.metadata, h);
        return;
    };
    (5u8, o.len()).hash(h);
    let need_error_scan = !flat || execute::has_error(c);
    for (k, x) in o {
        k.hash(h);
        if k == "toolCalls"
            && let Value::Array(a) = x
        {
            let mut valid_tail = 0usize;
            let mut start = a.len();
            for (idx, item) in a.iter().enumerate().rev() {
                if item["tool"].is_string() {
                    valid_tail += 1;
                    start = idx;
                    if valid_tail == shown {
                        break;
                    }
                }
            }
            let valid_before = a[..start].iter().filter(|v| v["tool"].is_string()).count();
            (4u8, a.len(), valid_before + valid_tail).hash(h);
            for item in a[start..].iter().filter(|v| v["tool"].is_string()) {
                fingerprint(item, h);
            }
            if need_error_scan && start > 0 {
                let first_err = a[..start].iter().position(|v| v["tool"].is_string() && v["status"] == "error");
                let last_err = a[..start].iter().rposition(|v| v["tool"].is_string() && v["status"] == "error");
                (first_err, last_err).hash(h);
                if let Some(i) = first_err {
                    fingerprint(&a[i], h);
                }
            }
        } else {
            fingerprint(x, h);
        }
    }
}

fn fingerprint(v: &Value, h: &mut impl Hasher) {
    match v {
        Value::Null => 0u8.hash(h),
        Value::Bool(b) => (1u8, b).hash(h),
        Value::Number(n) => (2u8, n.as_f64().map(f64::to_bits)).hash(h),
        Value::String(s) => {
            let b = s.as_bytes();
            (3u8, b.len(), &b[..b.len().min(32)], &b[b.len().saturating_sub(32)..]).hash(h);
        }
        Value::Array(a) => {
            (4u8, a.len()).hash(h);
            a.iter().for_each(|x| fingerprint(x, h));
        }
        Value::Object(o) => {
            (5u8, o.len()).hash(h);
            for (k, x) in o {
                k.hash(h);
                fingerprint(x, h);
            }
        }
    }
}

#[derive(Default)]
pub struct Trigger {
    pub title: Cow<'static, str>,
    pub compact: bool,
    pub subtitle: Option<String>,
    pub args: Vec<String>,
    pub matches: Option<String>,
    pub code: bool,
    pub link: Option<El>,
    pub tag: Option<(String, bool)>,
}

pub enum Press {
    None,
    Toggle(String),
}

#[allow(clippy::too_many_arguments)]
pub fn trigger<S: TimelineHost>(s: &S, p: &Pal, cx: Ctx, c: &Call, d: Display, t: Trigger, press: Press, action: Option<El>) -> El {
    let id = format!("tool-{}", c.id);
    let gap = if t.compact { 6.0 } else { 8.0 };
    let mut words = row().key("words").gap(gap).center_y().shrink().min_w(0.0).child(title(s, p, &t.title, UI, d));
    if let Some(sub) = t.subtitle.map(plain::one_line_owned).filter(|x| !x.is_empty()) {
        let font = if t.code { TOOL_CODE.lh(16.0) } else { UI.features("\"tnum\"") };
        let dir = if t.code { rune::Direction::Ltr } else { rune::Direction::Auto };
        let sub_el = readable(p, text(sub).key("subtitle").dir(dir).font(font).color(p.text).truncate_fade()).shrink().min_w(0.0);
        words = words.child(if t.code { crate::style::align_baseline(sub_el, UI, font) } else { sub_el });
    }
    for (k, a) in t.args.into_iter().enumerate() {
        let a = plain::one_line_owned(a);
        if a.is_empty() {
            continue;
        }
        words = words.child(readable(p, text(a).key(format!("arg-{k}")).dir(rune::Direction::Auto).font(UI.features("\"tnum\"")).color(p.text).truncate_fade()).shrink().min_w(0.0));
    }
    if let Some(l) = t.link {
        words = words.child(l);
    }
    if let Some(m) = t.matches {
        let dot = el().key("dot").size(6.0, 6.0).center().child(el().size(2.25, 2.25).radius(1.125).fill(p.icon_muted));
        words = words.child(dot).child(text(m).key("matches").font(UI).color(p.muted));
    }
    if let Some((label, danger)) = t.tag {
        words = words.child(crate::activity::tag(p, &label, danger));
    }
    if let Some(badge) = codemode::repeat_badge(p, crate::turns::codemode::repeat_count_of(c.metadata)) {
        words = words.child(badge);
    }
    let mut button = row().key(id.clone()).h(28.0).gap(if t.compact { 6.0 } else { 0.0 }).center_y().shrink().min_w(0.0).child(words);
    if let Press::Toggle(k) = press {
        let a = el().key("arrow").w(if t.compact { 16.0 } else { 24.0 }).h(24.0).center().child(arrow(p, d.open()));
        button = button
            .child(if d.open() || crate::style::hover_none() { a } else { a.group_opacity(0.0, 1.0) })
            .role("button")
            .label(t.title.into_owned())
            .expanded(d.open())
            .radius(4.0)
            .focus_default(p)
            .hover_group_focus()
            .hover_motion(HOVER_FADE, HOVER_FADE)
            .on_press_tx(crate::disclosure::set::<S>(k, default_open(s, c), id));
    }
    let code_act = source_execute_code_action(s, p, cx.session, c);
    let host = s.tool_row_action(p, cx.session, c);
    let actions: Vec<El> = action.into_iter().chain(code_act).chain(host).collect();
    let line = row().key("line").w_full().h(28.0).gap(2.0).center_y().animate_layout();
    if actions.is_empty() {
        return line.child(button.grow(1.0));
    }
    line.child(button).child(row().key("actions").gap(2.0).center_y().children(actions))
}

fn title<S: TimelineHost>(s: &S, p: &Pal, t: &str, font: rune::TextStyle, d: Display) -> El {
    if d.busy() {
        return crate::working::shimmer(s, p, t, font, 0.0).key("title");
    }
    text(t.to_owned()).key("title").font(font).color(p.muted)
}

pub(super) fn source_execute_code_action<S: TimelineHost>(s: &S, p: &Pal, session: &str, c: &Call) -> Option<El> {
    if !s.flatten_code_mode() {
        return None;
    }
    let script_error = c.name == "execute" && c.metadata["scriptError"].as_bool() == Some(true);
    if c.name == "execute" && !script_error {
        return None;
    }
    if c.metadata["fromExecute"].as_bool() != Some(true) {
        return None;
    }
    let source_id = c.metadata["sourceCallID"].as_str()?;
    let viewable = s.with_transcript(session, |t| details::can_view_code(t, source_id)).unwrap_or(false);
    viewable.then(|| execute::view_code_button::<S>(p, session, source_id).ml(4.0))
}

pub fn still(line: El) -> El {
    col().w_full().hover_group_focus().child(line)
}

pub fn body(content: El, rail: bool, gap: f32) -> El {
    let b = col().key("body").w_full().pt(gap).child(content);
    if rail { b.pl(12.0) } else { b }
}

pub fn disclosure<S: TimelineHost>(s: &S, line: El, d: Display, content: impl FnOnce() -> El) -> El {
    let c = col().w_full().hover_group_focus().child(line);
    if !d.mounted() {
        return c;
    }
    let body = crate::disclosure::reveal(s.knobs(), content());
    c.child(crate::disclosure::body_slot(body, d.shutting))
}

pub fn output<'a>(c: &Call<'a>) -> &'a str {
    model::tool_output(c.status, c.metadata).unwrap_or("")
}

pub fn field<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v[k].as_str().filter(|s| !s.is_empty())
}

pub fn path(input: &Value) -> Option<&str> {
    field(input, "filePath").or_else(|| field(input, "path"))
}

pub fn file_name(path: &str) -> &str {
    path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(path)
}

pub fn relative<'a>(path: &'a str, directory: Option<&str>) -> &'a str {
    let Some(dir) = directory.filter(|d| !d.is_empty() && *d != "/" && *d != "\\") else { return path };
    let win = is_windows_path(dir);
    let dir = dir.trim_end_matches(['/', '\\']);
    let rest = if win { strip_windows_prefix(path, dir) } else { path.strip_prefix(dir) };
    match rest {
        Some("") => "",
        Some(r) => r.strip_prefix('/').or_else(|| win.then(|| r.strip_prefix('\\')).flatten()).unwrap_or(path),
        None => path,
    }
}

fn is_windows_path(s: &str) -> bool {
    let b = s.as_bytes();
    (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':') || s.contains('\\')
}

fn strip_windows_prefix<'a>(path: &'a str, dir: &str) -> Option<&'a str> {
    let (pb, db) = (path.as_bytes(), dir.as_bytes());
    if pb.len() < db.len() || !path.is_char_boundary(db.len()) {
        return None;
    }
    let drive = db.len() >= 2 && db[0].is_ascii_alphabetic() && db[1] == b':';
    for (i, (&p, &d)) in pb.iter().zip(db.iter()).enumerate() {
        let eq = if i == 0 && drive {
            p.eq_ignore_ascii_case(&d)
        } else if d == b'\\' || d == b'/' {
            p == b'\\' || p == b'/'
        } else {
            p == d
        };
        if !eq {
            return None;
        }
    }
    Some(&path[db.len()..])
}

pub fn session_relative<'a, S: TimelineHost>(s: &S, session: &str, path: &'a str) -> &'a str {
    relative(path, s.session_directory(session))
}

pub fn directory<S: TimelineHost>(s: &S, session: &str, path: &str) -> Option<String> {
    let rel = session_relative(s, session, path);
    Some(if rel.is_empty() { "/".to_owned() } else { rel.to_owned() })
}

pub fn files_count(n: usize) -> String {
    format!("{n} {}", opencode_i18n::plural_text(opencode_i18n::plural_key!("ui.common.file"), n as u64))
}