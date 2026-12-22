
#[cfg(not(target_arch = "wasm32"))]
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use rune::time::Instant;

#[cfg(target_arch = "wasm32")]
use rune::Waker;
use serde_json::Value;

use crate::model::{self, Delivery, Pending, SessionInfo};
use crate::wire_error::{WireError, WireKind};

mod automations;
pub mod browser_rpc;
mod downloads;
pub(crate) mod http;
mod hub;
mod ids;
mod jobs;
pub mod mcp;
mod media;
mod mentions;
#[cfg(not(target_arch = "wasm32"))]
pub use media::TempMediaFile;
mod output_head;
mod plugins;
#[cfg(not(target_arch = "wasm32"))]
mod preview;
#[cfg(not(target_arch = "wasm32"))]
pub use preview::{PreviewAbort, PreviewHttpHead};
#[cfg(not(target_arch = "wasm32"))]
mod reach;
pub mod rewrite;
mod sse;
#[cfg(not(target_arch = "wasm32"))]
mod streams;
mod upload;
#[cfg(target_arch = "wasm32")]
pub mod web;
mod wire;
mod worker;

pub use automations::{AutomationEndpoint, is_automation_endpoint_unsupported};
pub use downloads::{export_filename, save_download, set_download_dir};
pub use hub::{EventHub, HUB_AT, connect_workers, heard_at};
pub use ids::{message_id, session_id};
pub use jobs::{JobEndpoint, is_job_endpoint_unsupported};
pub use plugins::{PluginEndpoint, is_plugin_endpoint_unsupported};
#[cfg(not(target_arch = "wasm32"))]
pub use reach::reach_back;
#[cfg(not(target_arch = "wasm32"))]
pub use streams::verify as verify_streams;

#[cfg(target_arch = "wasm32")]
pub fn verify_streams() {}

#[cfg(target_arch = "wasm32")]
pub fn reach_back(_seen: &mut u64) -> Vec<String> {
    Vec::new()
}

#[cfg(target_arch = "wasm32")]
impl Server {
    pub fn watch_reach(&self, _wake: Option<Waker>) {}

    pub fn refusing(&self) -> bool {
        false
    }
}
pub use upload::UploadError;
pub use wire::{FlagsOutcome, Incoming, Request, Ticket, TicketKind, Write};
pub use worker::{SESSION_INDEX_LIMIT, SESSION_INDEX_PATH, connect, connect_with_idle};

pub const DEFAULT_SERVER: &str = "http://127.0.0.1:4096";

pub fn default_server() -> String {
    #[allow(clippy::disallowed_methods)]
    server_or_default(std::env::var("OPENCODE_SERVER_URL").ok())
}

fn server_or_default(env: Option<String>) -> String {
    env.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()).unwrap_or_else(|| DEFAULT_SERVER.to_owned())
}

pub const MEDIA_CAPABILITY: &str = "experimental-media-uri";

pub use crate::prompt::{AgentInput, FileInput, Inline, Mention, PathAttachment, Prompt, SkillInput};

pub(crate) fn encode_component(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", base64(bytes))
}

fn list(v: &Value) -> Vec<Value> {
    v["data"].as_array().or_else(|| v.as_array()).cloned().unwrap_or_default()
}

#[derive(Clone, Copy, Debug)]
pub struct ReadTiming {
    pub first_byte: Instant,
    pub bytes: usize,
    pub parsing: Instant,
}

#[derive(Clone, Copy)]
pub(crate) enum Expect<'a> {
    Prompt(Option<&'a str>),
    Command,
}

pub enum Prepared {
    Prompt(Vec<u8>),
    Command(Vec<u8>),
}

#[derive(Clone)]
pub struct Server {
    pub base: String,
    pub(crate) auth: Option<String>,
    pub(crate) media_refs: bool,
    pub(crate) remote_files: bool,
    pub(crate) agent: std::sync::OnceLock<ureq::Agent>,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server").field("base", &self.base).finish_non_exhaustive()
    }
}

fn base64(input: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(input)
}

pub(crate) fn base64_into(input: &[u8], out: &mut Vec<u8>) {
    use base64::Engine;
    let start = out.len();
    out.resize(start + input.len().div_ceil(3) * 4, 0);
    let written = base64::engine::general_purpose::STANDARD.encode_slice(input, &mut out[start..]).unwrap_or(0);
    out.truncate(start + written);
}

impl Server {
    pub fn wake_reconnects() { worker::wake_reconnects(); }
    pub fn new(base: &str) -> Server {
        let clean = base.trim_end_matches('/').to_owned();
        #[allow(clippy::disallowed_methods)]
        let password = std::env::var("OPENCODE_SERVER_PASSWORD")
            .ok()
            .or_else(|| crate::local_service::password_for_base(&clean));
        let auth = password
            .map(|p| p.trim().to_owned())
            .filter(|p| !p.is_empty())
            .map(|p| format!("Basic {}", base64(format!("opencode:{p}").as_bytes())));
        Server { agent: std::sync::OnceLock::new(), base: clean, auth, media_refs: false, remote_files: false }
    }

    pub fn anonymous(base: &str) -> Server {
        let clean = base.trim_end_matches('/').to_owned();
        Server { agent: std::sync::OnceLock::new(), base: clean, auth: None, media_refs: false, remote_files: false }
    }

    pub fn with_password(mut self, password: &str) -> Server {
        self.auth = Some(format!("Basic {}", base64(format!("opencode:{}", password.trim()).as_bytes())));
        self
    }

    pub fn auth_header(&self) -> Option<&str> {
        self.auth.as_deref()
    }

    pub fn with_remote_files(mut self) -> Server {
        self.remote_files = true;
        self
    }

    pub fn with_media_refs(mut self) -> Server {
        self.media_refs = true;
        self
    }

    pub fn read(&self, path: &str) -> Result<Value, WireError> {
        self.get_with(path, self.media_refs.then_some(MEDIA_CAPABILITY))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn addr(&self) -> Option<SocketAddr> {
        let (scheme, rest) = self.base.split_once("://")?;
        let host = rest.split('/').next()?.replace("localhost", "127.0.0.1");
        if let Ok(a) = host.parse() {
            return Some(a);
        }
        let port = if scheme == "https" { 443 } else { 80 };
        let host = if host.rsplit_once(':').is_some_and(|(_, p)| p.parse::<u16>().is_ok()) { host } else { format!("{host}:{port}") };
        std::net::ToSocketAddrs::to_socket_addrs(&host).ok()?.next()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn reachable(&self) -> bool {
        self.addr().is_some_and(|a| TcpStream::connect_timeout(&a, Duration::from_millis(250)).is_ok())
    }

    pub fn is_local(&self) -> bool {
        if self.remote_files {
            return false;
        }
        let host = self.base.split("://").nth(1).unwrap_or("").split('/').next().unwrap_or("");
        let host = host.rsplit_once(':').map_or(host, |(h, _)| h);
        matches!(host, "127.0.0.1" | "localhost" | "[::1]")
    }

    pub fn get(&self, path: &str) -> Result<Value, WireError> {
        self.get_with(path, None)
    }

    pub fn get_ready(&self, path: &str) -> Result<Value, WireError> {
        self.ready(|| self.get_json(path, None, Duration::from_secs(15)).map(|(v, _)| v))
    }

    fn ready<T>(&self, f: impl Fn() -> Result<T, WireError>) -> Result<T, WireError> {
        let mut wait = Duration::from_millis(250);
        for _ in 0..5 {
            match f() {
                Err(e) if e.status() == Some(503) => rune::task::sleep(wait),
                done => return done,
            }
            wait *= 2;
        }
        f()
    }

    fn get_with(&self, path: &str, capabilities: Option<&str>) -> Result<Value, WireError> {
        self.get_timed(path, capabilities).map(|(v, _)| v)
    }

    pub fn get_text_ready(&self, path: &str) -> Result<String, WireError> {
        self.ready(|| self.json_text(path))
    }

    pub fn get_text(&self, path: &str) -> Result<String, WireError> {
        self.json_text(path)
    }

    fn json_text(&self, path: &str) -> Result<String, WireError> {
        let answer = self.exchange("GET", path, None, Some(Duration::from_secs(15)), &[])?;
        let text = String::from_utf8_lossy(&answer.body).into_owned();
        answer.json("GET", path).map(|_| text)
    }

    pub fn read_timed(&self, path: &str) -> Result<(Value, ReadTiming), WireError> {
        self.get_timed(path, self.media_refs.then_some(MEDIA_CAPABILITY))
    }

    fn get_timed(&self, path: &str, capabilities: Option<&str>) -> Result<(Value, ReadTiming), WireError> {
        self.get_json(path, capabilities, Duration::from_secs(15))
    }

    pub(crate) fn get_json(&self, path: &str, capabilities: Option<&str>, timeout: Duration) -> Result<(Value, ReadTiming), WireError> {
        let caps;
        let headers: &[(&str, &str)] = match capabilities {
            Some(c) => {
                caps = [("X-OpenCode-Capabilities", c)];
                &caps
            }
            None => &[],
        };
        let answer = self.exchange("GET", path, None, Some(timeout), headers)?;
        let first_byte = answer.first_byte;
        let (value, bytes, parsing) = answer.json("GET", path)?;
        Ok((value, ReadTiming { first_byte, bytes, parsing }))
    }

    pub fn media(&self, hash: &str) -> Result<Vec<u8>, WireError> {
        self.get_bytes(&format!("/api/experimental/media/{hash}"))
    }

    pub fn get_bytes(&self, path: &str) -> Result<Vec<u8>, WireError> {
        self.exchange("GET", path, None, Some(Duration::from_secs(60)), &[])?.bytes("GET", path)
    }

    pub fn write(&self, method: &'static str, path: &str, body: Option<Value>) -> Result<Value, WireError> {
        self.write_within(method, path, body, Duration::from_secs(15))
    }

    pub(crate) fn write_bytes(&self, path: &str, body: Vec<u8>, expect: Expect) -> Result<Value, WireError> {
        rune::marks::mark("net.sending");
        let timeout = matches!(expect, Expect::Prompt(_)).then_some(Duration::from_secs(15));
        let answer = self.exchange("POST", path, Some(&body), timeout, &[])?;
        let status = answer.status;
        let (v, _, _) = answer.json("POST", path)?;
        let what = match (expect, v["data"]["id"].as_str()) {
            (Expect::Command, _) => return Ok(v),
            (Expect::Prompt(Some(want)), Some(got)) if got != want => format!("JSON naming message {got}, not {want}"),
            (Expect::Prompt(_), Some(_)) => return Ok(v),
            (Expect::Prompt(_), None) => "JSON without the message's id (data.id)".into(),
        };
        Err(crate::wire_error::WireError::new("POST", path, crate::wire_error::WireKind::NotOpenCode { status, what }))
    }

    pub(crate) fn write_within(&self, method: &'static str, path: &str, body: Option<Value>, timeout: Duration) -> Result<Value, WireError> {
        self.write_raw(method, path, body.map(|b| b.to_string().into_bytes()), Some(timeout))
    }

    pub(crate) fn write_raw(&self, method: &'static str, path: &str, body: Option<Vec<u8>>, timeout: Option<Duration>) -> Result<Value, WireError> {
        let answer = self.exchange(method, path, body.as_deref(), timeout, &[])?;
        Ok(answer.json(method, path)?.0)
    }

    pub fn send_prompt(&self, session: &str, text: &str) -> Result<(), WireError> {
        self.write("POST", &format!("/api/session/{session}/prompt"), Some(serde_json::json!({ "text": text }))).map(|_| ())
    }

    pub fn send(&self, session: &str, prompt: &Prompt) -> Result<Option<String>, WireError> {
        let request = self.prepare(session, prompt);
        self.send_prepared(session, prompt, request)
    }

    pub fn prepare(&self, session: &str, prompt: &Prompt) -> Prepared {
        rune::marks::mark("net.prompt");
        let request = match prompt.command {
            Some(_) => Prepared::Command(prompt.command_body().to_string().into_bytes()),
            None => Prepared::Prompt(self.with_mentions(None, session, prompt).body_bytes()),
        };
        rune::marks::mark("net.body");
        request
    }

    pub fn send_prepared(&self, session: &str, prompt: &Prompt, request: Prepared) -> Result<Option<String>, WireError> {
        self.apply_choice(session, prompt)?;
        self.post_prepared(session, prompt, request)
    }

    pub(crate) fn post_prepared(&self, session: &str, prompt: &Prompt, request: Prepared) -> Result<Option<String>, WireError> {
        match request {
            Prepared::Command(body) => self.write_bytes(&format!("/api/session/{session}/command"), body, Expect::Command).map(|_| None),
            Prepared::Prompt(body) => {
                let v = self.write_bytes(&format!("/api/session/{session}/prompt"), body, Expect::Prompt(prompt.id.as_deref()))?;
                rune::marks::mark("net.answered");
                Ok(v["data"]["id"].as_str().map(str::to_owned))
            }
        }
    }

    pub(crate) fn apply_choice(&self, session: &str, prompt: &Prompt) -> Result<(), WireError> {
        if prompt.delivery == Some(Delivery::Queue) {
            return Ok(());
        }
        if let Some(agent) = &prompt.agent {
            self.switch_agent(session, agent)?;
        }
        if let Some(m) = &prompt.model {
            self.switch_model(session, m)?;
        }
        Ok(())
    }

    pub fn switch_agent(&self, session: &str, agent: &str) -> Result<(), WireError> {
        self.write("POST", &format!("/api/session/{session}/agent"), Some(serde_json::json!({ "agent": agent }))).map(|_| ())
    }

    pub fn switch_model(&self, session: &str, m: &model::ModelRef) -> Result<(), WireError> {
        let mut v = serde_json::json!({ "id": m.id, "providerID": m.provider });
        if !m.variant.is_empty() && m.variant != "default" {
            v["variant"] = m.variant.clone().into();
        }
        self.write("POST", &format!("/api/session/{session}/model"), Some(serde_json::json!({ "model": v }))).map(|_| ())
    }

    pub fn reply_permission(&self, session: &str, request: &str, decision: &str) -> Result<(), WireError> {
        let path = format!("/api/session/{session}/permission/{request}/reply");
        self.write("POST", &path, Some(serde_json::json!({ "decision": decision }))).map(|_| ())
    }

    pub fn reply_form(&self, session: &str, form: &str, answer: Value) -> Result<(), WireError> {
        let path = format!("/api/session/{session}/form/{form}/reply");
        self.write("POST", &path, Some(serde_json::json!({ "answer": answer }))).map(|_| ())
    }

    pub fn cancel_form(&self, session: &str, form: &str) -> Result<(), WireError> {
        self.write("DELETE", &format!("/api/session/{session}/form/{form}"), None).map(|_| ())
    }

    pub fn interrupt(&self, session: &str) -> Result<(), WireError> {
        self.write("POST", &format!("/api/session/{session}/interrupt"), None).map(|_| ())
    }

    pub fn interrupt_ack(&self, session: &str) -> Result<Option<bool>, WireError> {
        self.write("POST", &format!("/api/session/{session}/interrupt"), None).map(|v| v["interrupted"].as_bool())
    }

    pub fn stop(&self, session: &str) -> Result<Option<bool>, WireError> {
        self.write("POST", &format!("/api/session/{session}/interrupt?resume=true"), None).map(|v| v["interrupted"].as_bool())
    }

    pub fn background(&self, session: &str) -> Result<(), WireError> {
        self.write("POST", &format!("/api/session/{session}/background"), None).map(|_| ())
    }

    pub fn create_session(&self, directory: &str) -> Result<SessionInfo, WireError> {
        self.create(serde_json::json!({ "location": { "directory": directory } }))
    }

    pub fn create_session_as(&self, id: &str, directory: &str, agent: Option<&str>, model: Option<&model::ModelRef>) -> Result<SessionInfo, WireError> {
        let mut body = serde_json::json!({ "id": id, "location": { "directory": directory } });
        if let Some(agent) = agent {
            body["agent"] = agent.into();
        }
        if let Some(m) = model {
            body["model"] = serde_json::json!({ "id": m.id, "providerID": m.provider });
            if !m.variant.is_empty() && m.variant != "default" {
                body["model"]["variant"] = m.variant.clone().into();
            }
        }
        self.create(body)
    }

    fn create(&self, body: Value) -> Result<SessionInfo, WireError> {
        let v = self.write("POST", "/api/session", Some(body))?;
        let info = model::parse_session(v.get("data").unwrap_or(&v));
        if info.id.is_empty() { Err(WireError::new("POST", "/api/session", WireKind::Shape("no session in the reply".into()))) } else { Ok(info) }
    }

    pub fn start_as(&self, id: &str, directory: &str, prompt: &Prompt, after_create: impl FnOnce(&SessionInfo)) -> Result<SessionInfo, WireError> {
        let created = self.create_session_as(id, directory, prompt.agent.as_deref(), prompt.model.as_ref());
        let sent = created.as_ref().map_err(WireError::clone).and_then(|info| {
            after_create(info);
            let prompt = self.with_mentions(Some(directory), id, prompt);
            self.write_bytes(&format!("/api/session/{id}/prompt"), prompt.body_bytes(), Expect::Prompt(prompt.id.as_deref()))
        });
        match sent {
            Ok(_) => created,
            Err(e) => {
                if created.is_ok() && (e.is_skill_load_error() || matches!(e.kind, WireKind::Status { status, .. } if (400..500).contains(&status) && ![408, 409, 425, 429].contains(&status))) {
                    self.delete_session(id).ok();
                }
                Err(e)
            }
        }
    }

    pub fn create_worktree(&self, project: &str, from: &str, branch: Option<&str>) -> Result<String, WireError> {
        let mut body = serde_json::json!({ "projectID": project, "from": from });
        if let Some(b) = branch {
            body["branch"] = b.into();
        }
        let v = self.write_within("POST", "/api/worktree", Some(body), Duration::from_secs(600))?;
        v.get("data").unwrap_or(&v)["directory"].as_str().map(str::to_owned).ok_or_else(|| WireError::new("POST", "/api/worktree", WireKind::Shape("no directory in the reply".into())))
    }

    pub fn remove_worktree(&self, project: &str, directory: &str) -> Result<(), WireError> {
        self.remove_worktree_force(project, directory, true)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_in_new_worktree(&self, id: &str, project: &str, from: &str, branch: Option<&str>, prompt: &Prompt, made: impl FnOnce(), after_create: impl FnOnce(&SessionInfo)) -> Result<SessionInfo, WireError> {
        let directory = self.create_worktree(project, from, branch)?;
        made();
        self.start_as(id, &directory, prompt, after_create)
    }

    pub fn branches(&self, directory: &str, search: &str) -> Result<Vec<String>, WireError> {
        let path = format!("/api/vcs/branch?location%5Bdirectory%5D={}&search={}&limit=50", encode_component(directory), encode_component(search));
        let v = self.get(&path)?;
        Ok(list(&v).iter().filter_map(|b| b.as_str().map(str::to_owned)).collect())
    }

    pub fn resolve_location(&self, directory: &str) -> Result<model::LocationInfo, WireError> {
        let path = format!("/api/location?location%5Bdirectory%5D={}", encode_component(directory));
        let v = self.get(&path)?;
        model::parse_location(&v).ok_or_else(|| WireError::new("GET", &path, WireKind::Shape("no location in the reply".into())))
    }

    pub fn projects(&self) -> Result<Vec<model::Project>, WireError> {
        self.get("/api/project").map(|v| model::parse_projects(&v))
    }

    pub fn children(&self, session: &str) -> Result<Vec<model::SessionInfo>, WireError> {
        const PAGE: usize = 200;
        let mut out = Vec::new();
        let mut path = format!("/api/session?parentID={}&order=desc&limit={PAGE}", encode_component(session));
        loop {
            let page = self.get(&path)?;
            let sessions = model::parse_sessions(&page);
            let full = sessions.len() >= PAGE;
            out.extend(sessions);
            match page["cursor"]["next"].as_str() {
                Some(next) if full => path = format!("/api/session?cursor={}&limit={PAGE}", encode_component(next)),
                _ => return Ok(out),
            }
        }
    }

    pub fn open_project(&self, directory: &str) -> Result<(model::LocationInfo, Vec<model::Project>), WireError> {
        let location = self.resolve_location(directory)?;
        let projects = self.projects()?;
        Ok((location, projects))
    }

    pub fn delete_session(&self, session: &str) -> Result<(), WireError> {
        self.write("DELETE", &format!("/api/session/{session}"), None).map(|_| ())
    }

    pub fn cancel_inbox(&self, session: &str, item: &str) -> Result<(), WireError> {
        self.write("DELETE", &format!("/api/session/{session}/inbox/{item}"), None).map(|_| ())
    }

    pub fn set_delivery(&self, session: &str, item: &str, delivery: Delivery) -> Result<(), WireError> {
        let body = serde_json::json!({ "delivery": delivery.as_str() });
        self.write("PATCH", &format!("/api/session/{session}/inbox/{item}"), Some(body)).map(|_| ())
    }

    pub fn pending_permissions(&self, session: &str) -> Result<Vec<Pending>, WireError> {
        let v = self.get(&format!("/api/session/{session}/permission"))?;
        Ok(list(&v).iter().filter_map(model::parse_permission).collect())
    }

    pub fn pending_forms(&self, session: &str) -> Result<Vec<Pending>, WireError> {
        let v = self.get(&format!("/api/session/{session}/form"))?;
        Ok(list(&v).iter().filter_map(model::parse_form).collect())
    }

    pub fn pending(&self, session: &str) -> Vec<Pending> {
        let mut out = self.pending_permissions(session).unwrap_or_default();
        out.extend(self.pending_forms(session).unwrap_or_default());
        out
    }
}