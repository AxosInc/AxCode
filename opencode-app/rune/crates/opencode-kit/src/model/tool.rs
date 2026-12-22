
use serde_json::Value;

use super::ToolStatus;

const TOOL_ERROR: &str = "opencode-kit.error";

const TOOL_RAN: &str = "opencode-kit.ran";

const TOOL_OUTPUT: &str = "opencode-kit.output";

pub fn tool_error(metadata: &Value) -> Option<&str> {
    metadata[TOOL_ERROR].as_str()
}

pub fn tool_error_metadata(message: &str) -> Value {
    serde_json::json!({ TOOL_ERROR: message })
}

pub(super) fn keep_tool_error(metadata: &mut Value, error: &Value) {
    let Some(message) = error["message"].as_str().or(error.as_str()) else { return };
    object(metadata)[TOOL_ERROR] = message.into();
}

pub fn tool_ran(metadata: &Value) -> Option<i64> {
    metadata[TOOL_RAN].as_i64()
}

pub(super) fn keep_tool_ran(metadata: &mut Value, time: &Value) {
    let Some(ran) = time["ran"].as_i64().or(time["created"].as_i64()) else { return };
    object(metadata)[TOOL_RAN] = ran.into();
}

pub fn tool_output<'a>(status: &ToolStatus, metadata: &'a Value) -> Option<&'a str> {
    match status {
        ToolStatus::Running => metadata["output"].as_str(),
        _ => metadata[TOOL_OUTPUT].as_str().or_else(|| metadata["output"].as_str()),
    }
}

pub(super) fn keep_tool_output(metadata: &mut Value, content: &Value) {
    let texts: Vec<&str> = content.as_array().into_iter().flatten().filter(|c| c["type"] == "text").filter_map(|c| c["text"].as_str()).collect();
    if texts.is_empty() {
        return;
    }
    let m = object(metadata);
    m[TOOL_OUTPUT] = texts.join("\n").into();
    if let Some(obj) = m.as_object_mut() {
        obj.remove("output");
    }
}

const SHELL_MESSAGE: &str = "opencode-kit.shellMessage";

pub fn shell_message(metadata: &Value) -> bool {
    metadata[SHELL_MESSAGE] == true
}

pub(super) fn shell_step(id: &str, m: &Value) -> super::Assistant {
    let status = m["status"].as_str().unwrap_or("running");
    let mut metadata = serde_json::json!({
        "shellID": m["shellID"],
        "status": status,
        "exit": m["exit"],
        "truncated": m["output"]["truncated"],
        "output": m["output"]["output"].as_str().unwrap_or(""),
        SHELL_MESSAGE: true,
    });
    if status == "timeout" {
        metadata["timeout"] = true.into();
    }
    let input = serde_json::json!({ "command": m["command"].as_str().unwrap_or("") });
    super::Assistant {
        id: id.to_owned(),
        completed: m["time"]["completed"].as_i64(),
        created: m["time"]["created"].as_i64().unwrap_or(0),
        parts: vec![super::Part::Tool {
            id: id.to_owned(),
            name: "shell".into(),
            status: if status == "running" { ToolStatus::Running } else { ToolStatus::Completed },
            title: super::tool_title("shell", &input),
            input,
            files: Vec::new(),
            metadata,
        }],
        ..Default::default()
    }
}

pub(super) fn replace_tool_metadata(metadata: &mut Value, new: &Value) {
    let kept: Vec<(&str, Value)> = [TOOL_RAN, TOOL_OUTPUT, TOOL_ERROR].into_iter().map(|k| (k, metadata[k].clone())).filter(|(_, v)| !v.is_null()).collect();
    *metadata = new.clone();
    if kept.is_empty() {
        return;
    }
    let m = object(metadata);
    for (k, v) in kept {
        m[k] = v;
    }
}

fn object(metadata: &mut Value) -> &mut Value {
    if !metadata.is_object() {
        *metadata = Value::Object(Default::default());
    }
    metadata
}