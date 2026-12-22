use serde_json::{Value, json};
use std::sync::mpsc;

use rune::Waker;
use super::{WorkerMsg, send_wake};

pub fn spawn_refresh_pool(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>, base: String, pass: Option<String>) {
    infinite_core::watch::runtime().spawn(async move {
        let state = infinite_core::engine::warp_pool::state(&base, pass.as_deref()).await;
        send_wake(&tx, &waker, WorkerMsg::Pool { state, rotated: false });
    });
}

pub fn spawn_rotate_pool(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>, base: String, pass: Option<String>, request: Value) {
    infinite_core::watch::runtime().spawn(async move {
        let state = infinite_core::engine::warp_pool::rotate(&base, pass.as_deref(), request).await;
        send_wake(&tx, &waker, WorkerMsg::Pool { state, rotated: true });
    });
}

pub fn spawn_fetch_proxy_list(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>, url: String) {
    infinite_core::watch::runtime().spawn(async move {
        let trimmed = url.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        match infinite_core::engine::fetch_list(trimmed).await {
            Ok(v) if v["ok"].as_bool() == Some(true) => {
                let text = v["text"].as_str().unwrap_or("").trim().to_string();
                let count = text.lines().filter(|l| !l.trim().is_empty()).count();
                send_wake(
                    &tx,
                    &waker,
                    WorkerMsg::ProxyListFetched {
                        ok: true,
                        appended: text,
                        message: format!("List downloaded (+{count} entries). Press Save to use it."),
                    },
                );
            }
            Ok(v) => {
                send_wake(
                    &tx,
                    &waker,
                    WorkerMsg::ProxyListFetched {
                        ok: false,
                        appended: String::new(),
                        message: v["message"]
                            .as_str()
                            .unwrap_or("Could not download proxy list URL.")
                            .to_string(),
                    },
                );
            }
            Err(e) => {
                send_wake(
                    &tx,
                    &waker,
                    WorkerMsg::ProxyListFetched {
                        ok: false,
                        appended: String::new(),
                        message: e,
                    },
                );
            }
        }
    });
}

pub fn spawn_use_free_list(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>) {
    infinite_core::watch::runtime().spawn(async move {
        let mut opts = infinite_core::engine::get_options().unwrap_or_else(|_| json!({}));
        if let Some(obj) = opts.as_object_mut() {
            obj.insert("custom".into(), Value::String(String::new()));
        }
        let ok = infinite_core::engine::set_options(opts).await.is_ok();
        let saved = infinite_core::engine::get_options().unwrap_or_else(|_| json!({}));
        let active_proxy = infinite_core::engine::get_mode()
            .ok()
            .and_then(|v| v.as_str().map(|s| s == "PROXY"))
            .unwrap_or(false);
        if ok && active_proxy {
            let _ = infinite_core::engine::switch_mode("PROXY".into()).await;
        }
        send_wake(
            &tx,
            &waker,
            WorkerMsg::OptionsSaved {
                auto_rotate: saved["auto"].as_bool().unwrap_or(true),
                fast_rotate: saved["fast"].as_bool().unwrap_or(false),
                attempts: saved["attempts"].as_i64().unwrap_or(20),
                country: saved["country"].as_str().unwrap_or("").to_string(),
                custom: String::new(),
                rotate_url: saved["rotateUrl"].as_str().unwrap_or("").to_string(),
                socks: saved["socks"].as_str().unwrap_or("").to_string(),
                vpn_locations: saved["vpnLocations"].as_str().unwrap_or("").to_string(),
                warp_engine: saved["warpEngine"].as_str().unwrap_or("auto").to_string(),
                burned: saved["burned"].as_u64().unwrap_or(0) as usize,
                message: "Cleared custom list. Proxy uses the free list.".into(),
                ok,
                toggle: false,
            },
        );
    });
}
