
use serde_json::Value;

use super::{Message, ModelRef, Transcript, s};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StepError {
    pub kind: String,
    pub message: String,
    pub status: Option<u16>,
    pub retry_after_ms: Option<i64>,
    pub body: Option<String>,
}

impl StepError {
    pub fn parse(v: &Value) -> Option<StepError> {
        let message = v["message"].as_str()?;
        Some(StepError {
            kind: s(&v["type"]),
            message: message.to_owned(),
            status: v["status"].as_u64().filter(|n| (100..=599).contains(n)).map(|n| n as u16),
            retry_after_ms: v["retryAfterMs"].as_i64(),
            body: v["response"]["body"].as_str().map(str::to_owned),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Retry {
    pub attempt: u32,
    pub at: i64,
    pub message: String,
}

impl Retry {
    pub fn parse(v: &Value) -> Option<Retry> {
        let attempt = v["attempt"].as_u64()? as u32;
        let at = v["at"].as_i64().or_else(|| v["at"].as_f64().filter(|f| f.is_finite()).map(|f| f.round() as i64)).unwrap_or(0);
        Some(Retry { attempt, at, message: s(&v["error"]["message"]) })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub id: String,
    pub kind: NoticeKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NoticeKind {
    Agent { agent: String, previous: Option<String> },
    Model { model: ModelRef, previous: Option<ModelRef> },
    Moved { directory: String, previous: Option<String> },
    Instructions { sources: Vec<String> },
    Restart,
    Finished(Finished),
    Job { id: String, description: String, script: Option<Outcome>, required: bool },
    Text(String),
    Idle,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    pub agent: Option<String>,
    pub subagent: bool,
    pub outcome: Outcome,
    pub data: Option<String>,
    pub required: bool,
    pub shell: Option<String>,
    pub child: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Completed,
    Error,
    Cancelled,
}

fn outcome_of(state: Option<&str>) -> Outcome {
    match state {
        Some("error") => Outcome::Error,
        Some("cancelled") => Outcome::Cancelled,
        _ => Outcome::Completed,
    }
}

fn finished(m: &Value, description: Option<&str>, subagent: bool, bg: Option<&super::BackgroundResult>) -> Option<NoticeKind> {
    let meta = &m["metadata"];
    let state = meta["state"].as_str().or_else(|| bg.and_then(|b| b.state.as_deref()));
    let shell_failed = meta["timeout"] == true || meta["exit"].as_i64().is_some_and(|e| e != 0);
    let required = state == Some("error") || (!subagent && state == Some("completed") && shell_failed);
    let data = description
        .or_else(|| {
            bg.and_then(|b| if subagent { b.description.as_deref() } else { b.command.as_deref() })
                .map(str::trim)
                .filter(|v| !v.is_empty())
        })
        .map(str::to_owned);
    if !subagent && data.is_none() && !required {
        return None;
    }
    let outcome = outcome_of(state);
    let id = |k: &str| meta[k].as_str().filter(|v| !v.is_empty()).map(str::to_owned);
    Some(NoticeKind::Finished(Finished {
        agent: subagent.then(|| id("agent")).flatten(),
        subagent,
        outcome,
        data,
        required,
        shell: (!subagent).then(|| id("shellID").or_else(|| bg.and_then(|b| b.id.clone()))).flatten(),
        child: subagent.then(|| id("childID").or_else(|| bg.and_then(|b| b.session_id.clone()))).flatten(),
    }))
}

pub fn parse_inbox_notice(v: &Value) -> Option<Notice> {
    let (id, item) = if v["item"].is_object() { (&v["inboxID"], &v["item"]) } else { (&v["id"], v) };
    if item["type"] != "synthetic" {
        return None;
    }
    let kind = kind("synthetic", &item["payload"])?;
    Some(Notice { id: s(id), kind })
}

fn model_ref(v: &Value) -> Option<ModelRef> {
    v.is_object().then(|| ModelRef::parse(v))
}

fn instructions(sources: Vec<String>) -> NoticeKind {
    NoticeKind::Instructions { sources }
}

pub(super) fn parse(m: &Value) -> Option<Message> {
    let id = s(&m["id"]);
    let kind = kind(m["type"].as_str()?, m)?;
    Some(Message::Notice(Notice { id, kind }))
}

fn kind(ty: &str, m: &Value) -> Option<NoticeKind> {
    let description = m["description"].as_str().map(str::trim).filter(|d| !d.is_empty());
    Some(match ty {
        "idle" => NoticeKind::Idle,
        "agent-switched" => NoticeKind::Agent { agent: s(&m["agent"]), previous: m["previous"].as_str().map(str::to_owned) },
        "model-switched" => NoticeKind::Model { model: ModelRef::parse(&m["model"]), previous: model_ref(&m["previous"]) },
        "location-switched" => NoticeKind::Moved {
            directory: s(&m["location"]["directory"]),
            previous: m["previous"]["location"]["directory"].as_str().map(str::to_owned),
        },
        "system" => {
            let sources: Vec<String> = m["metadata"]["instructionSources"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_owned)).collect();
            if m["metadata"]["notice"] == "instructions" && !sources.is_empty() {
                return Some(instructions(sources));
            }
            match description.and_then(|d| d.strip_prefix("Instructions updated: ")) {
                Some(keys) => instructions(keys.split(',').map(str::trim).filter(|k| !k.is_empty()).map(str::to_owned).collect()),
                None => NoticeKind::Text(description.map_or_else(|| s(&m["text"]), str::to_owned)),
            }
        }
        "synthetic" => {
            if m["metadata"]["notice"] == "restart" || description == Some("Continuing after restart") {
                return Some(NoticeKind::Restart);
            }
            let bg = m["text"].as_str().and_then(super::parse_background_result);
            let source = m["metadata"]["source"].as_str();
            let is_subagent = source == Some("subagent")
                || (source.is_none() && matches!(&bg, Some(b) if b.kind == super::BackgroundResultKind::Subagent));
            let is_shell = source == Some("shell")
                || (source.is_none() && matches!(&bg, Some(b) if b.kind == super::BackgroundResultKind::Shell));
            if is_subagent || is_shell {
                return finished(m, description, is_subagent, bg.as_ref());
            }
            let is_codemode = source == Some("codemode")
                || (source.is_none() && matches!(&bg, Some(b) if b.kind == super::BackgroundResultKind::CodeMode));
            if is_codemode {
                let id = m["metadata"]["jobID"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .or_else(|| bg.as_ref().and_then(super::BackgroundResult::target_id))
                    .unwrap_or("");
                let outcome = outcome_of(m["metadata"]["state"].as_str().or_else(|| bg.as_ref().and_then(|b| b.state.as_deref())));
                return Some(NoticeKind::Job {
                    id: id.to_owned(),
                    description: description.unwrap_or("Script").to_owned(),
                    script: Some(outcome),
                    required: outcome == Outcome::Error,
                });
            }
            let job_id = m["metadata"]["jobID"]
                .as_str()
                .filter(|id| !id.is_empty())
                .or_else(|| bg.as_ref().and_then(super::BackgroundResult::target_id));
            let state = m["metadata"]["state"].as_str().or_else(|| bg.as_ref().and_then(|b| b.state.as_deref()));
            let required = state == Some("error");
            if let Some(id) = job_id {
                let label = description
                    .map(str::to_owned)
                    .or_else(|| bg.as_ref().and_then(super::BackgroundResult::fallback_description))
                    .unwrap_or_else(|| id.to_owned());
                return Some(NoticeKind::Job { id: id.to_owned(), description: label, script: None, required });
            }
            let text = description
                .map(str::to_owned)
                .or_else(|| bg.as_ref().and_then(super::BackgroundResult::fallback_description))?;
            NoticeKind::Text(text)
        }
        _ => return None,
    })
}

fn from_event(ty: &str, d: &Value) -> Option<Notice> {
    let id = d["eventID"].as_str()?.replacen("evt_", "msg_", 1);
    let kind = match ty {
        "session.agent.selected" => kind("agent-switched", d)?,
        "session.model.selected" => kind("model-switched", d)?,
        "session.moved" => kind("location-switched", d)?,
        "session.instructions.updated" => {
            d["text"].as_str()?;
            let sources = d["delta"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
            instructions(sources)
        }
        "session.synthetic" => kind("synthetic", d)?,
        _ => return None,
    };
    Some(Notice { id, kind })
}

pub fn is_notice_event(ty: &str) -> bool {
    matches!(ty, "session.agent.selected" | "session.model.selected" | "session.moved" | "session.instructions.updated" | "session.synthetic")
}

impl Transcript {
    pub(super) fn apply_notice(&mut self, ty: &str, d: &Value) -> bool {
        let Some(n) = from_event(ty, d) else { return false };
        if self.messages.iter().any(|m| m.id() == n.id) {
            return false;
        }
        self.messages.push(Message::Notice(n));
        true
    }

    pub(super) fn apply_idle(&mut self, d: &Value) -> bool {
        let Some(id) = d["eventID"].as_str().map(|e| e.replacen("evt_", "msg_", 1)) else { return false };
        if self.messages.iter().any(|m| m.id() == id) {
            return false;
        }
        self.messages.push(Message::Notice(Notice { id, kind: NoticeKind::Idle }));
        true
    }

    pub fn retrying(&self) -> Option<&Retry> {
        self.messages.iter().rev().find_map(|m| match m {
            Message::Assistant(a) => Some(a),
            _ => None,
        })?.retry.as_ref()
    }
}