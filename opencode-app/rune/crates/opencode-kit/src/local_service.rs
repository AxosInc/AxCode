
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::Value;

#[cfg(not(target_arch = "wasm32"))]
use crate::client::DEFAULT_SERVER;
use crate::client::Server;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalService {
    pub base: String,
    pub port: u16,
    pub password: Option<String>,
}

pub fn parse_service_json(text: &str) -> Option<LocalService> {
    let v: Value = serde_json::from_str(text).ok()?;
    let (raw_host, port) = match v.get("url").and_then(Value::as_str) {
        Some(url) => {
            let authority = url.trim().strip_prefix("http://")?.split('/').next()?;
            let (host, port) = authority.rsplit_once(':')?;
            (host, port.parse::<u64>().ok()?)
        }
        None => (v.get("hostname").and_then(Value::as_str).unwrap_or("127.0.0.1"), v.get("port")?.as_u64()?),
    };
    let port = u16::try_from(port).ok().filter(|p| *p > 0)?;
    let host = match raw_host.trim() {
        "" | "0.0.0.0" | "localhost" | "127.0.0.1" => "127.0.0.1",
        "::" | "[::]" | "::1" | "[::1]" => "[::1]",
        _ => return None,
    };
    let password = v
        .get("password")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Some(LocalService { base: format!("http://{host}:{port}"), port, password })
}

fn candidate_paths(var: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let set = |k: &str| var(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = rune::dirs::home_from(&var);
    let xdg = |k: &str, fallback: &[&str]| set(k).or_else(|| Some(fallback.iter().fold(home.clone()?, |p, part| p.join(part))));
    let local = var("OPENCODE_DESKTOP_SERVER_CHANNEL").is_some_and(|c| c == "local");
    let registration = if local { "service-local.json" } else { "service.json" };
    let state = xdg("XDG_STATE_HOME", &[".local", "state"]);
    let config = xdg("XDG_CONFIG_HOME", &[".config"]);
    [
        // AxCode CLI 1.0.x ships the prod channel, which registers under service-prod.json.
        if local { None } else { state.as_ref().map(|d| d.join("axcode").join("service-prod.json")) },
        state.as_ref().map(|d| d.join("axcode").join(registration)),
        state.as_ref().map(|d| d.join("opencode").join(registration)),
        set("OPENCODE_CONFIG_DIR").map(|d| d.join("service.json")),
        config.as_ref().map(|d| d.join("axcode").join("service.json")),
        config.as_ref().map(|d| d.join("opencode").join("service.json")),
    ]
    .into_iter()
    .flatten()
    .collect()
}

pub fn read_local_service_from(paths: &[PathBuf]) -> Option<LocalService> {
    paths.iter().find_map(|p| read_one(p))
}

fn read_one(path: &Path) -> Option<LocalService> {
    let text = std::fs::read_to_string(path).ok()?;
    parse_service_json(&text)
}

pub fn read_local_service() -> Option<LocalService> {
    read_local_service_from(&candidate_paths(|k| std::env::var_os(k)))
}

fn local_port(base: &str) -> Option<u16> {
    let (scheme, rest) = base.trim_end_matches('/').split_once("://")?;
    if scheme != "http" {
        return None;
    }
    let host_port = rest.split('/').next()?;
    let (host, port) = host_port.rsplit_once(':')?;
    if !matches!(host, "127.0.0.1" | "localhost" | "[::1]") {
        return None;
    }
    port.parse::<u16>().ok()
}

pub fn password_for_base(base: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    if let Some(password) = page_password(base) {
        return Some(password);
    }
    let port = local_port(base)?;
    let svc = read_local_service()?;
    (svc.port == port).then_some(svc.password).flatten()
}

#[cfg(target_arch = "wasm32")]
static PAGE_PASSWORDS: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

#[cfg(target_arch = "wasm32")]
pub fn remember_page_password(base: &str, password: &str) {
    let base = base.trim_end_matches('/').to_owned();
    let mut all = PAGE_PASSWORDS.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|(b, _)| *b != base);
    all.push((base, password.to_owned()));
}

#[cfg(target_arch = "wasm32")]
fn page_password(base: &str) -> Option<String> {
    let base = base.trim_end_matches('/');
    PAGE_PASSWORDS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(b, _)| b == base).map(|(_, p)| p.clone())
}

#[cfg(not(target_arch = "wasm32"))]
fn answers(server: &Server) -> bool {
    server
        .get_json("/api/info", None, std::time::Duration::from_millis(500))
        .ok()
        .is_some_and(|(v, _)| crate::servers::probe::ServerInfo::from_json(&v).is_some())
}

#[cfg(not(target_arch = "wasm32"))]
fn candidate_for_service(svc: &LocalService, media_refs: bool) -> Server {
    let mut candidate = Server::anonymous(&svc.base);
    if let Some(pw) = &svc.password {
        candidate = candidate.with_password(pw);
    }
    if media_refs {
        candidate = candidate.with_media_refs();
    }
    candidate
}

#[cfg(not(target_arch = "wasm32"))]
fn discover_with_service(default: &Server, explicit_env_url: bool, svc: Option<LocalService>, registered_up: Option<bool>) -> (Server, Option<bool>) {
    if explicit_env_url {
        return (default.clone(), None);
    }
    let reg = svc.as_ref().map(|s| candidate_for_service(s, default.media_refs));
    let reg_up = reg.as_ref().is_some_and(|candidate| registered_up.unwrap_or_else(|| candidate.reachable()));
    if let Some(candidate) = &reg
        && reg_up
        && answers(candidate)
    {
        return (candidate.clone(), Some(true));
    }
    let mut fallback = Server::new(DEFAULT_SERVER);
    if default.media_refs {
        fallback = fallback.with_media_refs();
    }
    let fallback_up = fallback.reachable();
    if fallback_up && answers(&fallback) {
        return (fallback, Some(true));
    }
    match reg {
        Some(candidate) if reg_up => (candidate, Some(true)),
        _ if fallback_up => (fallback, Some(true)),
        Some(candidate) => (candidate, Some(false)),
        None => (fallback, Some(false)),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn registered(default: &Server) -> Option<Server> {
    #[allow(clippy::disallowed_methods)]
    let explicit_env_url = std::env::var("OPENCODE_SERVER_URL").ok().is_some_and(|v| !v.trim().is_empty());
    if explicit_env_url {
        return None;
    }
    read_local_service().map(|svc| candidate_for_service(&svc, default.media_refs))
}

pub fn discover_local_server(default: &Server) -> Server {
    discover_local_reach(default, None).0
}

pub fn discover_local_reach(default: &Server, registered_up: Option<bool>) -> (Server, Option<bool>) {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = registered_up;
        return (default.clone(), None);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        #[allow(clippy::disallowed_methods)]
        let explicit_env_url = std::env::var("OPENCODE_SERVER_URL").ok().is_some_and(|v| !v.trim().is_empty());
        discover_with_service(default, explicit_env_url, read_local_service(), registered_up)
    }
}
