use serde_json::Value;
use super::RouteDiagnostic;

pub(crate) async fn collect_diagnostics(opts: &Value) -> Vec<RouteDiagnostic> {
    let custom = opts["custom"].as_str().unwrap_or("").trim();
    let socks = opts["socks"].as_str().unwrap_or("").trim();
    let mullvad_ok = infinite_core::vpn_clients::installed("MULLVAD".into())
        .await
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let windscribe_ok = infinite_core::vpn_clients::installed("WINDSCRIBE".into())
        .await
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let psiphon_ok = infinite_core::engine::psiphon_installed();
    let lantern_ok = infinite_core::engine::lantern_installed();

    vec![
        RouteDiagnostic {
            id: "WARP".into(),
            label: "WARP".into(),
            detail: "Cloudflare WARP tunnel, built into OpenCode.".into(),
            ready: true,
            advanced: false,
        },
        RouteDiagnostic {
            id: "TOR".into(),
            label: "Tor".into(),
            detail: "Tor network. Changes exit node on rotation.".into(),
            ready: true,
            advanced: false,
        },
        RouteDiagnostic {
            id: "PROXY".into(),
            label: "Proxy".into(),
            detail: if custom.is_empty() {
                "Free proxy list (custom list empty).".into()
            } else {
                "Using your custom HTTP/HTTPS proxy list.".into()
            },
            ready: true,
            advanced: true,
        },
        RouteDiagnostic {
            id: "SOCKS".into(),
            label: "SOCKS5".into(),
            detail: if socks.is_empty() {
                "Needs a SOCKS5 list in Settings -> Advanced.".into()
            } else {
                "SOCKS5 list configured.".into()
            },
            ready: !socks.is_empty(),
            advanced: true,
        },
        RouteDiagnostic {
            id: "MULLVAD".into(),
            label: "Mullvad".into(),
            detail: if mullvad_ok {
                "Mullvad CLI detected.".into()
            } else {
                "Mullvad app not detected.".into()
            },
            ready: mullvad_ok,
            advanced: true,
        },
        RouteDiagnostic {
            id: "WINDSCRIBE".into(),
            label: "Windscribe".into(),
            detail: if windscribe_ok {
                "Windscribe CLI detected.".into()
            } else {
                "Windscribe app not detected.".into()
            },
            ready: windscribe_ok,
            advanced: true,
        },
        RouteDiagnostic {
            id: "PSIPHON".into(),
            label: "Psiphon".into(),
            detail: if psiphon_ok {
                "Psiphon tunnel core detected.".into()
            } else {
                "Psiphon tunnel core not found beside the app.".into()
            },
            ready: psiphon_ok,
            advanced: false,
        },
        RouteDiagnostic {
            id: "LANTERN".into(),
            label: "Lantern".into(),
            detail: if lantern_ok {
                "Lantern engine detected.".into()
            } else {
                "Lantern engine not found beside the app.".into()
            },
            ready: lantern_ok,
            advanced: false,
        },
        RouteDiagnostic {
            id: "URNETWORK".into(),
            label: "URnetwork".into(),
            detail: "Residential exits. Account created on first use.".into(),
            ready: true,
            advanced: false,
        },
        RouteDiagnostic {
            id: "NONE".into(),
            label: "None (Direct)".into(),
            detail: "Direct internet connection without proxy.".into(),
            ready: true,
            advanced: false,
        },
    ]
}
