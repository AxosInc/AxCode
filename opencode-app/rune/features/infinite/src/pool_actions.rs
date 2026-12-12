use serde_json::Value;

use crate::{DialogKind, InfiniteHost, InfiniteState};
use crate::worker;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn pool_shown(host: &dyn InfiniteHost) -> bool {
    let st = host.infinite();
    st.warp_engine == "builtin"
        && st.mode == "WARP"
        && matches!(st.dialog, DialogKind::Status | DialogKind::SettingsBasic | DialogKind::SettingsAdvanced)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn rotate_pool(host: &mut dyn InfiniteHost, request: Value) {
    let Some((base, pass)) = host.sidecar_endpoint() else { return };
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.pool_busy {
        return;
    }
    st.pool_busy = true;
    st.pool_error = None;
    worker::spawn_rotate_pool(st.tx.clone(), waker, base, pass, request);
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn options_snapshot(st: &InfiniteState) -> worker::SaveOptionsInput {
    let attempts = st
        .attempts_input
        .text
        .trim()
        .parse::<i64>()
        .unwrap_or(20)
        .clamp(15, 50);
    worker::SaveOptionsInput {
        auto: st.auto_rotate,
        fast: st.fast_rotate,
        attempts,
        country: st.country_input.text.clone(),
        custom: st.proxy_input.text.clone(),
        rotate_url: st.rotate_url_input.text.clone(),
        socks: st.socks_input.text.clone(),
        vpn_locations: st.vpn_locations_input.text.clone(),
        warp_engine: st.warp_engine.clone(),
        toggle: false,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn saved_options() -> worker::SaveOptionsInput {
    let o = infinite_core::engine::get_options().unwrap_or(Value::Null);
    let text = |key: &str| o[key].as_str().unwrap_or("").to_string();
    worker::SaveOptionsInput {
        auto: o["auto"].as_bool().unwrap_or(true),
        fast: o["fast"].as_bool().unwrap_or(false),
        attempts: o["attempts"].as_i64().unwrap_or(20),
        country: text("country"),
        custom: text("custom"),
        rotate_url: text("rotateUrl"),
        socks: text("socks"),
        vpn_locations: text("vpnLocations"),
        warp_engine: o["warpEngine"].as_str().unwrap_or("auto").to_string(),
        toggle: true,
    }
}
