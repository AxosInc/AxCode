use serde_json::{Value, json};
use std::sync::mpsc;

use rune::Waker;

#[derive(Clone, Debug)]
pub struct RouteDiagnostic {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub ready: bool,
    pub advanced: bool,
}

#[derive(Clone, Debug)]
pub struct HistoryEntry {
    pub time_label: String,
    pub mode: String,
    pub ok: bool,
    pub ip: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LookSettings {
    pub dialog_opacity: u8,
    pub modal_w: f32,
    pub modal_h: f32,
    pub bg_path: String,
    pub bg_opacity: u8,
    pub bg_blur: u8,
    pub bg_fit: String,
    pub bg_paused: bool,
    pub accent_color: String,
    pub text_color: String,
    pub composer_color: String,
    pub composer_opacity: u8,
    pub composer_border: String,
    pub recovery_color: String,
    pub recovery_opacity: u8,
    pub rainbow_target: String,
    pub show_all_modes: bool,
    pub verbose_status: bool,
    pub win_dictation: bool,
}

pub const DEFAULT_MODAL_W: f32 = 1120.0;
pub const DEFAULT_MODAL_H: f32 = 840.0;

const LEGACY_MODAL_W: [f32; 2] = [720.0, 960.0];
const LEGACY_MODAL_H: [f32; 2] = [640.0, 760.0];

impl Default for LookSettings {
    fn default() -> Self {
        Self {
            dialog_opacity: 95,
            modal_w: DEFAULT_MODAL_W,
            modal_h: DEFAULT_MODAL_H,
            bg_path: String::new(),
            bg_opacity: 78,
            bg_blur: 0,
            bg_fit: "fill".into(),
            bg_paused: false,
            accent_color: String::new(),
            text_color: String::new(),
            composer_color: String::new(),
            composer_opacity: 100,
            composer_border: String::new(),
            recovery_color: String::new(),
            recovery_opacity: 100,
            rainbow_target: "text".into(),
            show_all_modes: false,
            verbose_status: false,
            win_dictation: false,
        }
    }
}

pub(crate) fn look_file() -> std::path::PathBuf {
    infinite_core::host::state_dir().join("infinite-look.json")
}

fn history_file() -> std::path::PathBuf {
    infinite_core::host::state_dir().join("infinite-history.json")
}

pub fn load_look() -> LookSettings {
    let mut s = LookSettings::default();
    let Ok(raw) = std::fs::read_to_string(look_file()) else {
        return s;
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return s;
    };
    if let Some(n) = v["dialogOpacity"].as_u64() {
        s.dialog_opacity = n.min(100) as u8;
    }
    if let Some(w) = v["modalW"].as_f64() {
        let w = (w as f32).clamp(420.0, 1280.0);
        if !LEGACY_MODAL_W.contains(&w) {
            s.modal_w = w;
        }
    }
    if let Some(h) = v["modalH"].as_f64() {
        let h = (h as f32).clamp(320.0, 960.0);
        if !LEGACY_MODAL_H.contains(&h) {
            s.modal_h = h;
        }
    }
    if let Some(p) = v["bgPath"].as_str() {
        s.bg_path = p.to_string();
    }
    if let Some(n) = v["bgOpacity"].as_u64() {
        s.bg_opacity = n.min(100) as u8;
    }
    if let Some(n) = v["bgBlur"].as_u64() {
        s.bg_blur = n.min(100) as u8;
    }
    if let Some(b) = v["bgPaused"].as_bool() {
        s.bg_paused = b;
    }
    if let Some(c) = v["accentColor"].as_str() {
        s.accent_color = c.to_string();
    }
    if let Some(f) = v["bgFit"].as_str() {
        s.bg_fit = if f == "fit" { "fit".into() } else { "fill".into() };
    }
    if let Some(c) = v["textColor"].as_str() {
        s.text_color = c.to_string();
    }
    if let Some(c) = v["composerColor"].as_str() {
        s.composer_color = c.to_string();
    }
    if let Some(n) = v["composerOpacity"].as_u64() {
        s.composer_opacity = n.min(100) as u8;
    }
    if let Some(c) = v["composerBorder"].as_str() {
        s.composer_border = c.to_string();
    }
    if let Some(c) = v["recoveryColor"].as_str() {
        s.recovery_color = c.to_string();
    }
    if let Some(n) = v["recoveryOpacity"].as_u64() {
        s.recovery_opacity = n.min(100) as u8;
    }
    if let Some(r) = v["rainbowTarget"].as_str() {
        s.rainbow_target = if r == "background" { "background".into() } else { "text".into() };
    }
    if let Some(b) = v["showAllModes"].as_bool() {
        s.show_all_modes = b;
    }
    if let Some(b) = v["verboseStatus"].as_bool() {
        s.verbose_status = b;
    }
    if let Some(b) = v["winDictation"].as_bool() {
        s.win_dictation = b;
    }
    s
}

pub fn save_look(s: &LookSettings) {
    let file = look_file();
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let body = json!({
        "dialogOpacity": s.dialog_opacity,
        "modalW": s.modal_w,
        "modalH": s.modal_h,
        "bgPath": s.bg_path,
        "bgOpacity": s.bg_opacity,
        "bgBlur": s.bg_blur,
        "bgFit": s.bg_fit,
        "bgPaused": s.bg_paused,
        "accentColor": s.accent_color,
        "textColor": s.text_color,
        "composerColor": s.composer_color,
        "composerOpacity": s.composer_opacity,
        "composerBorder": s.composer_border,
        "recoveryColor": s.recovery_color,
        "recoveryOpacity": s.recovery_opacity,
        "rainbowTarget": s.rainbow_target,
        "showAllModes": s.show_all_modes,
        "verboseStatus": s.verbose_status,
        "winDictation": s.win_dictation,
    });
    let _ = std::fs::write(file, serde_json::to_string_pretty(&body).unwrap_or_default());
}

pub fn load_history() -> Vec<HistoryEntry> {
    let Ok(raw) = std::fs::read_to_string(history_file()) else {
        return Vec::new();
    };
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&raw) else {
        return Vec::new();
    };
    items
        .into_iter()
        .take(10)
        .map(|v| HistoryEntry {
            time_label: v["time"].as_str().unwrap_or("").to_string(),
            mode: v["mode"].as_str().unwrap_or("").to_string(),
            ok: v["ok"].as_bool().unwrap_or(false),
            ip: v["ip"].as_str().unwrap_or("").to_string(),
        })
        .collect()
}

pub fn append_history(mode: &str, ok: bool, ip: &str) -> Vec<HistoryEntry> {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let h = (secs / 3600) % 24;
    let m = (secs / 60) % 60;
    let s = secs % 60;
    let mut entries = load_history();
    entries.insert(
        0,
        HistoryEntry {
            time_label: format!("{h:02}:{m:02}:{s:02} UTC"),
            mode: mode.to_string(),
            ok,
            ip: ip.to_string(),
        },
    );
    entries.truncate(10);
    let file = history_file();
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let arr: Vec<Value> = entries
        .iter()
        .map(|e| json!({ "time": e.time_label, "mode": e.mode, "ok": e.ok, "ip": e.ip }))
        .collect();
    let _ = std::fs::write(file, serde_json::to_string_pretty(&arr).unwrap_or_default());
    entries
}

#[derive(Clone, Debug)]
pub enum WorkerMsg {
    Booted {
        mode: String,
        auto_route: bool,
        auto_rotate: bool,
        fast_rotate: bool,
        attempts: i64,
        country: String,
        custom: String,
        rotate_url: String,
        socks: String,
        vpn_locations: String,
        warp_engine: String,
        burned: usize,
        ok: bool,
        message: String,
        ip: String,
        provider_status: Value,
        routes: Vec<RouteDiagnostic>,
        token_stats: infinite_core::watch::TokenStats,
        look: LookSettings,
        history: Vec<HistoryEntry>,
    },
    ModeResult {
        selected: String,
        mode: String,
        ok: bool,
        message: String,
        ip: String,
        needs_restart: bool,
        history: Vec<HistoryEntry>,
        generation: u64,
    },
    IpChecked {
        ok: bool,
        message: String,
        ip: String,
    },
    OptionsSaved {
        auto_rotate: bool,
        fast_rotate: bool,
        attempts: i64,
        country: String,
        custom: String,
        rotate_url: String,
        socks: String,
        vpn_locations: String,
        warp_engine: String,
        burned: usize,
        message: String,
        ok: bool,
        toggle: bool,
    },
    StatusRefreshed {
        provider_status: Value,
        routes: Vec<RouteDiagnostic>,
        burned: usize,
        message: Option<String>,
        ok: bool,
    },
    ProxyListFetched {
        ok: bool,
        appended: String,
        message: String,
    },
    ProvidersResult {
        ok: bool,
        message: String,
        provider_status: Value,
    },
    DictateResult {
        ok: bool,
        message: String,
    },
    TokensRefreshed(infinite_core::watch::TokenStats),
    WatchStatus {
        message: String,
        ip: Option<String>,
    },
    Pool {
        state: Result<Value, String>,
        rotated: bool,
    },
}

fn wake(waker: &Option<Waker>) {
    if let Some(w) = waker {
        w();
    }
}

fn send_wake(tx: &mpsc::Sender<WorkerMsg>, waker: &Option<Waker>, msg: WorkerMsg) {
    let _ = tx.send(msg);
    wake(waker);
}


mod boot;
mod diagnostics;
mod options;
mod pool;
mod providers;
mod routing;

pub use boot::{action_gen, cut_since, spawn_boot};
pub(super) use boot::{ACTION_GEN, CUT_GEN, HELD, current_mode, engine_lock, send_auto, send_locked};
pub(super) use diagnostics::collect_diagnostics;
pub use options::{SaveOptionsInput, spawn_clear_burned, spawn_ensure_providers, spawn_refresh_status, spawn_refresh_tokens, spawn_save_and_reapply, spawn_save_options};
pub use pool::{spawn_fetch_proxy_list, spawn_refresh_pool, spawn_rotate_pool, spawn_use_free_list};
pub use providers::{spawn_dictate, spawn_providers_login, spawn_providers_save, spawn_restore_defaults};
pub use routing::{spawn_check_ip, spawn_fix_connection, spawn_new_ip, spawn_set_mode, spawn_stop_lock};
