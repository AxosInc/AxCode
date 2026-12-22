
use opencode_kit::model::ToolStatus;
use serde_json::Value;

use crate::detail::Category;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Explore,
    Edit,
    Run,
    Tool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Line,
    File,
    Event,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    pub name: &'static str,
    pub category: Category,
    pub mode: Mode,
    pub layout: Layout,
    pub alone: bool,
    pub hidden: bool,
}

pub fn current_name(name: &str) -> &str {
    match name {
        "bash" => "shell",
        "task" => "subagent",
        "apply_patch" | "multiedit" => "patch",
        other => other,
    }
}

pub fn rule(name: &str, input: &Value) -> Rule {
    let name = current_name(name);
    let r = |name: &'static str, category, mode, layout| Rule { name, category, mode, layout, alone: false, hidden: false };
    let explore = |n| r(n, Category::Tools, Mode::Explore, Layout::Line);
    let file = |n| r(n, Category::Edit, Mode::Edit, Layout::File);
    match name {
        "read" => explore("read"),
        "list" => explore("list"),
        "glob" => explore("glob"),
        "grep" => explore("grep"),
        "webfetch" => explore("webfetch"),
        "websearch" => explore("websearch"),
        "skill" => explore("skill"),
        "codemode_search" => explore("codemode_search"),
        "edit" => file("edit"),
        "write" => file("write"),
        "patch" => file("patch"),
        "shell" if input["background"] == true => r("shell", Category::Shell, Mode::Run, Layout::Event),
        "shell" => r("shell", Category::Shell, Mode::Run, Layout::Line),
        "execute" => r("execute", Category::Shell, Mode::Run, Layout::Line),
        "subagent" => r("subagent", Category::Subagents, Mode::Tool, Layout::Event),
        "question" => Rule { alone: true, ..r("question", Category::Tools, Mode::Tool, Layout::Line) },
        "todowrite" => Rule { hidden: true, ..r("todowrite", Category::Tools, Mode::Tool, Layout::Line) },
        _ => r("", Category::Tools, Mode::Tool, Layout::Line),
    }
}

pub fn stopped(status: &ToolStatus, metadata: &Value) -> bool {
    if *status != ToolStatus::Error {
        return false;
    }
    let message = opencode_kit::model::tool_error(metadata).unwrap_or("");
    message == "Command cancelled" || crate::timeline::interrupted(message)
}

pub fn script_changes<'a>(name: &str, status: &ToolStatus, metadata: &'a Value) -> impl Iterator<Item = (usize, &'a Value)> + 'a {
    let shown = shows_changes(name, status, metadata);
    metadata["files"].as_array().filter(|_| shown).into_iter().flatten().enumerate().filter(|(_, f)| decodes(f))
}

pub fn script_change_at<'a>(name: &str, status: &ToolStatus, metadata: &'a Value, raw: usize) -> Option<&'a Value> {
    metadata["files"].get(raw).filter(|f| shows_changes(name, status, metadata) && decodes(f))
}

fn shows_changes(name: &str, status: &ToolStatus, metadata: &Value) -> bool {
    name == "execute"
        && *status != ToolStatus::Pending
        && metadata.get("jobID").is_none()
        && !(*status == ToolStatus::Completed && metadata["background"] == true)
}

pub fn count(v: &Value) -> u64 {
    v.as_u64().or_else(|| v.as_f64().filter(|f| f.is_finite() && *f >= 0.0).map(|f| f as u64)).unwrap_or(0)
}

fn decodes(f: &Value) -> bool {
    let Some(o) = f.as_object() else { return false };
    let optional = |k: &str, ok: fn(&Value) -> bool| o.get(k).is_none_or(ok);
    o.get("file").and_then(Value::as_str).is_some_and(|p| !p.is_empty())
        && optional("additions", Value::is_number)
        && optional("deletions", Value::is_number)
        && optional("status", |v| matches!(v.as_str(), Some("added" | "deleted" | "modified")))
        && optional("patch", Value::is_string)
}

pub fn failed(name: &str, status: &ToolStatus, metadata: &Value) -> bool {
    !stopped(status, metadata) && crate::detail::failed(current_name(name), status, metadata)
}