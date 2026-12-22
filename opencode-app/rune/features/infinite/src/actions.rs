use rune::{TextEdit};

use crate::{InfiniteHost};
use crate::worker;
use crate::pool_actions::{options_snapshot, saved_options};

#[cfg(not(target_arch = "wasm32"))]
pub fn toggle_fast_rotate(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    st.busy = true;
    st.fast_rotate = !st.fast_rotate;
    let mut snap = saved_options();
    snap.fast = st.fast_rotate;
    worker::spawn_save_options(st.tx.clone(), waker, snap);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn set_warp_engine(host: &mut dyn InfiniteHost, engine: &str) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    st.busy = true;
    st.warp_engine = engine.to_string();
    st.warp_note = Some(match engine {
        "builtin" => "Built-in tunnel selected. Pick WARP in the bottom bar to use it.".into(),
        "client" => "Cloudflare app selected. It is used when installed; otherwise the built-in tunnel is used.".into(),
        _ => "Saved. The app is used when it is installed, the tunnel otherwise.".into(),
    });
    let mut snap = saved_options();
    snap.warp_engine = st.warp_engine.clone();
    worker::spawn_save_options(st.tx.clone(), waker, snap);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_proxies_section(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    st.busy = true;
    let count = st.proxy_input.text.lines().filter(|l| !l.trim().is_empty()).count();
    st.proxy_note = Some((
        true,
        if count == 0 {
            "Saved. Proxy uses the free list.".into()
        } else {
            format!("Saved {count} {}. Used when you pick Proxy.", if count == 1 { "proxy" } else { "proxies" })
        },
    ));
    let snap = options_snapshot(st);
    worker::spawn_save_and_reapply(st.tx.clone(), waker, snap, Some("PROXY"));
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_rotate_url_section(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    st.busy = true;
    let trimmed = st.rotate_url_input.text.trim().to_string();
    st.rotate_url_input = TextEdit::new(&trimmed);
    st.rotate_url_note = Some(if trimmed.is_empty() { "Cleared.".into() } else { "Saved.".into() });
    let snap = options_snapshot(st);
    worker::spawn_save_options(st.tx.clone(), waker, snap);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_socks_section(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    st.busy = true;
    let count = st.socks_input.text.lines().filter(|l| !l.trim().is_empty()).count();
    st.socks_note = Some(if count == 0 {
        "Cleared.".into()
    } else {
        format!("Saved {count} {}. Used when you pick SOCKS5.", if count == 1 { "server" } else { "servers" })
    });
    let snap = options_snapshot(st);
    worker::spawn_save_and_reapply(st.tx.clone(), waker, snap, Some("SOCKS"));
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_vpn_section(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    st.busy = true;
    st.vpn_note = Some("Saved.".into());
    let snap = options_snapshot(st);
    worker::spawn_save_options(st.tx.clone(), waker, snap);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_text_options(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    st.busy = true;
    let snap = options_snapshot(st);
    worker::spawn_save_options(st.tx.clone(), waker, snap);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn clear_burned_now(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    st.busy = true;
    worker::spawn_clear_burned(st.tx.clone(), waker);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn ensure_providers_now(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    st.busy = true;
    worker::spawn_ensure_providers(st.tx.clone(), waker);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn refresh_tokens_now(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let tx = host.infinite().tx.clone();
    worker::spawn_refresh_tokens(tx, waker);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn start_recovering(host: &mut dyn InfiniteHost, message: &str) {
    let st = host.infinite_mut();
    st.recovering = true;
    st.recovery_message = message.to_string();
}

#[cfg(not(target_arch = "wasm32"))]
pub fn finish_recovering(host: &mut dyn InfiniteHost) {
    host.infinite_mut().recovering = false;
}

#[cfg(not(target_arch = "wasm32"))]
pub fn toggle_win_dictation(host: &mut dyn InfiniteHost) {
    let st = host.infinite_mut();
    st.win_dictation = !st.win_dictation;
    st.look.win_dictation = st.win_dictation;
    worker::save_look(&st.look);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn dictate_now(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite();
    worker::spawn_dictate(st.tx.clone(), waker);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn fetch_proxy_url(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    let val = st.proxy_url_input.text.trim().to_string();
    if val.is_empty() || st.busy {
        return;
    }
    let looks_like_host_port = val
        .rsplit_once(':')
        .is_some_and(|(_, port)| {
            let clean = port.trim_end_matches('/');
            !clean.is_empty() && clean.len() <= 5 && clean.bytes().all(|b| b.is_ascii_digit())
        });
    if looks_like_host_port {
        let cur = st.proxy_input.text.trim();
        let next = if cur.is_empty() {
            val
        } else {
            format!("{cur}\n{val}")
        };
        st.proxy_input = TextEdit::new(&next);
        st.proxy_url_input = TextEdit::new("");
        st.status_ok = Some(true);
        st.status_message = "Proxy added to the list. Press Save to use it.".into();
        return;
    }
    st.busy = true;
    st.status_ok = Some(true);
    st.status_message = "Downloading the proxy listÃ¢â‚¬Â¦".into();
    worker::spawn_fetch_proxy_list(st.tx.clone(), waker, val);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_proxy_file(host: &mut dyn InfiniteHost, path: &std::path::Path) {
    let st = host.infinite_mut();
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                let cur = st.proxy_input.text.trim();
                let next = if cur.is_empty() {
                    trimmed.to_string()
                } else {
                    format!("{cur}\n{trimmed}")
                };
                st.proxy_input = TextEdit::new(&next);
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
            st.status_ok = Some(true);
            st.status_message = format!("Loaded {name}. Press Save to use it.");
        }
        Err(e) => {
            st.status_ok = Some(false);
            st.status_message = format!("Failed reading file: {e}");
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn use_free_proxy_list(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    st.busy = true;
    st.status_ok = Some(true);
    st.status_message = "Clearing custom listÃ¢â‚¬Â¦".into();
    worker::spawn_use_free_list(st.tx.clone(), waker);
}


#[cfg(not(target_arch = "wasm32"))]
pub fn providers_login_deepai(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.providers_busy {
        return;
    }
    st.providers_busy = true;
    st.providers_note = Some((true, "Opening the DeepAI sign-in page in your browserÃ¢â‚¬Â¦".into()));
    worker::spawn_providers_login(st.tx.clone(), waker);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn providers_save_now(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.providers_busy {
        return;
    }
    st.providers_busy = true;
    st.providers_note = Some((true, "Saving and reading the OmniRoute model listÃ¢â‚¬Â¦".into()));
    let deepai_key = st.deepai_key_input.text.clone();
    let omni_url = st.omniroute_url_input.text.clone();
    let omni_key = st.omniroute_key_input.text.clone();
    worker::spawn_providers_save(st.tx.clone(), waker, deepai_key, omni_url, omni_key);
}
