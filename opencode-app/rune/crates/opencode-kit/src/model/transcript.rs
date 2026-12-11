
use std::collections::HashSet;

use serde_json::Value;

use super::{
    Assistant, CompactionStatus, Message, Part, Retry, StepError, Tokens, ToolStatus, compaction,
    keep_tool_error, keep_tool_output, keep_tool_ran, model_of, notice, parse_attachments,
    replace_tool_metadata, s, set_user_created, strings, tool, tool_title,
};

pub const UNSEEN: &str = "\u{0}unseen";

#[derive(Clone, Debug, Default)]
pub struct Transcript {
    pub session: String,
    pub messages: Vec<Message>,
}

impl Transcript {
    fn assistant(&mut self, id: &str) -> Option<&mut Assistant> {
        self.messages.iter_mut().rev().find_map(|m| match m {
            Message::Assistant(a) if a.id == id => Some(a),
            _ => None,
        })
    }

    pub fn busy(&self) -> bool {
        let last = self.messages.iter().rev().find(|m| !matches!(m, Message::Notice(_)));
        matches!(last, Some(Message::Assistant(a)) if a.completed.is_none() && a.error.is_none())
            || matches!(last, Some(Message::User { .. }))
    }

    pub fn open_reply(&self) -> Option<&Assistant> {
        self.messages.iter().rev().find_map(|m| match m {
            Message::Assistant(a) => Some(a),
            _ => None,
        }).filter(|a| a.completed.is_none())
    }

    pub fn open_steps(&self) -> HashSet<String> {
        self.messages.iter().filter_map(|m| match m {
            Message::Assistant(a) if a.completed.is_none() && a.error.is_none() => Some(a.id.clone()),
            _ => None,
        }).chain(std::iter::once(UNSEEN.to_owned())).collect()
    }

    pub fn apply_caught(&mut self, ty: &str, d: &Value, now: i64, gapped: &mut HashSet<String>) -> (bool, bool) {
        let mid = s(&d["assistantMessageID"]);
        if gapped.contains(UNSEEN) && !mid.is_empty() && self.assistant(&mid).is_none() && matches!(ty, "session.text.delta" | "session.reasoning.delta") {
            gapped.insert(mid.clone());
        }
        if !gapped.contains(&mid) {
            return (self.apply(ty, d, now), false);
        }
        match ty {
            "session.text.delta" | "session.reasoning.delta" => (false, false),
            "session.step.ended" | "session.step.failed" => {
                gapped.remove(&mid);
                (self.apply(ty, d, now), true)
            }
            _ => (self.apply(ty, d, now), false),
        }
    }

    pub fn merge_caught(&mut self, fresh: Vec<Message>, gapped: &mut HashSet<String>) {
        let unseen = gapped.remove(UNSEEN);
        for m in &fresh {
            let Message::Assistant(new) = m else { continue };
            let open = new.completed.is_none() && new.error.is_none();
            if unseen && open && !self.messages.iter().any(|o| o.id() == new.id) {
                gapped.insert(new.id.clone());
            }
            if !open {
                gapped.remove(&new.id);
            }
        }
        self.merge(fresh);
    }

    pub fn merge(&mut self, fresh: Vec<Message>) {
        let mut prev: Option<String> = None;
        for mut m in fresh {
            let id = m.id().to_owned();
            let after = prev.replace(id).and_then(|p| self.messages.iter().position(|o| o.id() == p));
            if let Some(slot) = self.messages.iter_mut().find(|o| o.id() == m.id()) {
                if let (Message::Assistant(old), Message::Assistant(new)) = (&*slot, &mut m)
                    && new.completed.is_none()
                {
                    if old.parts.len() > new.parts.len() {
                        continue;
                    }
                    for (fresh_part, shown) in new.parts.iter_mut().zip(&old.parts) {
                        match (fresh_part, shown) {
                            (Part::Text { text: f }, Part::Text { text: o }) | (Part::Reasoning { text: f, .. }, Part::Reasoning { text: o, .. }) if o.starts_with(f.as_str()) => *f = o.clone(),
                            _ => {}
                        }
                    }
                    for &(idx, phase) in &old.text_phases {
                        if new.text_phase(idx).is_none() {
                            new.set_text_phase(idx, phase);
                        }
                    }
                }
                if let (Message::Compaction(old), Message::Compaction(new)) = (&*slot, &m)
                    && old.status != CompactionStatus::Running
                    && new.status == CompactionStatus::Running
                {
                    continue;
                }
                *slot = m;
            } else {
                let at = after.map_or_else(|| self.messages.partition_point(|o| o.id() < m.id()), |a| a + 1);
                self.messages.insert(at, m);
            }
        }
    }

    pub fn visible_len(&self, boundary: Option<&str>) -> usize {
        boundary.map_or(self.messages.len(), |b| self.messages.partition_point(|m| m.id() < b))
    }

    pub fn apply(&mut self, ty: &str, d: &Value, now: i64) -> bool {
        if d["sessionID"].as_str() != Some(self.session.as_str()) {
            return false;
        }
        let mid = s(&d["assistantMessageID"]);
        let ordinal = d["ordinal"].as_u64().map(|o| o as usize);
        match ty {
            "session.prompted" | "session.user.message" => {
                let id = s(&d["messageID"]);
                if !id.is_empty() && !self.messages.iter().any(|m| m.id() == id) {
                    set_user_created(&id, d["time"]["created"].as_i64().unwrap_or(now));
                    let text = s(&d["text"]);
                    crate::mention::record(&id, &text, d);
                    self.messages.push(Message::User { id, text });
                }
            }
            "session.shell.started" => {
                let shell = &d["shell"];
                let shell_id = s(&shell["id"]);
                let id = d["eventID"]
                    .as_str()
                    .map(|e| format!("msg_{}", e.strip_prefix("evt_").unwrap_or(e)))
                    .unwrap_or_else(|| {
                        if shell_id.is_empty() { format!("msg_shell_{now}") } else { format!("msg_shell_{shell_id}") }
                    });
                if self.messages.iter().any(|m| m.id() == id) {
                    return false;
                }
                let command = s(&shell["command"]);
                let status = shell["status"].as_str().unwrap_or("running");
                let msg = serde_json::json!({
                    "shellID": shell["id"],
                    "command": command,
                    "status": status,
                    "exit": shell["exit"],
                    "time": { "created": now },
                });
                let failed = status == "timeout" || (status == "exited" && shell["exit"].as_i64().is_some_and(|e| e != 0));
                self.messages.push(Message::Note {
                    text: format!("$ {command}"),
                    failed,
                    step: Box::new(tool::shell_step(&id, &msg)),
                    id,
                });
            }
            "session.shell.ended" => {
                let shell = &d["shell"];
                let Some(shell_id) = shell["id"].as_str().filter(|id| !id.is_empty()) else { return false };
                let Some((failed, step)) = self.messages.iter_mut().rev().find_map(|m| match m {
                    Message::Note { failed, step, .. }
                        if step.parts.iter().any(|p| matches!(p, Part::Tool { metadata, .. } if metadata["shellID"].as_str() == Some(shell_id))) =>
                    {
                        Some((failed, step))
                    }
                    _ => None,
                }) else {
                    return false;
                };
                let status = shell["status"].as_str().unwrap_or("exited");
                *failed = status == "timeout" || (status == "exited" && shell["exit"].as_i64().is_some_and(|e| e != 0));
                step.completed = Some(now);
                if let Some(Part::Tool { status: tool_status, metadata, .. }) = step.parts.first_mut() {
                    *tool_status = if status == "running" { ToolStatus::Running } else { ToolStatus::Completed };
                    metadata["status"] = status.into();
                    metadata["exit"] = shell["exit"].clone();
                    metadata["truncated"] = d["output"]["truncated"].clone();
                    if let Some(out) = d["output"]["output"].as_str() {
                        metadata["output"] = out.into();
                    }
                    if status == "timeout" {
                        metadata["timeout"] = true.into();
                    }
                }
            }
            "session.step.started" => {
                let started = d["started"].as_i64().unwrap_or(now);
                let (model, agent) = (model_of(&d["model"]), d["agent"].as_str().filter(|a| !a.is_empty()).map(str::to_owned));
                match self.assistant(&mid) {
                    Some(a) => {
                        a.retry = None;
                        a.error = None;
                        a.failure = None;
                        a.created = started;
                        a.first_token = None;
                        a.streamed = None;
                        a.completed = None;
                        a.model = model.or(a.model.take());
                        a.agent = agent.or(a.agent.take());
                    }
                    None => self.messages.push(Message::Assistant(Assistant { id: mid, created: started, model, agent, ..Default::default() })),
                }
            }
            "session.step.first-token" => {
                let Some(a) = self.assistant(&mid) else { return false };
                a.first_token = Some(now);
            }
            "session.step.streamed" => {
                let Some(a) = self.assistant(&mid) else { return false };
                a.streamed = Some(now);
            }
            "session.retry.scheduled" => {
                let Some(a) = self.assistant(&mid) else { return false };
                a.retry = Retry::parse(d);
            }
            "session.execution.succeeded" | "session.execution.failed" | "session.execution.interrupted" => {
                let idle = !(ty == "session.execution.interrupted" && d["reason"] == "shutdown") && self.apply_idle(d);
                let Some(Message::Assistant(a)) = self.messages.iter_mut().rev().find(|m| matches!(m, Message::Assistant(_))) else { return idle };
                if a.retry.take().is_none() {
                    return idle;
                }
            }
            ty if notice::is_notice_event(ty) => return self.apply_notice(ty, d),
            "session.text.started" | "session.reasoning.started" => {
                let Some(a) = self.assistant(&mid) else { return false };
                let is_text = ty == "session.text.started";
                let part = if is_text {
                    Part::Text { text: String::new() }
                } else {
                    Part::Reasoning { text: String::new(), started: now, completed: None }
                };
                let at = slot(&a.parts, is_text, ordinal);
                let idx = at.unwrap_or(a.parts.len());
                place(&mut a.parts, at, part);
                if is_text && let Some(phase) = super::TextPhase::parse(&d["native"]["phase"]) {
                    a.set_text_phase(idx, phase);
                }
            }
            "session.text.delta" | "session.reasoning.delta" => {
                let Some(a) = self.assistant(&mid) else { return false };
                let delta = d["delta"].as_str().unwrap_or("");
                let want_text = ty == "session.text.delta";
                let at = slot(&a.parts, want_text, ordinal).or_else(|| slot(&a.parts, want_text, None));
                match at.map(|k| &mut a.parts[k]) {
                    Some(Part::Text { text }) => text.push_str(delta),
                    Some(Part::Reasoning { text, .. }) => text.push_str(delta),
                    _ => {
                        let part = if want_text {
                            Part::Text { text: delta.to_owned() }
                        } else {
                            Part::Reasoning { text: delta.to_owned(), started: now, completed: None }
                        };
                        a.parts.push(part);
                    }
                }
            }
            "session.text.ended" | "session.reasoning.ended" => {
                let Some(a) = self.assistant(&mid) else { return false };
                let full = d["text"].as_str().map(str::to_owned);
                let want_text = ty == "session.text.ended";
                let idx = slot(&a.parts, want_text, ordinal).or_else(|| slot(&a.parts, want_text, None));
                match idx.map(|k| (k, &mut a.parts[k])) {
                    Some((k, Part::Text { text })) => {
                        if let Some(f) = full {
                            *text = f;
                        }
                        if let Some(phase) = super::TextPhase::parse(&d["native"]["phase"]) {
                            a.set_text_phase(k, phase);
                        }
                    }
                    Some((_, Part::Reasoning { text, completed, .. })) => {
                        if let Some(f) = full {
                            *text = f;
                        }
                        *completed = Some(now);
                    }
                    _ => return false,
                }
            }
            "session.tool.input.started" | "session.tool.called" => {
                let Some(a) = self.assistant(&mid) else { return false };
                let id = s(&d["id"]);
                let input = d["input"].clone();
                let found = a.parts.iter_mut().find_map(|p| match p {
                    Part::Tool { id: tid, name, status, title, input: inp, metadata, .. } if *tid == id => {
                        Some((name, status, title, inp, metadata))
                    }
                    _ => None,
                });
                match found {
                    Some((name, status, title, inp, metadata)) => {
                        if ty == "session.tool.called" {
                            *status = ToolStatus::Running;
                            *title = tool_title(name, &input);
                            *inp = input;
                            keep_tool_ran(metadata, &serde_json::json!({ "ran": now }));
                        }
                    }
                    None => {
                        let name = s(&d["name"]);
                        let mut metadata = Value::Null;
                        if ty == "session.tool.called" {
                            keep_tool_ran(&mut metadata, &serde_json::json!({ "ran": now }));
                        }
                        a.parts.push(Part::Tool {
                            id,
                            title: tool_title(&name, &input),
                            name,
                            status: if ty == "session.tool.called" { ToolStatus::Running } else { ToolStatus::Pending },
                            input,
                            files: Vec::new(),
                            metadata,
                        });
                    }
                }
            }
            "session.tool.progress" => {
                let Some(a) = self.assistant(&mid) else { return false };
                let id = s(&d["id"]);
                let mut hit = false;
                for p in &mut a.parts {
                    if let Part::Tool { id: tid, metadata, status, .. } = p
                        && *tid == id
                        && *status == ToolStatus::Running
                        && d["metadata"].is_object()
                    {
                        replace_tool_metadata(metadata, &d["metadata"]);
                        hit = true;
                    }
                }
                return hit;
            }
            "session.tool.success" | "session.tool.failed" => {
                let Some(a) = self.assistant(&mid) else { return false };
                let id = s(&d["id"]);
                for p in &mut a.parts {
                    if let Part::Tool { id: tid, status, files, metadata, .. } = p
                        && *tid == id
                    {
                        *status = if ty == "session.tool.success" { ToolStatus::Completed } else { ToolStatus::Error };
                        if d["metadata"].is_object() {
                            replace_tool_metadata(metadata, &d["metadata"]);
                        }
                        if ty == "session.tool.failed" {
                            keep_tool_error(metadata, &d["error"]);
                        }
                        keep_tool_output(metadata, &d["content"]);
                        let got = parse_attachments(&d["content"]);
                        if !got.is_empty() {
                            *files = got;
                        }
                    }
                }
            }
            "session.step.ended" | "session.step.failed" => {
                let Some(a) = self.assistant(&mid) else { return false };
                a.completed = Some(now);
                a.cost = d["cost"].as_f64().unwrap_or(a.cost);
                if d["tokens"].is_object() {
                    a.tokens = Some(Tokens::parse(&d["tokens"]));
                }
                a.retry = None;
                if d["files"].is_array() {
                    a.changed = strings(&d["files"]);
                }
                if ty == "session.step.failed" {
                    a.error = Some(d["error"]["message"].as_str().unwrap_or("The step failed").to_owned());
                    a.failure = StepError::parse(&d["error"]);
                }
            }
            "session.compaction.started" | "session.compaction.delta" | "session.compaction.ended" | "session.compaction.failed" => {
                return compaction::apply(&mut self.messages, ty, d, now);
            }
            "session.revert.committed" => {
                let at = self.visible_len(d["to"].as_str());
                if at == self.messages.len() {
                    return false;
                }
                self.messages.truncate(at);
            }
            _ => return false,
        }
        true
    }
}

fn slot(parts: &[Part], text: bool, ordinal: Option<usize>) -> Option<usize> {
    let kind = |p: &Part| if text { matches!(p, Part::Text { .. }) } else { matches!(p, Part::Reasoning { .. }) };
    match ordinal {
        Some(o) => parts.iter().enumerate().filter(|(_, p)| kind(p)).nth(o).map(|(i, _)| i),
        None => parts.last().filter(|p| kind(p)).map(|_| parts.len() - 1),
    }
}

fn place(parts: &mut Vec<Part>, at: Option<usize>, part: Part) {
    match at {
        Some(i) => parts[i] = part,
        None => parts.push(part),
    }
}