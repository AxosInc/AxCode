//! The Rust port of `warp-direct.ts`.

#![forbid(unsafe_code)]

use crate::js_shim as js;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpStream;
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use x25519_dalek::{PublicKey, StaticSecret};

static RUNNING: OnceLock<Mutex<Option<Child>>> = OnceLock::new();
static CURRENT: OnceLock<Mutex<Option<Value>>> = OnceLock::new();

fn running_lock() -> &'static Mutex<Option<Child>> {
    RUNNING.get_or_init(|| Mutex::new(None))
}

fn current_lock() -> &'static Mutex<Option<Value>> {
    CURRENT.get_or_init(|| Mutex::new(None))
}

fn dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_STATE_HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            if cfg!(target_os = "windows") {
                home.join("AppData").join("Local")
            } else {
                home.join(".local").join("state")
            }
        });
    base.join("opencode-infinite")
}

fn state_file() -> PathBuf {
    dir().join("warp-direct.json")
}
fn conf_file() -> PathBuf {
    dir().join("warp-direct.conf")
}
fn log_file() -> PathBuf {
    dir().join("warp-direct.log")
}

fn iso_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Howard Hinnant civil-from-days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let yr = if mo <= 2 { y + 1 } else { y };
    format!("{yr:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}.000Z")
}

/// Port of `tunnelPath` (`warp-direct.ts:39`).
pub fn tunnel_path() -> Result<Value, String> {
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    let names: Vec<String> = if cfg!(target_os = "windows") {
        vec!["wireproxy.exe".into()]
    } else if cfg!(target_os = "linux") {
        vec![format!("wireproxy-linux-{arch}"), "wireproxy".into()]
    } else {
        vec![format!("wireproxy-darwin-{arch}"), "wireproxy".into()]
    };
    for name in &names {
        for dir in crate::host::resource_dirs() {
            let p = dir.join("bin").join(name);
            if p.exists() {
                return Ok(Value::String(p.to_string_lossy().into_owned()));
            }
        }
    }
    let app_path = std::env::var_os("OPENCODE_APP_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    Ok(Value::String(
        app_path
            .join("resources")
            .join("bin")
            .join(&names[0])
            .to_string_lossy()
            .into_owned(),
    ))
}

/// Port of `available` (`warp-direct.ts:57`).
pub fn available() -> Result<Value, String> {
    let p = tunnel_path()?;
    Ok(Value::Bool(
        p.as_str().is_some_and(|s| std::path::Path::new(s).exists()),
    ))
}

/// Port of `portOf` (`warp-direct.ts:59`).
pub fn port_of(value: f64) -> Result<Value, String> {
    Ok(js::number(value))
}

/// Port of `register` (`warp-direct.ts:67`).
pub async fn register() -> Result<Value, String> {
    let secret = StaticSecret::random_from_rng(rand_core::OsRng);
    let public = PublicKey::from(&secret);
    let key = STANDARD.encode(public.as_bytes());
    let own = STANDARD.encode(secret.to_bytes());
    let platform = if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post("https://api.cloudflareclient.com/v0a2158/reg")
        .header("Content-Type", "application/json")
        .header("CF-Client-Version", "a-6.10-2158")
        .header("User-Agent", "okhttp/3.12.1")
        .header("Accept", "application/json")
        .json(&serde_json::json!({
            "key": key,
            "install_id": "",
            "fcm_token": "",
            "tos": iso_now(),
            "model": "PC",
            "serial_number": "",
            "locale": "en_US",
            "type": platform,
            "warp_enabled": true,
        }))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    let addrs = &body["config"]["interface"]["addresses"];
    let address = addrs["v4"].as_str().unwrap_or("");
    let address6 = addrs["v6"].as_str();
    let peer = &body["config"]["peers"][0];
    let peer_key = peer["public_key"].as_str().unwrap_or("");
    let endpoint = peer["endpoint"]["host"].as_str().unwrap_or("");
    if !status.is_success() || address.is_empty() || peer_key.is_empty() || endpoint.is_empty() {
        return Err(format!(
            "Cloudflare refused the WARP registration (HTTP {}).",
            status.as_u16()
        ));
    }
    Ok(serde_json::json!({
        "privateKey": own,
        "address": address,
        "address6": address6.map(|s| Value::String(s.to_string())).unwrap_or_else(js::undefined),
        "peerKey": peer_key,
        "endpoint": endpoint,
    }))
}

/// Port of `config` (`warp-direct.ts:119`).
pub fn config(profile: Value, port: f64) -> Result<Value, String> {
    let pk = profile["privateKey"].as_str().unwrap_or("");
    let addr = profile["address"].as_str().unwrap_or("");
    let peer = profile["peerKey"].as_str().unwrap_or("");
    let ep = profile["endpoint"].as_str().unwrap_or("");
    let addr6 = profile["address6"].as_str().filter(|s| !s.is_empty());
    let address = match addr6 {
        Some(a6) => format!("{addr}/32, {a6}/128"),
        None => format!("{addr}/32"),
    };
    let port_s = js::number_to_string(port);
    Ok(Value::String(format!(
        "# Generated by OpenCode Infinite. Delete this file to force a new registration.\n[Interface]\nAddress = {address}\nPrivateKey = {pk}\nDNS = 1.1.1.1\n\n[Peer]\nPublicKey = {peer}\nEndpoint = {ep}\nAllowedIPs = 0.0.0.0/0, ::/0\n\n[HTTP]\nBindAddress = 127.0.0.1:{port_s}\n"
    )))
}

fn read_profile() -> Option<Value> {
    let text = std::fs::read_to_string(state_file()).ok()?;
    let stored: Value = serde_json::from_str(&text).ok()?;
    let p = stored.get("profile")?;
    let has = ["privateKey", "address", "peerKey", "endpoint"]
        .into_iter()
        .all(|k| {
            p.get(k)
                .and_then(|v| v.as_str())
                .is_some_and(|s| !s.is_empty())
        });
    has.then(|| p.clone())
}

/// Port of `forget` (`warp-direct.ts:152`).
pub fn forget() -> Result<Value, String> {
    let _ = std::fs::remove_file(state_file());
    if let Ok(mut g) = current_lock().lock() {
        *g = None;
    }
    Ok(js::undefined())
}

/// Port of `profile` (`warp-direct.ts:157`).
pub fn profile() -> Result<Value, String> {
    if let Ok(g) = current_lock().lock()
        && let Some(p) = g.as_ref()
    {
        return Ok(p.clone());
    }
    Ok(read_profile().unwrap_or_else(js::undefined))
}

fn tail_log(lines: usize) -> String {
    std::fs::read_to_string(log_file())
        .map(|s| {
            let all: Vec<_> = s.trim().split('\n').collect();
            let start = all.len().saturating_sub(lines);
            all[start..].join(" / ")
        })
        .unwrap_or_default()
}

/// Port of `stop` (`warp-direct.ts:168`).
pub async fn stop() -> Result<Value, String> {
    let child_opt = running_lock().lock().ok().and_then(|mut g| g.take());
    if let Some(mut child) = child_opt
        && child.try_wait().ok().flatten().is_none()
    {
        let _ = child.kill();
        let _ = child.wait();
    }
    Ok(js::undefined())
}

fn ready_probe(port: u16, timeout_ms: u64) -> bool {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms))
    else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(timeout_ms)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(timeout_ms)));
    if stream
        .write_all(b"CONNECT www.cloudflare.com:443 HTTP/1.1\r\nHost: www.cloudflare.com:443\r\n\r\n")
        .is_err()
    {
        return false;
    }
    let mut buf = [0u8; 32];
    let Ok(n) = stream.read(&mut buf) else {
        return false;
    };
    let head = String::from_utf8_lossy(&buf[..n]);
    head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200")
}

/// Port of `start` (`warp-direct.ts:217`).
pub async fn start(port: f64) -> Result<Value, String> {
    if available()? != Value::Bool(true) {
        return Err("The WARP tunnel (wireproxy) is missing from this build.".into());
    }
    let _ = stop().await?;
    let port_u16 = port as u16;
    // Only a leftover wireproxy is ours to kill; another program on the port is left alone.
    crate::engine::kill_lingering(port_u16, &["wireproxy"]);
    std::thread::sleep(Duration::from_millis(100));

    let stored = read_profile();
    let has_v6 = stored
        .as_ref()
        .and_then(|p| p.get("address6"))
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.is_empty());
    let prof = if has_v6 {
        stored.unwrap_or(Value::Null)
    } else {
        match register().await {
            Ok(p) => p,
            Err(e) => match stored {
                Some(s) => s,
                None => return Err(e),
            },
        }
    };
    let need_write = current_lock()
        .lock()
        .ok()
        .is_none_or(|g| g.as_ref() != Some(&prof));
    if need_write {
        let _ = std::fs::create_dir_all(dir());
        let stored_json = serde_json::json!({ "profile": prof, "registeredAt": iso_now() });
        let _ = std::fs::write(
            state_file(),
            serde_json::to_string_pretty(&stored_json).unwrap_or_default(),
        );
    }
    if let Ok(mut g) = current_lock().lock() {
        *g = Some(prof.clone());
    }

    let _ = std::fs::create_dir_all(dir());
    let cfg_text = config(prof.clone(), port)?;
    let _ = std::fs::write(conf_file(), cfg_text.as_str().unwrap_or(""));
    let _ = std::fs::write(log_file(), "");

    let tp = tunnel_path()?;
    let exe = tp.as_str().unwrap_or("");
    let cpath = conf_file();
    let log_out = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_file())
        .ok();
    let mut cmd = Command::new(exe);
    cmd.args(["-c", &cpath.to_string_lossy()])
        .stdin(Stdio::null());
    if let Some(f) = log_out
        && let Ok(f2) = f.try_clone()
    {
        cmd.stdout(Stdio::from(f)).stderr(Stdio::from(f2));
    }
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x0800_0000);
    let child = cmd.spawn().map_err(|e| e.to_string())?;
    if let Ok(mut g) = running_lock().lock() {
        *g = Some(child);
    }

    let deadline = Instant::now() + Duration::from_millis(25_000);
    while Instant::now() < deadline {
        let alive = running_lock()
            .lock()
            .ok()
            .and_then(|mut g| g.as_mut().map(|c| c.try_wait().ok().flatten().is_none()))
            .unwrap_or(false);
        if !alive {
            return Err(format!(
                "The WARP tunnel stopped as soon as it started: {}",
                tail_log(4)
            ));
        }
        let left = deadline
            .saturating_duration_since(Instant::now())
            .as_millis() as u64;
        if ready_probe(port_u16, left.clamp(250, 2_000)) {
            return Ok(prof);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!(
        "The WARP tunnel did not answer in time: {}",
        tail_log(4)
    ))
}

/// Port of `rotate` (`warp-direct.ts:293`).
pub async fn rotate(port: f64) -> Result<Value, String> {
    let _ = forget()?;
    start(port).await
}

#[cfg(test)]
mod tests {
    use super::{config, port_of};

    #[test]
    fn builds_wireproxy_config() {
        let prof = serde_json::json!({
            "privateKey": "priv",
            "address": "172.16.0.2",
            "address6": "2606:4700::2",
            "peerKey": "peer",
            "endpoint": "162.159.192.1:2408"
        });
        let cfg = config(prof, 40001.0).unwrap();
        let text = cfg.as_str().unwrap();
        assert!(text.contains("BindAddress = 127.0.0.1:40001"));
        assert!(text.contains("2606:4700::2/128"));
        assert_eq!(port_of(40001.0).unwrap(), 40001);
    }
}
