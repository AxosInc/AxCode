use serde_json::{Value, json};
use std::sync::mpsc;

use rune::Waker;

use super::routing::spawn_set_mode;
use super::{WorkerMsg, collect_diagnostics, current_mode, send_wake};

#[derive(Clone, Debug)]
pub struct SaveOptionsInput {
    pub auto: bool,
    pub fast: bool,
    pub attempts: i64,
    pub country: String,
    pub custom: String,
    pub rotate_url: String,
    pub socks: String,
    pub vpn_locations: String,
    pub warp_engine: String,
    pub toggle: bool,
}

pub fn spawn_save_options(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>, input: SaveOptionsInput) {
    spawn_save_and_reapply(tx, waker, input, None);
}

pub fn spawn_save_and_reapply(
    tx: mpsc::Sender<WorkerMsg>,
    waker: Option<Waker>,
    input: SaveOptionsInput,
    reapply: Option<&'static str>,
) {
    infinite_core::watch::runtime().spawn(async move {
        let mut opts = infinite_core::engine::get_options().unwrap_or_else(|_| json!({}));
        if let Some(obj) = opts.as_object_mut() {
            obj.insert("auto".into(), Value::Bool(input.auto));
            obj.insert("fast".into(), Value::Bool(input.fast));
            obj.insert("attempts".into(), serde_json::json!(input.attempts.clamp(15, 50)));
            obj.insert("country".into(), Value::String(input.country));
            obj.insert("custom".into(), Value::String(input.custom));
            obj.insert("rotateUrl".into(), Value::String(input.rotate_url));
            obj.insert("socks".into(), Value::String(input.socks));
            obj.insert("vpnLocations".into(), Value::String(input.vpn_locations));
            obj.insert("warpEngine".into(), Value::String(input.warp_engine));
        }
        let ok = infinite_core::engine::set_options(opts).await.is_ok();
        let saved = infinite_core::engine::get_options().unwrap_or_else(|_| json!({}));
        send_wake(
            &tx,
            &waker,
            WorkerMsg::OptionsSaved {
                auto_rotate: saved["auto"].as_bool().unwrap_or(input.auto),
                fast_rotate: saved["fast"].as_bool().unwrap_or(input.fast),
                attempts: saved["attempts"].as_i64().unwrap_or(20),
                country: saved["country"].as_str().unwrap_or("").to_string(),
                custom: saved["custom"].as_str().unwrap_or("").to_string(),
                rotate_url: saved["rotateUrl"].as_str().unwrap_or("").to_string(),
                socks: saved["socks"].as_str().unwrap_or("").to_string(),
                vpn_locations: saved["vpnLocations"].as_str().unwrap_or("").to_string(),
                warp_engine: saved["warpEngine"].as_str().unwrap_or("auto").to_string(),
                burned: saved["burned"].as_u64().unwrap_or(0) as usize,
                message: if ok { "Infinite settings saved".into() } else { "Failed saving settings".into() },
                ok,
                toggle: input.toggle,
            },
        );
        if let Some(mode) = reapply.filter(|m| ok && current_mode() == *m) {
            spawn_set_mode(tx, waker, mode.into());
        }
    });
}

pub fn spawn_clear_burned(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>) {
    infinite_core::watch::runtime().spawn(async move {
        let res = infinite_core::engine::clear_burned().await;
        let opts = infinite_core::engine::get_options().unwrap_or(Value::Null);
        let provider_status = infinite_core::providers::provider_status().await.unwrap_or(Value::Null);
        let routes = collect_diagnostics(&opts).await;
        let burned = opts["burned"].as_u64().unwrap_or(0) as usize;
        let (ok, message) = match res {
            Ok(v) => (true, v["message"].as_str().map(ToOwned::to_owned)),
            Err(e) => (false, Some(e)),
        };
        send_wake(
            &tx,
            &waker,
            WorkerMsg::StatusRefreshed {
                provider_status,
                routes,
                burned,
                message,
                ok,
            },
        );
    });
}

pub fn spawn_ensure_providers(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>) {
    infinite_core::watch::runtime().spawn(async move {
        let res = infinite_core::providers::ensure_providers().await;
        let opts = infinite_core::engine::get_options().unwrap_or(Value::Null);
        let provider_status = infinite_core::providers::provider_status().await.unwrap_or(Value::Null);
        let routes = collect_diagnostics(&opts).await;
        let burned = opts["burned"].as_u64().unwrap_or(0) as usize;
        let (ok, msg) = match res {
            Ok(v) => (
                true,
                Some(format!(
                    "Providers synced ({})",
                    v["added"]
                        .as_array()
                        .map(|a| if a.is_empty() { "up to date".into() } else { format!("+{}", a.len()) })
                        .unwrap_or_else(|| "ok".into())
                )),
            ),
            Err(e) => (false, Some(e)),
        };
        send_wake(
            &tx,
            &waker,
            WorkerMsg::StatusRefreshed {
                provider_status,
                routes,
                burned,
                message: msg,
                ok,
            },
        );
    });
}

pub fn spawn_refresh_status(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>) {
    infinite_core::watch::runtime().spawn(async move {
        let opts = infinite_core::engine::get_options().unwrap_or(Value::Null);
        let provider_status = infinite_core::providers::provider_status().await.unwrap_or(Value::Null);
        let routes = collect_diagnostics(&opts).await;
        let burned = opts["burned"].as_u64().unwrap_or(0) as usize;
        send_wake(
            &tx,
            &waker,
            WorkerMsg::StatusRefreshed {
                provider_status,
                routes,
                burned,
                message: None,
                ok: true,
            },
        );
    });
}

pub fn spawn_refresh_tokens(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>) {
    infinite_core::watch::runtime().spawn(async move {
        let stats = infinite_core::watch::get_token_stats();
        send_wake(&tx, &waker, WorkerMsg::TokensRefreshed(stats));
    });
}
