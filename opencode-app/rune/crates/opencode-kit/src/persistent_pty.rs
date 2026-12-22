
use std::hash::{BuildHasher, Hasher};
use std::time::Duration;

use serde_json::{Value, json};

use crate::client::{Server, encode_component};
use crate::wire_error::{WireError, WireKind};
use crate::pty::PtyStatus;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistentPtyInfo {
    pub id: String,
    pub session_id: String,
    pub title: String,
    pub user_title: Option<String>,
    pub cwd: String,
    pub status: PtyStatus,
    pub size: (u16, u16),
    pub tail: i64,
    pub head: i64,
    pub command: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistentPtySnapshot {
    pub info: PersistentPtyInfo,
    pub checkpoint: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct TerminalCreate {
    title: String,
    cwd: Option<String>,
    size: Option<(u16, u16)>,
    command: Option<String>,
    args: Vec<String>,
    env: Vec<(String, String)>,
}

impl TerminalCreate {
    pub fn new(title: impl Into<String>) -> Self {
        TerminalCreate { title: title.into(), ..TerminalCreate::default() }
    }

    pub fn cwd(mut self, cwd: Option<String>) -> Self {
        self.cwd = cwd;
        self
    }

    pub fn size(mut self, size: Option<(u16, u16)>) -> Self {
        self.size = size;
        self
    }

    pub fn command(mut self, command: Option<String>, args: Vec<String>) -> Self {
        self.command = command;
        self.args = args;
        self
    }

    pub fn program(&self) -> Option<&str> {
        self.command.as_deref().filter(|c| !c.is_empty())
    }

    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }
}

pub fn parse_persistent_pty_info(v: &Value) -> Option<PersistentPtyInfo> {
    let d = v.get("data").filter(|d| d.is_object()).unwrap_or(v);
    let id = d["id"].as_str().filter(|id| !id.is_empty())?.to_owned();
    let dim = |k: &str| d["size"][k].as_u64().and_then(|n| u16::try_from(n).ok()).filter(|&n| n > 0);
    Some(PersistentPtyInfo {
        id,
        session_id: d["sessionID"].as_str().unwrap_or_default().to_owned(),
        title: d["title"].as_str().unwrap_or_default().to_owned(),
        user_title: d["userTitle"].as_str().map(str::to_owned),
        cwd: d["cwd"].as_str().unwrap_or_default().to_owned(),
        status: if d["status"].as_str() == Some("exited") { PtyStatus::Exited } else { PtyStatus::Running },
        size: (dim("cols").unwrap_or(80), dim("rows").unwrap_or(24)),
        tail: d["output"]["tail"].as_i64().unwrap_or(0),
        head: d["output"]["head"].as_i64().unwrap_or(-1),
        command: d["command"].as_str().unwrap_or_default().to_owned(),
    })
}

pub fn attachment_id() -> String {
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    #[cfg(not(target_arch = "wasm32"))]
    h.write_u32(std::process::id());
    #[cfg(target_arch = "wasm32")]
    h.write_u64(js_sys::Math::random().to_bits());
    format!("rune-{:016x}", h.finish())
}

impl Server {
    pub fn terminal_list(&self, session_id: &str) -> Result<Vec<PersistentPtyInfo>, WireError> {
        let v = self.get(&format!("/api/experimental/session/{}/terminal", encode_component(session_id)))?;
        let items = v["data"].as_array().or_else(|| v.as_array());
        Ok(items.into_iter().flatten().filter_map(parse_persistent_pty_info).collect())
    }

    pub fn terminal_create(&self, session_id: &str, input: &TerminalCreate) -> Result<PersistentPtyInfo, WireError> {
        let path = format!("/api/experimental/session/{}/terminal", encode_component(session_id));
        let env: serde_json::Map<String, Value> = input.env.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
        let mut body = json!({ "args": input.args, "title": input.title, "env": env });
        if let Some(cwd) = input.cwd.as_ref().filter(|c| !c.is_empty()) {
            body["cwd"] = json!(cwd);
        }
        if let Some(command) = input.command.as_ref().filter(|c| !c.is_empty()) {
            body["command"] = json!(command);
        }
        if let Some((cols, rows)) = input.size {
            body["size"] = json!({ "cols": cols.max(1), "rows": rows.max(1) });
        }
        let v = self.write("POST", &path, Some(body))?;
        parse_persistent_pty_info(&v).ok_or_else(|| WireError::new("POST", &path, WireKind::Shape("missing terminal in reply".into())))
    }

    pub fn terminal_rename(&self, pty_id: &str, title: Option<&str>) -> Result<PersistentPtyInfo, WireError> {
        let path = format!("/api/experimental/persistent-pty/{}", encode_component(pty_id));
        let v = self.write("PUT", &path, Some(json!({ "title": title })))?;
        parse_persistent_pty_info(&v).ok_or_else(|| WireError::new("PUT", &path, WireKind::Shape("missing terminal in reply".into())))
    }

    pub fn terminal_remove(&self, pty_id: &str) -> Result<(), WireError> {
        self.write("DELETE", &format!("/api/experimental/persistent-pty/{}", encode_component(pty_id)), None).map(|_| ())
    }

    pub fn terminal_snapshot(&self, pty_id: &str) -> Result<PersistentPtySnapshot, WireError> {
        let path = format!("/api/experimental/persistent-pty/{}/snapshot", encode_component(pty_id));
        let v = self.get(&path)?;
        let d = &v["data"];
        let info = parse_persistent_pty_info(&d["info"]).ok_or_else(|| WireError::new("GET", &path, WireKind::Shape("missing terminal in reply".into())))?;
        let checkpoint = d["checkpoint"].as_str().and_then(crate::model::base64_decode).unwrap_or_default();
        Ok(PersistentPtySnapshot { info, checkpoint })
    }

    pub fn terminal_connect_url(&self, pty_id: &str, cursor: i64, attachment_id: &str, observer: bool) -> Result<String, WireError> {
        let id = encode_component(pty_id);
        let path = format!("/api/experimental/persistent-pty/{id}/connect-token");
        let (v, ..) = self.exchange("POST", &path, Some(&b"{}"[..]), Some(Duration::from_secs(15)), &[("x-opencode-ticket", "1")])?.json("POST", &path)?;
        let ticket = v["data"]["ticket"]
            .as_str()
            .or_else(|| v["ticket"].as_str())
            .filter(|t| !t.is_empty())
            .ok_or_else(|| WireError::new("POST", &path, WireKind::Shape("missing ticket in reply".into())))?;
        let ws = match self.base.split_once("://") {
            Some(("https", rest)) => format!("wss://{rest}"),
            Some((_, rest)) => format!("ws://{rest}"),
            None => format!("ws://{}", self.base),
        };
        let role = if observer { "&role=observer" } else { "&takeover=true" };
        Ok(format!(
            "{ws}/api/experimental/persistent-pty/{id}/connect?ticket={}&cursor={}&attachment_id={}{role}&input_protocol=1",
            encode_component(ticket),
            cursor.max(0),
            encode_component(attachment_id),
        ))
    }
}