use rune::{TextEdit, Tx};
use std::sync::{Arc};

use crate::{InfiniteHost};
use crate::worker;
use crate::look::apply_look;
use crate::pool_actions::pool_shown;
use infinite_core::host::HostPaths;

#[cfg(not(target_arch = "wasm32"))]
pub fn boot(
    host: &mut dyn InfiniteHost,
    paths: HostPaths,
    sidecar_fn: Arc<dyn Fn() -> Option<(String, Option<String>)> + Send + Sync>,
    restart_fn: Arc<dyn Fn() + Send + Sync>,
) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.booted {
        return;
    }
    st.booted = true;
    infinite_core::host::set_host_paths(paths);
    let cache_waker = waker.clone().unwrap_or_else(|| Arc::new(|| {}));
    st.bg_cache = Some(Arc::new(rune::ImageCache::new(cache_waker)));
    st.busy = true;
    st.status_message = "Preparing connectionÃ¢â‚¬Â¦".into();
    worker::spawn_boot(st.tx.clone(), waker, sidecar_fn, restart_fn);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn shutdown() {
    infinite_core::watch::flush_tokens();
    let _ = infinite_core::engine::shutdown_children();
}

#[cfg(not(target_arch = "wasm32"))]
pub fn poll(host: &mut dyn InfiniteHost, now: f64, _tx: &mut Tx) -> bool {
    let mut changed = false;
    let mut do_restart = false;
    let waker = host.waker();

    loop {
        let msg = {
            let st = host.infinite_mut();
            st.rx.try_recv().ok()
        };
        let Some(msg) = msg else { break };
        changed = true;
        let st = host.infinite_mut();
        match msg {
            worker::WorkerMsg::Booted {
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
            } => {
                st.busy = false;
                st.selected = if auto_route { "AUTO".into() } else { mode.clone() };
                st.mode = mode;
                st.auto_rotate = auto_rotate;
                st.fast_rotate = fast_rotate;
                st.warp_engine = warp_engine;
                st.burned_count = burned;
                st.attempts_input = TextEdit::new(&attempts.to_string());
                st.country_input = TextEdit::new(&country);
                st.proxy_input = TextEdit::new(&custom);
                st.rotate_url_input = TextEdit::new(&rotate_url);
                st.socks_input = TextEdit::new(&socks);
                st.vpn_locations_input = TextEdit::new(&vpn_locations);
                st.status_ok = Some(ok);
                st.status_message = message;
                st.current_ip = ip;
                if let Some(u) = provider_status["omnirouteUrl"].as_str().filter(|s| !s.is_empty()) {
                    st.omniroute_url_input = TextEdit::new(u);
                }
                st.provider_status = provider_status;
                st.routes = routes;
                st.token_stats = token_stats;
                st.history = history;
                st.show_all_modes = look.show_all_modes;
                st.verbose_status = look.verbose_status;
                st.win_dictation = look.win_dictation;
                apply_look(st, look, waker.clone());
                st.last_token_poll = now;
                st.last_ip_poll = now;
            }
            worker::WorkerMsg::ModeResult { generation, .. } if worker::cut_since(generation) => {}
            worker::WorkerMsg::ModeResult { generation, selected, mode, ip, .. }
                if generation != worker::action_gen() =>
            {
                st.selected = selected;
                st.mode = mode;
                if !ip.is_empty() {
                    st.current_ip = ip;
                }
            }
            worker::WorkerMsg::ModeResult {
                selected,
                mode,
                ok,
                message,
                ip,
                needs_restart,
                history,
                generation: _,
            } => {
                st.busy = false;
                st.recovering = false;
                st.selected = selected;
                st.mode = mode;
                st.status_ok = Some(ok);
                st.status_message = message;
                if !history.is_empty() {
                    st.history = history;
                }
                if !ip.is_empty() {
                    st.current_ip = ip;
                }
                if needs_restart {
                    do_restart = true;
                }
            }
            worker::WorkerMsg::IpChecked { ok, message, ip } => {
                st.busy = false;
                st.status_ok = Some(ok);
                if !message.is_empty() {
                    st.status_message = message;
                }
                if !ip.is_empty() {
                    st.current_ip = ip;
                }
            }
            worker::WorkerMsg::OptionsSaved {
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
                message,
                ok,
                toggle,
            } => {
                st.busy = false;
                st.auto_rotate = auto_rotate;
                st.fast_rotate = fast_rotate;
                st.warp_engine = warp_engine;
                st.burned_count = burned;
                st.status_message = if ok { message } else { "Failed saving settings".into() };
                if toggle {
                    continue;
                }
                st.attempts_input = TextEdit::new(&attempts.to_string());
                st.country_input = TextEdit::new(&country);
                st.proxy_input = TextEdit::new(&custom);
                st.rotate_url_input = TextEdit::new(&rotate_url);
                st.socks_input = TextEdit::new(&socks);
                st.vpn_locations_input = TextEdit::new(&vpn_locations);
            }
            worker::WorkerMsg::StatusRefreshed {
                provider_status,
                routes,
                burned,
                message,
                ok,
            } => {
                st.busy = false;
                if let Some(u) = provider_status["omnirouteUrl"].as_str().filter(|s| !s.is_empty())
                    && st.omniroute_url_input.text.trim().is_empty()
                {
                    st.omniroute_url_input = TextEdit::new(u);
                }
                st.provider_status = provider_status;
                st.routes = routes;
                st.burned_count = burned;
                st.status_ok = Some(ok);
                if let Some(m) = message {
                    st.status_message = m;
                }
            }
            worker::WorkerMsg::ProxyListFetched { ok, appended, message } => {
                st.busy = false;
                if ok && !appended.trim().is_empty() {
                    let cur = st.proxy_input.text.trim();
                    let next = if cur.is_empty() {
                        appended
                    } else {
                        format!("{cur}\n{appended}")
                    };
                    st.proxy_input = TextEdit::new(&next);
                    st.proxy_url_input = TextEdit::new("");
                }
                st.status_ok = Some(ok);
                st.status_message = message;
            }
            worker::WorkerMsg::ProvidersResult {
                ok,
                message,
                provider_status,
            } => {
                st.providers_busy = false;
                if ok {
                    st.deepai_key_input = TextEdit::new("");
                    st.omniroute_key_input = TextEdit::new("");
                    st.deepai_manual_key = false;
                }
                if let Some(u) = provider_status["omnirouteUrl"].as_str().filter(|s| !s.is_empty()) {
                    st.omniroute_url_input = TextEdit::new(u);
                }
                st.provider_status = provider_status;
                st.providers_note = Some((ok, message.clone()));
                st.status_ok = Some(ok);
                st.status_message = message;
            }
            worker::WorkerMsg::DictateResult { ok, message } => {
                if !ok && !message.is_empty() {
                    st.status_ok = Some(false);
                    st.status_message = message;
                }
            }
            worker::WorkerMsg::TokensRefreshed(stats) => {
                st.token_stats = stats;
            }
            worker::WorkerMsg::WatchStatus { message, ip } => {
                if !message.is_empty() {
                    st.status_message = message.clone();
                    if st.recovering {
                        st.recovery_message = message;
                    }
                }
                if let Some(ip_str) = ip.filter(|s| !s.is_empty()) {
                    st.current_ip = ip_str;
                }
            }
            worker::WorkerMsg::Pool { state, rotated } => {
                if rotated {
                    st.pool_busy = false;
                }
                match state {
                    Ok(pool) => {
                        st.pool = Some(pool);
                        st.pool_error = None;
                    }
                    Err(why) => st.pool_error = Some(why),
                }
            }
        }
    }

    if let Some((url, pass)) = host.sidecar_endpoint() {
        let _ = infinite_core::engine::set_sidecar(Some(url), pass);
    }

    if do_restart || host.infinite().pending_sidecar_restart {
        host.infinite_mut().pending_sidecar_restart = false;
        host.restart_sidecar();
    }

    if !host.is_headless() && host.infinite().booted {
        let waker = host.waker();
        if now - host.infinite().last_token_poll >= 3.0 {
            let tx = {
                let st = host.infinite_mut();
                st.last_token_poll = now;
                st.tx.clone()
            };
            worker::spawn_refresh_tokens(tx, waker.clone());
        }
        if !host.infinite().busy && now - host.infinite().last_ip_poll >= 20.0 {
            let tx = {
                let st = host.infinite_mut();
                st.last_ip_poll = now;
                st.tx.clone()
            };
            worker::spawn_check_ip(tx, waker.clone());
        }
        if pool_shown(host) && now - host.infinite().last_pool_poll >= 4.0 {
            let endpoint = host.sidecar_endpoint();
            let tx = {
                let st = host.infinite_mut();
                st.last_pool_poll = now;
                st.tx.clone()
            };
            if let Some((base, pass)) = endpoint {
                worker::spawn_refresh_pool(tx, waker, base, pass);
            }
        }
    }

    changed
}
