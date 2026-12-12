use serde_json::Value;
use std::sync::mpsc;

use rune::Waker;

use super::{ACTION_GEN, CUT_GEN, HELD, WorkerMsg, action_gen, append_history, current_mode, engine_lock, send_auto, send_locked, send_wake};

pub fn spawn_set_mode(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>, choice: String) {
    if choice == "NONE" {
        return spawn_cut_to_none(tx, waker);
    }
    let generation = action_gen();
    infinite_core::watch::runtime().spawn(async move {
        let Some(_lock) = engine_lock("switching connection") else {
            return send_locked(&tx, &waker, generation);
        };
        if choice == "AUTO" {
            return send_auto(&tx, &waker, generation, String::new()).await;
        }

        let res = infinite_core::engine::switch_mode(choice.clone()).await;
        if res.as_ref().is_ok_and(|v| v["ok"].as_bool() == Some(true)) {
            let _ = infinite_core::engine::set_auto_route(false);
        } else if auto_route() {
            let failed = match &res {
                Ok(v) => v["message"].as_str().unwrap_or("").to_string(),
                Err(e) => e.clone(),
            };
            append_history(&choice, false, "");
            return send_auto(&tx, &waker, generation, failed).await;
        }
        let current = current_mode();
        let fallback = if auto_route() { "AUTO".to_string() } else { current.clone() };
        match res {
            Ok(v) => {
                let ok = v["ok"].as_bool().unwrap_or(false);
                let ip = v["ip"].as_str().unwrap_or("").to_string();
                let selected = if ok { choice.clone() } else { fallback };
                let history = append_history(&choice, ok, &ip);
                send_wake(
                    &tx,
                    &waker,
                    WorkerMsg::ModeResult {
                        selected,
                        mode: current,
                        ok,
                        message: v["message"].as_str().unwrap_or("").to_string(),
                        ip,
                        needs_restart: ok,
                        history,
                        generation,
                    },
                );
            }
            Err(e) => {
                let history = append_history(&choice, false, "");
                send_wake(
                    &tx,
                    &waker,
                    WorkerMsg::ModeResult {
                        selected: fallback,
                        mode: current,
                        ok: false,
                        message: e,
                        ip: String::new(),
                        needs_restart: false,
                        history,
                        generation,
                    },
                );
            }
        }
    });
}

pub(crate) fn spawn_cut_to_none(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>) {
    let generation = ACTION_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    CUT_GEN.store(generation, std::sync::atomic::Ordering::SeqCst);
    infinite_core::watch::runtime().spawn(async move {
        let (ok, message) = match infinite_core::engine::cut_to_none().await {
            Ok(v) => (v["ok"].as_bool().unwrap_or(true), v["message"].as_str().unwrap_or("").to_string()),
            Err(e) => (false, e),
        };
        let history = append_history("NONE", ok, "");
        send_wake(
            &tx,
            &waker,
            WorkerMsg::ModeResult {
                selected: "NONE".into(),
                mode: current_mode(),
                ok,
                message,
                ip: String::new(),
                needs_restart: ok,
                history,
                generation,
            },
        );
    });
}

pub(crate) fn auto_route() -> bool {
    infinite_core::engine::get_options().is_ok_and(|o| o["autoRoute"].as_bool() == Some(true))
}

pub fn spawn_new_ip(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>) {
    let generation = action_gen();
    infinite_core::watch::runtime().spawn(async move {
        let Some(_lock) = engine_lock("getting a new IP") else {
            return send_locked(&tx, &waker, generation);
        };
        let before = infinite_core::engine::get_mode()
            .ok()
            .and_then(|v| v.as_str().map(ToOwned::to_owned))
            .unwrap_or_default();
        let res = infinite_core::engine::new_ip().await;
        let after = infinite_core::engine::get_mode()
            .ok()
            .and_then(|v| v.as_str().map(ToOwned::to_owned))
            .unwrap_or(before.clone());
        match res {
            Ok(v) => {
                let ok = v["ok"].as_bool().unwrap_or(false);
                let ip = v["ip"].as_str().unwrap_or("").to_string();
                let used = v["mode"].as_str().unwrap_or(&after).to_string();
                let history = append_history(&used, ok, &ip);
                send_wake(
                    &tx,
                    &waker,
                    WorkerMsg::ModeResult {
                        selected: if auto_route() { "AUTO".into() } else { used.clone() },
                        mode: after.clone(),
                        ok,
                        message: v["message"].as_str().unwrap_or("New IP").to_string(),
                        ip,
                        needs_restart: ok && before != after,
                        history,
                        generation,
                    },
                );
            }
            Err(e) => {
                let history = append_history(&after, false, "");
                send_wake(
                    &tx,
                    &waker,
                    WorkerMsg::ModeResult {
                        selected: if auto_route() { "AUTO".into() } else { after.clone() },
                        mode: after,
                        ok: false,
                        message: e,
                        ip: String::new(),
                        needs_restart: false,
                        history,
                        generation,
                    },
                );
            }
        }
    });
}

pub fn spawn_fix_connection(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>) {
    let generation = action_gen();
    infinite_core::watch::runtime().spawn(async move {
        let Some(_lock) = engine_lock("fixing the connection") else {
            return send_locked(&tx, &waker, generation);
        };
        let v = infinite_core::engine::auto_connect().await.unwrap_or(Value::Null);
        let mode = v["mode"].as_str().unwrap_or("NONE").to_string();
        let ok = v["ok"].as_bool().unwrap_or(false);
        let ip = v["ip"].as_str().unwrap_or("").to_string();
        let history = append_history(&mode, ok, &ip);
        send_wake(
            &tx,
            &waker,
            WorkerMsg::ModeResult {
                selected: "AUTO".into(),
                mode,
                ok,
                message: v["message"].as_str().unwrap_or("No working route found").to_string(),
                ip,
                needs_restart: true,
                history,
                generation,
            },
        );
    });
}

pub fn spawn_stop_lock(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>) {
    ACTION_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    if HELD.load(std::sync::atomic::Ordering::SeqCst) == 0 {
        let _ = infinite_core::engine::force_unlock(None);
    }
    infinite_core::watch::runtime().spawn(async move {
        let checked = infinite_core::engine::check_ip().await.unwrap_or(Value::Null);
        send_wake(
            &tx,
            &waker,
            WorkerMsg::IpChecked {
                ok: checked["ok"].as_bool().unwrap_or(true),
                message: "Stopped pending connection change".into(),
                ip: checked["ip"].as_str().unwrap_or("").to_string(),
            },
        );
    });
}

pub fn spawn_check_ip(tx: mpsc::Sender<WorkerMsg>, waker: Option<Waker>) {
    infinite_core::watch::runtime().spawn(async move {
        match infinite_core::engine::check_ip().await {
            Ok(v) => send_wake(
                &tx,
                &waker,
                WorkerMsg::IpChecked {
                    ok: v["ok"].as_bool().unwrap_or(false),
                    message: v["message"].as_str().unwrap_or("").to_string(),
                    ip: v["ip"].as_str().unwrap_or("").to_string(),
                },
            ),
            Err(e) => send_wake(
                &tx,
                &waker,
                WorkerMsg::IpChecked {
                    ok: false,
                    message: e,
                    ip: String::new(),
                },
            ),
        }
    });
}
