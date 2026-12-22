
use std::borrow::Cow;

use opencode_kit::model::{Attachment, ToolStatus};
use serde_json::{Map, Value, json};

use crate::activity::rules;
use crate::tools::strip_ansi;

pub const FLATTEN_THRESHOLD: usize = 10;

pub const CODEMODE_SEARCH_TOOL: &str = "codemode_search";
pub const CODEMODE_LLM_TOOL: &str = "codemode_llm";

#[derive(Clone, Debug, PartialEq)]
pub struct CollapsedCall {
    pub tool: String,
    pub status: ToolStatus,
    pub input: Value,
    pub count: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SyntheticTool {
    pub id: String,
    pub name: String,
    pub status: ToolStatus,
    pub input: Value,
    pub metadata: Value,
    pub files: Vec<Attachment>,
}

pub fn split_tool_namespace(name: &str) -> Option<(&str, &str)> {
    let dot = name.find('.')?;
    if dot == 0 || dot == name.len() - 1 {
        return None;
    }
    Some((&name[..dot], &name[dot + 1..]))
}

pub fn repeat_count_of(metadata: &Value) -> Option<u64> {
    metadata["repeatCount"].as_u64().filter(|&n| n > 1)
}

pub fn normalized_tool_name(raw: &Value) -> Option<(Cow<'_, str>, ToolStatus)> {
    let obj = raw.as_object()?;
    let tool = obj.get("tool")?.as_str()?;
    let status = match obj.get("status")?.as_str()? {
        "running" => ToolStatus::Running,
        "completed" => ToolStatus::Completed,
        "error" => ToolStatus::Error,
        _ => return None,
    };
    let name = match tool {
        "Bun" => match obj.get("input").and_then(|v| v.as_object()).and_then(|m| m.get("method")).and_then(Value::as_str) {
            Some("file") => Cow::Borrowed("read"),
            Some("write") => Cow::Borrowed("write"),
            Some("Glob" | "glob") => Cow::Borrowed("glob"),
            Some(m) => Cow::Owned(format!("Bun.{m}")),
            None => Cow::Borrowed("Bun"),
        },
        "fetch" => Cow::Borrowed("webfetch"),
        "search" => Cow::Borrowed(CODEMODE_SEARCH_TOOL),
        "agent" => Cow::Borrowed("subagent"),
        "llm" => Cow::Borrowed(CODEMODE_LLM_TOOL),
        other => Cow::Borrowed(rules::current_name(other)),
    };
    Some((name, status))
}

pub fn collapse_execute_calls(metadata: &Value) -> Vec<CollapsedCall> {
    collapse_execute_calls_capped(metadata, None).unwrap_or_default()
}

fn collapse_execute_calls_capped(metadata: &Value, max_distinct: Option<usize>) -> Option<Vec<CollapsedCall>> {
    let Some(raw) = metadata["toolCalls"].as_array() else {
        return Some(Vec::new());
    };
    let mut result: Vec<CollapsedCall> = Vec::with_capacity(max_distinct.map_or(raw.len().min(16), |m| m.min(raw.len())));
    for item in raw {
        let Some((tool, status)) = normalized_tool_name(item) else {
            continue;
        };
        let raw_input = item.get("input").filter(|v| v.is_object());
        if let Some(prev) = result.last_mut()
            && prev.tool == tool.as_ref()
            && input_matches_normalized(item, raw_input, &prev.input)
        {
            prev.count += 1;
            prev.status = if prev.status == ToolStatus::Running || status == ToolStatus::Running {
                ToolStatus::Running
            } else {
                status
            };
            continue;
        }
        if max_distinct.is_some_and(|cap| result.len() >= cap) {
            return None;
        }
        let input = normalize_execute_input(item, raw_input);
        result.push(CollapsedCall { tool: tool.into_owned(), status, input, count: 1 });
    }
    Some(result)
}

pub fn should_flatten(status: &ToolStatus, collapsed: &[CollapsedCall]) -> bool {
    *status != ToolStatus::Pending && !collapsed.is_empty() && collapsed.len() <= FLATTEN_THRESHOLD
}

pub fn flatten_execute_parts(
    parent_id: &str,
    status: &ToolStatus,
    metadata: &Value,
    files: &[Attachment],
    script_diffs: bool,
    execute_block: bool,
) -> Option<Vec<SyntheticTool>> {
    if execute_block || *status == ToolStatus::Pending {
        return None;
    }
    let collapsed = collapse_execute_calls_capped(metadata, Some(FLATTEN_THRESHOLD))?;
    if !should_flatten(status, &collapsed) {
        return None;
    }
    let has_script_files = script_diffs && rules::script_changes("execute", status, metadata).next().is_some();
    let error_text = script_runtime_error(status, metadata);
    let last_call_failed = collapsed.last().is_some_and(|c| c.status == ToolStatus::Error);
    let images: Vec<Attachment> = files.iter().filter(|f| f.mime.starts_with("image/")).cloned().collect();
    let mut parts: Vec<SyntheticTool> = Vec::with_capacity(collapsed.len() + 1);
    for (index, call) in collapsed.iter().enumerate() {
        if has_script_files && is_edit_tool(&call.tool) && call.status != ToolStatus::Error {
            continue;
        }
        let part_id = format!("{parent_id}:call:{index}");
        let call_error = (call.status == ToolStatus::Error).then(|| {
            if index + 1 == collapsed.len()
                && let Some(err) = &error_text
            {
                err.clone()
            } else {
                format!("{} failed", call.tool)
            }
        });
        parts.push(synthetic_tool(parent_id, part_id, call, call_error));
    }
    if !images.is_empty()
        && let Some(target) = parts.iter_mut().rev().find(|p| p.status == ToolStatus::Completed)
    {
        target.files = images;
    }
    if let Some(err) = error_text
        && !last_call_failed
    {
        let mut metadata = opencode_kit::model::tool_error_metadata(&err);
        if let Some(m) = metadata.as_object_mut() {
            m.insert("fromExecute".into(), Value::Bool(true));
            m.insert("sourceCallID".into(), Value::String(parent_id.to_owned()));
            m.insert("scriptError".into(), Value::Bool(true));
        }
        parts.push(SyntheticTool {
            id: format!("{parent_id}:error"),
            name: "execute".into(),
            status: ToolStatus::Error,
            input: json!({}),
            metadata,
            files: Vec::new(),
        });
    }
    Some(parts)
}

pub fn resolve_execute_part(
    parent_id: &str,
    status: &ToolStatus,
    metadata: &Value,
    files: &[Attachment],
    call_index: Option<u32>,
    _script_diffs: bool,
) -> Option<SyntheticTool> {
    let target_id = match call_index {
        Some(idx) => format!("{parent_id}:call:{idx}"),
        None => format!("{parent_id}:error"),
    };
    flatten_execute_parts(parent_id, status, metadata, files, true, false)
        .and_then(|parts| parts.into_iter().find(|p| p.id == target_id))
        .or_else(|| {
            flatten_execute_parts(parent_id, status, metadata, files, false, false)?
                .into_iter()
                .find(|p| p.id == target_id)
        })
}

pub fn execute_flattened_signature(
    parent_id: &str,
    status: &ToolStatus,
    metadata: &Value,
    files: &[Attachment],
    script_diffs: bool,
    execute_block: bool,
) -> String {
    let Some(parts) = flatten_execute_parts(parent_id, status, metadata, files, script_diffs, execute_block) else {
        return "script".into();
    };
    let mut sig = String::from("flat:");
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            sig.push('|');
        }
        let st = match part.status {
            ToolStatus::Pending => "p",
            ToolStatus::Running => "r",
            ToolStatus::Completed => "c",
            ToolStatus::Error => "e",
        };
        sig.push_str(&part.id);
        sig.push(':');
        sig.push_str(&part.name);
        sig.push(':');
        sig.push_str(st);
    }
    sig
}

pub fn script_runtime_error(status: &ToolStatus, metadata: &Value) -> Option<String> {
    if rules::stopped(status, metadata) {
        return None;
    }
    if *status != ToolStatus::Error && metadata["error"].as_bool() != Some(true) {
        return None;
    }
    let raw = (*status == ToolStatus::Error)
        .then(|| opencode_kit::model::tool_error(metadata))
        .flatten()
        .or_else(|| opencode_kit::model::tool_output(status, metadata))?;
    let clean = strip_ansi(raw);
    let trimmed = clean.trim_start().strip_prefix("Error:").unwrap_or(&clean).trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn synthetic_tool(parent_id: &str, part_id: String, call: &CollapsedCall, call_error: Option<String>) -> SyntheticTool {
    let mut metadata = match call_error {
        Some(err) => opencode_kit::model::tool_error_metadata(&err),
        None => json!({}),
    };
    if let Some(m) = metadata.as_object_mut() {
        m.insert("fromExecute".into(), Value::Bool(true));
        m.insert("sourceCallID".into(), Value::String(parent_id.to_owned()));
        if call.count > 1 {
            m.insert("repeatCount".into(), Value::Number(call.count.into()));
        }
        if call.tool == "subagent" && call.status == ToolStatus::Completed {
            m.insert("status".into(), Value::String("completed".into()));
        }
    }
    SyntheticTool {
        id: part_id,
        name: call.tool.clone(),
        status: call.status.clone(),
        input: call.input.clone(),
        metadata,
        files: Vec::new(),
    }
}

fn input_matches_normalized(raw: &Value, raw_input: Option<&Value>, prev_input: &Value) -> bool {
    let tool = raw["tool"].as_str().unwrap_or("");
    let Some(prev_obj) = prev_input.as_object() else {
        return false;
    };
    let empty = Map::new();
    let in_obj = raw_input.and_then(Value::as_object).unwrap_or(&empty);
    match tool {
        "Bun" => match in_obj.get("method").and_then(Value::as_str) {
            Some("file" | "write") => picked_eq(in_obj, prev_obj, &["path"]),
            Some("Glob" | "glob") => {
                let pat = in_obj.get("pattern").or_else(|| in_obj.get("path")).filter(|v| !v.is_null());
                match pat {
                    Some(p) => prev_obj.len() == 1 && prev_obj.get("pattern") == Some(p),
                    None => prev_obj.is_empty(),
                }
            }
            _ => in_obj == prev_obj,
        },
        "fetch" => picked_eq(in_obj, prev_obj, &["url", "method"]),
        "agent" => normalize_execute_input(raw, raw_input) == *prev_input,
        _ => in_obj == prev_obj,
    }
}

fn picked_eq(in_obj: &Map<String, Value>, prev_obj: &Map<String, Value>, keys: &[&str]) -> bool {
    let mut expected = 0usize;
    for &k in keys {
        if let Some(v) = in_obj.get(k) {
            expected += 1;
            if prev_obj.get(k) != Some(v) {
                return false;
            }
        }
    }
    prev_obj.len() == expected
}

fn normalize_execute_input(raw: &Value, raw_input: Option<&Value>) -> Value {
    let tool = raw["tool"].as_str().unwrap_or("");
    let Some(input) = raw_input else {
        return Value::Object(Map::new());
    };
    if tool == "Bun" {
        return match input["method"].as_str() {
            Some("file" | "write") => pick_json(input, &["path"]),
            Some("Glob" | "glob") => {
                let mut m = Map::new();
                if let Some(pat) = input.get("pattern").or_else(|| input.get("path")).filter(|v| !v.is_null()) {
                    m.insert("pattern".into(), pat.clone());
                }
                Value::Object(m)
            }
            _ => input.clone(),
        };
    }
    if tool == "fetch" {
        return pick_json(input, &["url", "method"]);
    }
    if tool == "agent" {
        let label = input["label"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        let prompt = input["prompt"].as_str().map(first_line).filter(|s| !s.is_empty());
        let mut agent_input = input.clone();
        if let Some(desc) = label.or(prompt)
            && let Some(m) = agent_input.as_object_mut()
        {
            m.insert("description".into(), Value::String(desc));
        }
        return agent_input;
    }
    input.clone()
}

fn is_edit_tool(name: &str) -> bool {
    matches!(name, "edit" | "write" | "patch")
}

fn first_line(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or("").trim();
    if line.chars().count() > 120 {
        let prefix: String = line.chars().take(119).collect();
        format!("{prefix}\u{2026}")
    } else {
        line.to_owned()
    }
}

fn pick_json(input: &Value, keys: &[&str]) -> Value {
    let mut out = Map::new();
    if let Some(obj) = input.as_object() {
        for &k in keys {
            if let Some(v) = obj.get(k) {
                out.insert(k.to_owned(), v.clone());
            }
        }
    }
    Value::Object(out)
}

pub fn script_output_for_steps<'a>(steps: &[super::Step<'a>], flat: bool) -> crate::tools::script::OutputPlacement<'a> {
    let mut out = crate::tools::script::OutputPlacement::default();
    if !flat {
        return out;
    }
    for (i, st) in steps.iter().enumerate() {
        let super::Step::Tool { id, name: "execute", status, input, metadata, .. } = st else { continue };
        let mut last: Option<(&str, &str, usize)> = None;
        for next in &steps[i + 1..] {
            match next {
                super::Step::Change { msg, script, index, .. } if *script == *id => last = Some((*msg, *script, *index)),
                _ => break,
            }
        }
        if let Some((msg, script, index)) = last {
            let call = crate::tools::Call { id, name: "execute", status, input, metadata };
            out.after_changes.insert(*id);
            out.output_after.insert(crate::tools::script::change_id(msg, script, index), (*id, crate::tools::script_output_text(&call)));
        }
    }
    out
}

pub fn script_output_for_blocks<'a>(blocks: &[super::Block<'a>], flat: bool) -> crate::tools::script::OutputPlacement<'a> {
    let mut out = crate::tools::script::OutputPlacement::default();
    if !flat {
        return out;
    }
    for (i, b) in blocks.iter().enumerate() {
        let super::Block::Calls { kind: super::Calls::One, steps, .. } = b else { continue };
        let Some(super::Step::Tool { id, name: "execute", status, input, metadata, .. }) = steps.first() else { continue };
        let Some(super::Block::Calls { kind: super::Calls::Files, steps: next_steps, .. }) = blocks.get(i + 1) else { continue };
        let mut last: Option<(&str, &str, usize)> = None;
        for next in next_steps {
            match next {
                super::Step::Change { msg, script, index, .. } if *script == *id => last = Some((*msg, *script, *index)),
                _ => break,
            }
        }
        if let Some((msg, script, index)) = last {
            let call = crate::tools::Call { id, name: "execute", status, input, metadata };
            out.after_changes.insert(*id);
            out.output_after.insert(crate::tools::script::change_id(msg, script, index), (*id, crate::tools::script_output_text(&call)));
        }
    }
    out
}