
use serde_json::Value;
use serde::{Deserialize, Serialize};

use crate::model::{self, Delivery};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Prompt {
    pub id: Option<String>,
    pub text: String,
    pub files: Vec<FileInput>,
    pub delivery: Option<Delivery>,
    pub agents: Vec<AgentInput>,
    pub skills: Vec<SkillInput>,
    pub display_text: Option<String>,
    pub attachments: Vec<PathAttachment>,
    pub command: Option<String>,
    #[serde(alias = "quotes")]
    pub comments: Vec<crate::quote::PromptComment>,
    pub agent: Option<String>,
    pub model: Option<model::ModelRef>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PathAttachment {
    pub name: String,
    pub mime: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FileInput {
    pub uri: String,
    pub name: String,
    pub mime: Option<String>,
    pub mention: Option<Mention>,
    #[serde(skip)]
    pub inline: Option<Inline>,
}

impl FileInput {
    pub fn inline(name: &str, mime: &str, bytes: std::sync::Arc<[u8]>) -> FileInput {
        FileInput { name: name.to_owned(), inline: Some(Inline { mime: mime.to_owned(), bytes }), ..Default::default() }
    }
}

#[derive(Clone, PartialEq)]
pub struct Inline {
    pub mime: String,
    pub bytes: std::sync::Arc<[u8]>,
}

impl std::fmt::Debug for Inline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Inline({}, {} bytes)", self.mime, self.bytes.len())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mention {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentInput {
    pub name: String,
    pub mention: Option<Mention>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkillInput {
    pub id: String,
    pub name: String,
    pub mention: Option<Mention>,
}

impl Mention {
    fn json(&self) -> Value {
        serde_json::json!({ "start": self.start, "end": self.end, "text": self.text })
    }
}

impl Prompt {
    pub fn body(&self) -> Value {
        self.body_with(&|_, i| crate::client::data_url(&i.mime, &i.bytes))
    }

    pub fn body_bytes(&self) -> Vec<u8> {
        let inline: Vec<&Inline> = self.files.iter().filter_map(|f| f.inline.as_ref()).collect();
        if inline.is_empty() {
            return self.body().to_string().into_bytes();
        }
        let json = self.body_with(&|n, _| format!("\u{1}inline{n}\u{1}")).to_string();
        let size = inline.iter().map(|i| i.bytes.len().div_ceil(3) * 4 + i.mime.len() + 16).sum::<usize>();
        let mut out = Vec::with_capacity(json.len() + size);
        let mut rest = json.as_str();
        for (n, i) in inline.iter().enumerate() {
            let marker = format!("\\u0001inline{n}\\u0001");
            let Some(at) = rest.find(&marker) else { break };
            out.extend_from_slice(&rest.as_bytes()[..at]);
            let mime = serde_json::to_string(&i.mime).unwrap_or_default();
            out.extend_from_slice(b"data:");
            out.extend_from_slice(mime.trim_matches('"').as_bytes());
            out.extend_from_slice(b";base64,");
            crate::client::base64_into(&i.bytes, &mut out);
            rest = &rest[at + marker.len()..];
        }
        out.extend_from_slice(rest.as_bytes());
        out
    }

    fn body_with(&self, inline: &dyn Fn(usize, &Inline) -> String) -> Value {
        let mut body = self.input(inline);
        if let Some(id) = &self.id {
            body["id"] = id.clone().into();
        }
        let display = self.display_text.as_ref().filter(|d| **d != self.text);
        let mut metadata = serde_json::Map::new();
        if display.is_some() || !self.attachments.is_empty() || !self.comments.is_empty() {
            let attachments: Vec<Value> =
                self.attachments.iter().map(|a| serde_json::json!({ "name": a.name, "mime": a.mime, "path": a.path })).collect();
            let comments: Vec<Value> = self.comments.iter().map(crate::quote::PromptComment::json).collect();
            metadata.insert("displayText".into(), display.unwrap_or(&self.text).clone().into());
            metadata.insert("comments".into(), comments.into());
            metadata.insert("attachments".into(), attachments.into());
        }
        if let Some(agent) = &self.agent {
            metadata.insert("agent".into(), agent.clone().into());
        }
        if let Some(m) = &self.model {
            let mut v = serde_json::json!({ "providerID": m.provider, "modelID": m.id });
            if !m.variant.is_empty() && m.variant != "default" {
                v["variant"] = m.variant.clone().into();
            }
            metadata.insert("model".into(), v);
        }
        if !metadata.is_empty() {
            body["metadata"] = Value::Object(metadata);
        }
        if let Some(d) = self.delivery {
            body["delivery"] = d.as_str().into();
        }
        body
    }

    pub fn command_body(&self) -> Value {
        let mut body = self.input(&|_, i| crate::client::data_url(&i.mime, &i.bytes));
        body["name"] = self.command.clone().unwrap_or_default().into();
        if let Some(d) = self.delivery {
            body["delivery"] = d.as_str().into();
        }
        body
    }

    fn input(&self, inline: &dyn Fn(usize, &Inline) -> String) -> Value {
        let mut body = serde_json::json!({ "text": self.text });
        if !self.files.is_empty() {
            let mut n = 0;
            body["files"] = self
                .files
                .iter()
                .map(|f| {
                    let uri = match &f.inline {
                        Some(i) => {
                            n += 1;
                            inline(n - 1, i)
                        }
                        None => f.uri.clone(),
                    };
                    let mut v = serde_json::json!({ "uri": uri, "name": f.name });
                    if let Some(mime) = &f.mime {
                        v["mime"] = mime.clone().into();
                    }
                    if let Some(m) = &f.mention {
                        v["mention"] = m.json();
                    }
                    v
                })
                .collect();
        }
        if !self.agents.is_empty() {
            body["agents"] = self
                .agents
                .iter()
                .map(|a| {
                    let mut v = serde_json::json!({ "name": a.name });
                    if let Some(m) = &a.mention {
                        v["mention"] = m.json();
                    }
                    v
                })
                .collect();
        }
        if !self.skills.is_empty() {
            body["skills"] = self
                .skills
                .iter()
                .map(|s| {
                    let mut v = serde_json::json!({ "id": s.id, "name": s.name });
                    if let Some(m) = &s.mention {
                        v["mention"] = m.json();
                    }
                    v
                })
                .collect();
        }
        body
    }
}

pub fn path_lines(text: &str, refs: &[PathAttachment]) -> String {
    let lines = refs.iter().map(|r| format!("Attached file: `{}`", r.path));
    (!text.trim().is_empty())
        .then(|| text.to_owned())
        .into_iter()
        .chain(lines)
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn attachment_inputs(files: &[model::Attachment]) -> Vec<FileInput> {
    files
        .iter()
        .map(|f| match &f.media {
            Some(hash) => FileInput {
                uri: format!("media:{hash}"),
                name: f.name.clone(),
                mime: Some(f.mime.clone()),
                ..Default::default()
            },
            None => FileInput::inline(&f.name, &f.mime, f.bytes.clone()),
        })
        .collect()
}