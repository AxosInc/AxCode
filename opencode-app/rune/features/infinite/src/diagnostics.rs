
use crate::{InfiniteHost, InfiniteState};
use crate::worker;
use crate::pool_actions::saved_options;

#[cfg(not(target_arch = "wasm32"))]
pub fn diagnostics_text(st: &InfiniteState) -> String {
    let mut out = String::new();
    out.push_str("OpenCode Infinite diagnostics\n");
    out.push_str(&format!("mode: {} (selected: {})\n", st.mode, st.selected));
    out.push_str(&format!(
        "auto-rotate: {}  fast: {}  warp engine: {}  used IPs: {}\n",
        st.auto_rotate, st.fast_rotate, st.warp_engine, st.burned_count
    ));
    out.push_str("\nroutes:\n");
    for r in &st.routes {
        out.push_str(&format!(
            "- {}: {}{} - {}\n",
            r.label,
            if r.ready { "ready" } else { "not ready" },
            if r.advanced { " (advanced)" } else { "" },
            redact(&r.detail)
        ));
    }
    if !st.status_message.is_empty() {
        out.push_str(&format!("\nlast: {}\n", redact(&st.status_message)));
    }
    if let Ok(serde_json::Value::String(logs)) = infinite_core::engine::diagnostics_logs() {
        out.push_str(&format!("\n{}\n", redact(&logs)));
    }
    out
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn redact(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("//") {
        out.push_str(&rest[..i + 2]);
        rest = &rest[i + 2..];
        let end = rest.find(|c: char| c == '/' || c == '@' || c.is_whitespace());
        if let Some(e) = end.filter(|&e| e > 0 && rest[e..].starts_with('@')) {
            out.push_str("***");
            rest = &rest[e..];
        }
    }
    out.push_str(rest);
    out
}
pub fn toggle_auto_rotate(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    st.busy = true;
    st.auto_rotate = !st.auto_rotate;
    let mut snap = saved_options();
    snap.auto = st.auto_rotate;
    worker::spawn_save_options(st.tx.clone(), waker, snap);
}

pub fn toggle_auto_jb(host: &mut dyn InfiniteHost) {
    let st = host.infinite_mut();
    st.auto_jb = !st.auto_jb;
}
