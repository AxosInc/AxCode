use serde_json::{Value, json};
use std::sync::mpsc;

use rune::Waker;
use super::{WorkerMsg, send_wake};

pub fn spawn_providers_login(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>) {
    infinite_core::watch::runtime().spawn(async move {
        let res = infinite_core::providers::deepai_login().await;
        let status = infinite_core::providers::provider_status().await.unwrap_or(Value::Null);
        let (ok, message) = match res {
            Ok(v) => (
                v["ok"].as_bool().unwrap_or(false),
                v["message"].as_str().unwrap_or("DeepAI sign-in finished.").to_string(),
            ),
            Err(e) => (false, e),
        };
        send_wake(
            &tx,
            &waker,
            WorkerMsg::ProvidersResult {
                ok,
                message,
                provider_status: status,
            },
        );
    });
}

pub fn spawn_providers_save(
    tx: mpsc::Sender<WorkerMsg>,
    waker: Option<Waker>,
    deepai_key: String,
    omniroute_url: String,
    omniroute_key: String,
) {
    infinite_core::watch::runtime().spawn(async move {
        let res = infinite_core::providers::save_providers(deepai_key, omniroute_url, omniroute_key, true).await;
        let status = infinite_core::providers::provider_status().await.unwrap_or(Value::Null);
        let (ok, message) = match res {
            Ok(v) => (
                v["ok"].as_bool().unwrap_or(true),
                v["message"].as_str().unwrap_or("Providers saved.").to_string(),
            ),
            Err(e) => (false, e),
        };
        send_wake(
            &tx,
            &waker,
            WorkerMsg::ProvidersResult {
                ok,
                message,
                provider_status: status,
            },
        );
    });
}

pub fn spawn_restore_defaults(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>) {
    infinite_core::watch::runtime().spawn(async move {
        let mut opts = infinite_core::engine::get_options().unwrap_or_else(|_| json!({}));
        if let Some(obj) = opts.as_object_mut() {
            obj.insert("auto".into(), Value::Bool(true));
            obj.insert("fast".into(), Value::Bool(false));
            obj.insert("country".into(), Value::String(String::new()));
            obj.insert("custom".into(), Value::String(String::new()));
        }
        let ok = infinite_core::engine::set_options(opts).await.is_ok();
        let saved = infinite_core::engine::get_options().unwrap_or_else(|_| json!({}));
        send_wake(
            &tx,
            &waker,
            WorkerMsg::OptionsSaved {
                auto_rotate: saved["auto"].as_bool().unwrap_or(true),
                fast_rotate: saved["fast"].as_bool().unwrap_or(false),
                attempts: saved["attempts"].as_i64().unwrap_or(20),
                country: saved["country"].as_str().unwrap_or("").to_string(),
                custom: saved["custom"].as_str().unwrap_or("").to_string(),
                rotate_url: saved["rotateUrl"].as_str().unwrap_or("").to_string(),
                socks: saved["socks"].as_str().unwrap_or("").to_string(),
                vpn_locations: saved["vpnLocations"].as_str().unwrap_or("").to_string(),
                warp_engine: saved["warpEngine"].as_str().unwrap_or("auto").to_string(),
                burned: saved["burned"].as_u64().unwrap_or(0) as usize,
                message: "Defaults restored: free proxy list, Auto-rotate on, theme colors.".into(),
                ok,
                toggle: false,
            },
        );
    });
}

pub fn spawn_dictate(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>) {
    std::thread::Builder::new()
        .name("infinite-dictate".into())
        .spawn(move || {
            let (ok, message) = match infinite_core::dictate::voice_typing() {
                Ok(v) => (
                    v["ok"].as_bool().unwrap_or(false),
                    v["message"].as_str().unwrap_or("").to_string(),
                ),
                Err(e) => (false, e),
            };
            send_wake(&tx, &waker, WorkerMsg::DictateResult { ok, message });
        })
        .ok();
}
