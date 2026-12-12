use serde_json::Value;
use std::sync::Arc;
use std::sync::mpsc;

use rune::Waker;
use super::routing::auto_route;
use super::{WorkerMsg, append_history, collect_diagnostics, load_history, load_look, send_wake};

pub fn spawn_boot(
    tx: mpsc::Sender<WorkerMsg>,
    waker: Option<Waker>,
    sidecar_fn: Arc<dyn Fn() -> Option<(String, Option<String>)> + Send + Sync>,
    restart_fn: Arc<dyn Fn() + Send + Sync>,
) {
    let tx_watch = tx.clone();
    let waker_watch = waker.clone();
    infinite_core::watch::start_background_watch(
        sidecar_fn,
        restart_fn,
        Arc::new(move |message, ip| {
            send_wake(&tx_watch, &waker_watch, WorkerMsg::WatchStatus { message, ip });
        }),
    );

    infinite_core::watch::runtime().spawn(async move {
        let _ = infinite_core::providers::ensure_providers().await;
        let prep = infinite_core::engine::prepare_mode().await.unwrap_or(Value::Null);
        let mode = infinite_core::engine::get_mode()
            .ok()
            .and_then(|v| v.as_str().map(ToOwned::to_owned))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "NONE".into());
        let opts = infinite_core::engine::get_options().unwrap_or(Value::Null);
        let auto_rotate = opts["auto"].as_bool().unwrap_or(true);
        let auto_route = opts["autoRoute"].as_bool().unwrap_or(false);
        let fast_rotate = opts["fast"].as_bool().unwrap_or(false);
        let attempts = opts["attempts"].as_i64().unwrap_or(20);
        let country = opts["country"].as_str().unwrap_or("").to_string();
        let custom = opts["custom"].as_str().unwrap_or("").to_string();
        let rotate_url = opts["rotateUrl"].as_str().unwrap_or("").to_string();
        let socks = opts["socks"].as_str().unwrap_or("").to_string();
        let vpn_locations = opts["vpnLocations"].as_str().unwrap_or("").to_string();
        let warp_engine = opts["warpEngine"].as_str().unwrap_or("auto").to_string();
        let burned = opts["burned"].as_u64().unwrap_or(0) as usize;

        let checked = if prep.is_object() {
            prep
        } else {
            infinite_core::engine::check_ip().await.unwrap_or(Value::Null)
        };
        let ok = checked["ok"].as_bool().unwrap_or(true);
        let ip = checked["ip"]
            .as_str()
            .map(ToOwned::to_owned)
            .filter(|s| !s.is_empty())
            .or_else(|| infinite_core::engine::known_ip().ok().and_then(|v| v.as_str().map(ToOwned::to_owned)))
            .unwrap_or_default();
        let message = checked["message"]
            .as_str()
            .map(ToOwned::to_owned)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| if ok { "Ready".into() } else { "Not connected".into() });

        let provider_status = infinite_core::providers::provider_status().await.unwrap_or(Value::Null);
        let routes = collect_diagnostics(&opts).await;
        let token_stats = infinite_core::watch::get_token_stats();
        let look = load_look();
        let history = load_history();

        send_wake(
            &tx,
            &waker,
            WorkerMsg::Booted {
                mode,
                auto_route,
                auto_rotate,
                fast_rotate,
                attempts,
                country,
                custom,
                rotate_url,
                socks,
                vpn_locations,
                warp_engine,
                burned,
                ok,
                message,
                ip,
                provider_status,
                routes,
                token_stats,
                look,
                history,
            },
        );
    });
}

pub(crate) static ACTION_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn action_gen() -> u64 {
    ACTION_GEN.load(std::sync::atomic::Ordering::SeqCst)
}

pub(crate) static CUT_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn cut_since(generation: u64) -> bool {
    CUT_GEN.load(std::sync::atomic::Ordering::SeqCst) > generation
}

pub(crate) struct EngineLock(f64);

pub(crate) static HELD: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

impl Drop for EngineLock {
    fn drop(&mut self) {
        let _ = infinite_core::engine::unlock_epoch(self.0);
        HELD.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

pub(crate) fn engine_lock(by: &str) -> Option<EngineLock> {
    let epoch = infinite_core::engine::lock(Some(by.into()), None).ok()?.as_f64()?;
    HELD.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    Some(EngineLock(epoch))
}

pub(crate) fn current_mode() -> String {
    infinite_core::engine::get_mode()
        .ok()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .unwrap_or_else(|| "NONE".into())
}

pub(crate) fn send_locked(tx: &mpsc::Sender<WorkerMsg>, waker: &Option<Waker>, generation: u64) {
    let holder = infinite_core::engine::lock_holder(None)
        .ok()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .unwrap_or_default();
    let mode = current_mode();
    send_wake(
        tx,
        waker,
        WorkerMsg::ModeResult {
            selected: if auto_route() { "AUTO".into() } else { mode.clone() },
            mode,
            ok: false,
            message: format!("Another action is still running: {holder}."),
            ip: String::new(),
            needs_restart: false,
            history: Vec::new(),
            generation,
        },
    );
}

pub(crate) async fn send_auto(tx: &mpsc::Sender<WorkerMsg>, waker: &Option<Waker>, generation: u64, prefix: String) {
    let v = infinite_core::engine::auto_connect().await.unwrap_or(Value::Null);
    let mode = v["mode"].as_str().unwrap_or("NONE").to_string();
    let ok = v["ok"].as_bool().unwrap_or(false);
    let ip = v["ip"].as_str().unwrap_or("").to_string();
    let history = append_history(&mode, ok, &ip);
    let message = v["message"].as_str().unwrap_or("Auto");
    send_wake(
        tx,
        waker,
        WorkerMsg::ModeResult {
            selected: "AUTO".into(),
            mode,
            ok,
            message: if prefix.is_empty() { message.to_string() } else { format!("{prefix} {message}") },
            ip,
            needs_restart: true,
            history,
            generation,
        },
    );
}
