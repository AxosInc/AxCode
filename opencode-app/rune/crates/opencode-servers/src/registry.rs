
use opencode_kit::servers::key::{ServerKey, normalize_server_url};
pub use opencode_kit::servers::{HttpBase, loopback_origin};
use serde_json::{Value, json};

use crate::plugin_server::PluginStatus;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ServerConn {
    Sidecar { http: HttpBase, display_name: Option<String>, label: Option<String> },
    Http { http: HttpBase, auth_token: Option<bool>, display_name: Option<String>, label: Option<String> },
    Plugin { key: ServerKey, plugin: String, status: PluginStatus, managed: bool, display_name: Option<String>, label: Option<String> },
}

impl ServerConn {
    pub fn http_server(url: &str) -> Option<ServerConn> {
        Some(ServerConn::Http { http: HttpBase::new(normalize_server_url(url)?), auth_token: None, display_name: None, label: None })
    }

    pub fn key(&self) -> ServerKey {
        match self {
            ServerConn::Sidecar { .. } => ServerKey::sidecar(),
            ServerConn::Http { http, .. } => ServerKey::new(&http.url),
            ServerConn::Plugin { key, .. } => key.clone(),
        }
    }

    pub fn builtin(&self) -> bool {
        matches!(self, ServerConn::Sidecar { .. })
    }

    pub fn http(&self) -> Option<&HttpBase> {
        match self {
            ServerConn::Sidecar { http, .. } | ServerConn::Http { http, .. } => Some(http),
            ServerConn::Plugin { status: PluginStatus::Ready { http }, .. } => Some(http),
            ServerConn::Plugin { .. } => None,
        }
    }

    pub fn display_name(&self) -> Option<&str> {
        match self {
            ServerConn::Sidecar { display_name, .. } | ServerConn::Http { display_name, .. } | ServerConn::Plugin { display_name, .. } => display_name.as_deref(),
        }
    }

    pub fn label(&self) -> Option<&str> {
        match self {
            ServerConn::Sidecar { label, .. } | ServerConn::Http { label, .. } | ServerConn::Plugin { label, .. } => label.as_deref(),
        }
    }

    pub fn managed(&self) -> bool {
        matches!(self, ServerConn::Plugin { managed: true, .. })
    }

    pub fn local(&self, own_url: Option<&str>) -> bool {
        if self.builtin() {
            return true;
        }
        let (ServerConn::Http { http, .. }, Some(own)) = (self, own_url) else { return false };
        loopback_origin(&http.url).is_some_and(|origin| Some(origin) == loopback_origin(own))
    }

    pub fn credentials(&self) -> Credentials {
        match self {
            ServerConn::Plugin { status, .. } => Credentials { controller: String::new(), auth: status.http().map(HttpBase::credentials) },
            ServerConn::Http { http, .. } => Credentials { controller: http.credentials(), auth: Some(http.credentials()) },
            ServerConn::Sidecar { http, .. } => Credentials { controller: String::new(), auth: Some(http.credentials()) },
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Credentials {
    pub controller: String,
    pub auth: Option<String>,
}

pub fn server_name(conn: &ServerConn, ignore_display_name: bool) -> String {
    if let Some(name) = conn.display_name().filter(|_| !ignore_display_name) {
        return name.to_owned();
    }
    let url = conn.http().map(|h| h.url.as_str()).unwrap_or("");
    url.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_owned()
}

pub fn server_label(conn: &ServerConn, current: bool, hostname: Option<&str>, this_computer: &str) -> String {
    if let Some(name) = conn.display_name() {
        return name.to_owned();
    }
    if current {
        return hostname.filter(|h| !h.is_empty()).unwrap_or(this_computer).to_owned();
    }
    server_name(conn, false)
}

pub fn server_tag(all: usize, current: bool, label: impl FnOnce() -> String) -> Option<String> {
    (all >= 2 && !current).then(label)
}

pub fn server_hint(current: bool, label: &str, this_computer: &str) -> Option<String> {
    (current && label != this_computer).then(|| this_computer.to_owned())
}

pub fn resolve_server_list(provided: &[ServerConn], stored: &[ServerConn]) -> Vec<ServerConn> {
    let mut list: Vec<ServerConn> = Vec::new();
    for conn in provided {
        match list.iter_mut().find(|c| c.key() == conn.key()) {
            Some(slot) => *slot = conn.clone(),
            None => list.push(conn.clone()),
        }
    }
    for conn in stored {
        match list.iter_mut().find(|c| c.key() == conn.key()) {
            Some(slot) => *slot = overlay(slot, conn),
            None => list.push(conn.clone()),
        }
    }
    list
}

fn overlay(existing: &ServerConn, stored: &ServerConn) -> ServerConn {
    let ServerConn::Http { http, auth_token, display_name, label } = stored else { return stored.clone() };
    let base = existing.http().cloned().unwrap_or_default();
    let http = HttpBase { url: http.url.clone(), password: http.password.clone().or(base.password) };
    let display_name = display_name.clone().or_else(|| existing.display_name().map(str::to_owned));
    let label = label.clone().or_else(|| existing.label().map(str::to_owned));
    ServerConn::Http { http, auth_token: *auth_token, display_name, label }
}

pub fn can_remove_server(key: &ServerKey, provided: &[ServerConn], stored: &[ServerConn]) -> bool {
    if provided.iter().any(|c| c.key() == *key) {
        return false;
    }
    stored.iter().any(|c| matches!(c, ServerConn::Http { http, .. } if http.url == key.as_str()))
}

pub fn resolve_visible_servers(servers: &[ServerConn], hidden: impl Fn(&ServerKey) -> bool) -> Vec<ServerConn> {
    let visible: Vec<ServerConn> = servers.iter().filter(|c| !hidden(&c.key())).cloned().collect();
    if !visible.is_empty() || servers.is_empty() {
        return visible;
    }
    vec![servers.iter().find(|c| c.builtin()).unwrap_or(&servers[0]).clone()]
}

pub fn http_from_json(v: &Value) -> Option<ServerConn> {
    if let Some(url) = v.as_str() {
        return ServerConn::http_server(url);
    }
    let text = |v: &Value| v.as_str().map(str::to_owned);
    let http = if v.get("http").is_some() { &v["http"] } else { v };
    let url = normalize_server_url(http["url"].as_str()?)?;
    let http = HttpBase { url, password: text(&http["password"]) };
    Some(ServerConn::Http { http, auth_token: v["authToken"].as_bool(), display_name: text(&v["displayName"]), label: text(&v["label"]) })
}

pub fn http_to_json(conn: &ServerConn) -> Option<Value> {
    let ServerConn::Http { http, auth_token, display_name, label } = conn else { return None };
    let mut base = json!({ "url": http.url });
    if let Some(p) = &http.password {
        base["password"] = json!(p);
    }
    let mut v = json!({ "type": "http", "http": base });
    if let Some(t) = auth_token {
        v["authToken"] = json!(t);
    }
    if let Some(n) = display_name {
        v["displayName"] = json!(n);
    }
    if let Some(l) = label {
        v["label"] = json!(l);
    }
    Some(v)
}