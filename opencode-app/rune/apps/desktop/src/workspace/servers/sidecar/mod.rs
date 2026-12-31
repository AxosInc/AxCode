
#![deny(unsafe_code)]

mod cli;
mod process;
mod pty_handoff;
mod service;
mod shell_env;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once, OnceLock, mpsc};

use opencode_kit::client::Server;
use opencode_kit::servers::HttpBase;
use opencode_servers::sidecar::{self as machine, ConnectMode, Effect, Event, ReplyId};
use rune::machine::Attempt;

struct Inner {
    state: machine::State,
    next_reply: ReplyId,
    waiters: HashMap<ReplyId, mpsc::Sender<Result<HttpBase, String>>>,
    published: Option<HttpBase>,
    published_version: u64,
    retry_notice: Option<String>,
    wakers: Vec<rune::Waker>,
}

struct Manager {
    inner: Mutex<Inner>,
    disposed: AtomicBool,
}

static MANAGER: OnceLock<Manager> = OnceLock::new();
static STARTED: Once = Once::new();

pub fn managed() -> bool {
    if (crate::headless() && !crate::flag("--live")) || crate::arg("--server").is_some() || crate::arg("--fixture").is_some() || crate::demo::requested() {
        return false;
    }
    let explicit_env = std::env::var_os("OPENCODE_SERVER_URL")
        .and_then(|v| v.into_string().ok())
        .is_some_and(|v| !v.trim().is_empty());
    !explicit_env
}

pub fn start() {
    if !managed() {
        return;
    }
    let _ = manager();
}

pub fn connection() -> Result<Server, String> {
    request(false)
}

pub fn reconnect() -> Result<Server, String> {
    request(true)
}

pub fn resolve_cli_command() -> (Option<Vec<String>>, BTreeMap<String, String>) {
    let (_, isolated) = server_flags();
    let env = shell_env::service_env(isolated);
    let command = cli::resolve(&env, isolated).ok().map(|c| c.command).filter(|c| !c.is_empty());
    (command, env)
}

pub fn cached_cli_command() -> Option<Vec<String>> {
    let (_, isolated) = server_flags();
    let env = shell_env::service_env(isolated);
    cli::resolve_fast(&env, isolated).filter(|c| !c.is_empty())
}

pub fn login_env() -> Option<BTreeMap<String, String>> {
    shell_env::login_env()
}

pub fn current() -> Option<Server> {
    let m = MANAGER.get()?;
    let inner = m.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    inner.published.as_ref().map(server_from_http)
}

pub fn current_credentials() -> Option<(String, Option<String>)> {
    let m = MANAGER.get()?;
    let inner = m.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    inner.published.as_ref().map(|h| (h.url.clone(), h.password.clone()))
}

pub fn published_version() -> u64 {
    let Some(m) = MANAGER.get() else { return 0 };
    m.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).published_version
}

pub fn poll_notice(s: &mut crate::App) {
    let Some(m) = MANAGER.get() else { return };
    let notice = m
        .inner
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .retry_notice
        .take();
    if let Some(msg) = notice {
        *s.diag.status = msg.clone();
        crate::status_toast::say(s, "Restarting background service", &msg);
    }
}

fn report_retry_notice(message: String) {
    let Some(m) = MANAGER.get() else { return };
    let wake_list = {
        let mut inner = m.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        inner.retry_notice = Some(message);
        inner.wakers.clone()
    };
    for w in wake_list {
        w();
    }
}

pub fn register_wake(wake: rune::Waker) {
    let Some(m) = MANAGER.get() else { return };
    let mut inner = m.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if inner.wakers.len() >= 16 {
        inner.wakers.remove(0);
    }
    inner.wakers.push(wake);
}

pub fn dispose() {
    let Some(m) = MANAGER.get() else { return };
    m.disposed.store(true, Ordering::Relaxed);
    dispatch(m, Event::Disposed);
}

pub fn shutdown_on_quit(stop_service: bool) {
    dispose();
    if !stop_service || !managed() {
        return;
    }
    let (reuse, isolated) = server_flags();
    if reuse {
        return;
    }
    let env = shell_env::cached_service_env(isolated);
    let Some(file) = registration_file(false, isolated, cli::bundled_probe_version().as_deref(), Some(&env)) else { return };
    if let Err(err) = service::stop(&file, service::PtyMode::Clear, service::DEFAULT_TIMING) {
        eprintln!("opencode-rune: failed to stop local background service on quit: {err}");
    }
}

fn server_from_http(http: &HttpBase) -> Server {
    let s = Server::anonymous(&http.url);
    match &http.password {
        Some(pw) if !pw.is_empty() => s.with_password(pw),
        _ => s,
    }
}

fn manager() -> &'static Manager {
    let initial_connect = Mutex::new(None);
    let mgr = MANAGER.get_or_init(|| {
        let (state, initial_fx) = machine::State::new();
        for effect in initial_fx {
            if let Effect::Connect { attempt, mode } = effect {
                *initial_connect.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some((attempt, mode));
            }
        }
        Manager {
            inner: Mutex::new(Inner {
                state,
                next_reply: 0,
                waiters: HashMap::new(),
                published: None,
                published_version: 0,
                retry_notice: None,
                wakers: Vec::new(),
            }),
            disposed: AtomicBool::new(false),
        }
    });
    STARTED.call_once(|| {
        let (attempt, mode) = initial_connect
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .unwrap_or((Attempt(1), ConnectMode::Initial));
        spawn_connect(attempt, mode);
    });
    mgr
}

fn request(is_reconnect: bool) -> Result<Server, String> {
    let m = manager();
    let (tx, rx) = mpsc::channel();
    let reply_id = {
        let mut inner = m.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        inner.next_reply = inner.next_reply.wrapping_add(1);
        let id = inner.next_reply;
        inner.waiters.insert(id, tx);
        id
    };
    let event = if is_reconnect { Event::ReconnectRequested(reply_id) } else { Event::ConnectionRequested(reply_id) };
    dispatch(m, event);
    rx.recv()
        .unwrap_or_else(|_| Err(machine::DISPOSED_ERROR.into()))
        .map(|http| server_from_http(&http))
}

fn dispatch(m: &Manager, event: Event) {
    let mut replies_ok: Vec<(mpsc::Sender<Result<HttpBase, String>>, HttpBase)> = Vec::new();
    let mut replies_err: Vec<(mpsc::Sender<Result<HttpBase, String>>, String)> = Vec::new();
    let mut connects: Vec<(Attempt, ConnectMode)> = Vec::new();
    let mut verifies: Vec<Attempt> = Vec::new();
    let mut wake_list: Vec<rune::Waker> = Vec::new();

    {
        let mut inner = m.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let fx = machine::step(&mut inner.state, event);
        for effect in fx {
            match effect {
                Effect::Connect { attempt, mode } => connects.push((attempt, mode)),
                Effect::Verify { attempt } => verifies.push(attempt),
                Effect::Publish(data) => {
                    inner.published = Some(data);
                    inner.published_version = inner.published_version.wrapping_add(1);
                    inner.retry_notice = None;
                    wake_list = inner.wakers.clone();
                }
                Effect::Resolve { replies, data } => {
                    for id in replies {
                        if let Some(tx) = inner.waiters.remove(&id) {
                            replies_ok.push((tx, data.clone()));
                        }
                    }
                }
                Effect::Reject { replies, error } => {
                    for id in replies {
                        if let Some(tx) = inner.waiters.remove(&id) {
                            replies_err.push((tx, error.clone()));
                        }
                    }
                }
            }
        }
    }

    for (tx, data) in replies_ok {
        tx.send(Ok(data)).ok();
    }
    for (tx, err) in replies_err {
        tx.send(Err(err)).ok();
    }
    for w in wake_list {
        w();
    }
    for (attempt, mode) in connects {
        spawn_connect(attempt, mode);
    }
    for attempt in verifies {
        spawn_verify(attempt);
    }
}

fn spawn_connect(attempt: Attempt, mode: ConnectMode) {
    let _ = std::thread::Builder::new().name("opencode-sidecar".into()).spawn(move || {
        let Some(m) = MANAGER.get() else { return };
        if mode == ConnectMode::Initial
            && let Some(data) = probe_initial()
        {
            dispatch(m, Event::ProbeSucceeded { attempt, data });
            return;
        }
        match ensure_service(mode, &m.disposed) {
            Ok(data) => dispatch(m, Event::ConnectSucceeded { attempt, data }),
            Err(error) => {
                eprintln!("opencode-rune: local background service failed: {error}");
                dispatch(m, Event::ConnectFailed { attempt, error });
            }
        }
    });
}

fn spawn_verify(attempt: Attempt) {
    let _ = std::thread::Builder::new().name("opencode-sidecar-verify".into()).spawn(move || {
        let Some(m) = MANAGER.get() else { return };
        match ensure_service(ConnectMode::Initial, &m.disposed) {
            Ok(data) => dispatch(m, Event::VerifySucceeded { attempt, data }),
            Err(error) => {
                eprintln!("opencode-rune: local background service verification failed: {error}");
                dispatch(m, Event::VerifyFailed { attempt, error });
            }
        }
    });
}

/// Optional Blood sidecar. Enabled by AXCODE_SIDECAR_BACKEND=blood or AXCODE_BLOOD_URL.
/// A reachable Blood endpoint wins; otherwise the existing TS sidecar path runs as fallback.
fn blood_endpoint() -> Option<HttpBase> {
    let enabled = std::env::var("AXCODE_SIDECAR_BACKEND").ok().is_some_and(|v| v.eq_ignore_ascii_case("blood"))
        || std::env::var("AXCODE_BLOOD_URL").ok().is_some_and(|v| !v.trim().is_empty());
    if !enabled {
        return None;
    }
    let (url, password) = blood_registration()?;
    let password = password.trim().to_owned();
    if url.trim().is_empty() || password.is_empty() {
        return None;
    }
    let origin = service::normalize_origin(&url)?;
    let candidate = Server::anonymous(&origin).with_password(&password);
    candidate.read("/api/info").ok()?;
    Some(HttpBase { url: origin, password: Some(password) })
}

fn blood_registration() -> Option<(String, String)> {
    if let Some(url) = std::env::var("AXCODE_BLOOD_URL").ok().filter(|v| !v.trim().is_empty()) {
        let password = std::env::var("AXCODE_BLOOD_PASSWORD").ok().unwrap_or_default();
        return Some((url, password));
    }
    let mut files: Vec<PathBuf> = Vec::new();
    if let Ok(file) = std::env::var("AXCODE_BLOOD_SERVICE_FILE") {
        if !file.trim().is_empty() {
            files.push(PathBuf::from(file));
        }
    }
    if let Ok(dir) = std::env::var("AXCODE_STATE_DIR") {
        if !dir.trim().is_empty() {
            files.push(PathBuf::from(dir).join("service-prod.json"));
        }
    }
    if let Ok(dir) = std::env::var("AXCODE_DATA_DIR") {
        if !dir.trim().is_empty() {
            files.push(PathBuf::from(dir).join("state").join("service-prod.json"));
        }
    }
    if let Some(dir) = crate::dirs::data() {
        files.push(dir.join("state").join("axcode").join("service-prod.json"));
    }
    for file in files {
        let Ok(raw) = std::fs::read_to_string(&file) else { continue };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
        let url = value["url"].as_str().unwrap_or_default().to_owned();
        let password = value["password"].as_str().unwrap_or_default().to_owned();
        if !url.is_empty() && !password.is_empty() {
            return Some((url, password));
        }
    }
    None
}

fn probe_initial() -> Option<HttpBase> {
    if let Some(data) = blood_endpoint() {
        return Some(data);
    }
    let (reuse, isolated) = server_flags();
    let required = if reuse || isolated { None } else { cli::bundled_probe_version() };
    let file = registration_file(reuse, isolated, required.as_deref(), None)?;
    let endpoint = service::discover(&file, required.as_deref())?;
    let password = endpoint.password.filter(|p| !p.is_empty())?;
    let origin = service::normalize_origin(&endpoint.url)?;
    Some(HttpBase { url: origin, password: Some(password) })
}

fn server_flags() -> (bool, bool) {
    let packaged = !cfg!(debug_assertions);
    let flag = |k: &str| std::env::var_os(k).is_some_and(|v| v == "1");
    let reuse = !packaged && flag("OPENCODE_DESKTOP_REUSE_SERVER");
    let isolated = !packaged && !reuse && flag("OPENCODE_DESKTOP_ISOLATED_SERVER");
    (reuse, isolated)
}

fn lookup_env(env: Option<&BTreeMap<String, String>>, key: &str) -> Option<std::ffi::OsString> {
    let Some(map) = env else {
        return std::env::var_os(key);
    };
    map.get(key)
        .or_else(|| {
            if cfg!(windows) {
                map.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
            } else {
                None
            }
        })
        .map(std::ffi::OsString::from)
}

fn channel_service_name(channel: &str) -> String {
    match channel {
        "latest" | "dev" | "beta" | "next" => "service.json".to_owned(),
        other => {
            let sanitized: String = other
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '-' })
                .collect();
            format!("service-{sanitized}.json")
        }
    }
}

fn custom_channel_service_name(version: &str) -> Option<String> {
    // Released AxCode CLIs (1.x, prod channel) register under service-prod.json; the preview
    // channel versions keep their 0.0.0-<channel>-<timestamp> naming.
    let Some(rest) = version.strip_prefix("0.0.0-") else {
        return Some(channel_service_name("prod"));
    };
    let (channel, ts) = rest.rsplit_once('-')?;
    if ts.len() != 12 || !ts.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if channel.is_empty() || channel == "dev" || channel.starts_with("dev-") {
        return None;
    }
    Some(channel_service_name(channel))
}

fn registration_file(
    reuse: bool,
    isolated: bool,
    bundled_version: Option<&str>,
    env: Option<&BTreeMap<String, String>>,
) -> Option<PathBuf> {
    let var = |k: &str| lookup_env(env, k);
    if reuse {
        if let Some(custom) = var("OPENCODE_DESKTOP_REUSE_SERVICE_FILE").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(custom));
        }
        return service::state_dir_with(var).map(|d| {
            for rel in ["axcode/service-prod.json", "axcode/service.json", "opencode/service-prod.json", "opencode/service.json"] {
                let candidate = d.join(rel);
                if candidate.is_file() {
                    return candidate;
                }
            }
            d.join("axcode").join("service.json")
        });
    }
    let state = if isolated { crate::dirs::data()? } else { service::state_dir_with(var)? };
    let dir = state.join("axcode");
    let local = var("OPENCODE_DESKTOP_SERVER_CHANNEL").is_some_and(|v| v == "local");
    let name = if local {
        "service-local.json".to_owned()
    } else if let Some(custom) = bundled_version.and_then(custom_channel_service_name) {
        custom
    } else {
        // Probes pass no version. Pick an existing registration before falling back, so a running
        // released CLI (service-prod.json) is found without starting a second service.
        ["service-prod.json", "service.json"]
            .into_iter()
            .map(|name| dir.join(name))
            .find(|path| path.is_file())
            .and_then(|path| path.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "service.json".to_owned())
    };
    Some(dir.join(name))
}

fn ensure_service(mode: ConnectMode, disposed: &AtomicBool) -> Result<HttpBase, String> {
    if let Some(data) = blood_endpoint() {
        return Ok(data);
    }
    let (reuse, isolated) = server_flags();
    let env = shell_env::service_env(isolated);
    let resolved = cli::resolve(&env, isolated)?;
    let file = registration_file(reuse, isolated, resolved.version.as_deref(), Some(&env))
        .ok_or_else(|| "Could not resolve service registration path".to_owned())?;

    let version = if reuse || !resolved.bundled {
        None
    } else {
        resolved.version.as_deref().and_then(|v| cli::service_version(isolated, mode, v))
    };

    let mut command = resolved.command.clone();
    command.push("serve".into());
    command.push("--service".into());
    if isolated {
        command.push("--hostname".into());
        command.push("0.0.0.0".into());
        command.push("--port".into());
        command.push(0x0c0c_u16.to_string());
    }

    let run = |req_version: Option<&str>| {
        service::ensure(
            &service::EnsureOptions {
                file: &file,
                version: req_version,
                command: &command,
                env: &env,
                timing: service::DEFAULT_TIMING,
                on_retry: &report_retry_notice,
            },
            disposed,
        )
    };

    let endpoint = match run(version.as_deref()) {
        Ok(ep) => ep,
        Err(err)
            if resolved.bundled
                && cli::should_retry_ensure(version.as_deref(), &err)
                && resolved.version.is_some() =>
        {
            run(resolved.version.as_deref())?
        }
        Err(err) => return Err(err),
    };

    let password = endpoint
        .password
        .filter(|p| !p.is_empty())
        .ok_or_else(|| "V2 CLI background service did not provide authentication".to_owned())?;
    let origin = service::normalize_origin(&endpoint.url)
        .ok_or_else(|| format!("Invalid background service URL: {}", endpoint.url))?;

    let running_version = service::read_info(&file).and_then(|i| i.version);
    if mode == ConnectMode::Initial
        && let (Some(staged), Some(bundled_ver)) = (resolved.staged_binary.clone(), resolved.version.clone())
        && let Some(running_ver) = running_version
    {
        let keep = cli::kept_stages(&bundled_ver, Some(&running_ver));
        let _ = std::thread::Builder::new()
            .name("opencode-cli-clean".into())
            .spawn(move || cli::clean_stages(&staged, &keep));
    }

    Ok(HttpBase { url: origin, password: Some(password) })
}