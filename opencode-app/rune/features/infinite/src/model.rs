use rune::{Color};

pub const MODES: &[(&str, &str, &str)] = &[
    ("AUTO", "Auto", "Tries WARP, Psiphon and Lantern in that order and uses the first that works. When a route runs out of clean IPs, moves to the next one."),
    ("WARP", "WARP", "Cloudflare WARP tunnel, built into OpenCode."),
    ("TOR", "Tor", "Tor network. Changes exit node on rotation."),
    ("PROXY", "Proxy", "Your proxy list, or the free list when empty."),
    ("SOCKS", "SOCKS5", "Your SOCKS5 servers through a local bridge."),
    ("MULLVAD", "Mullvad", "Mullvad app server switcher."),
    ("WINDSCRIBE", "Windscribe", "Windscribe app server switcher."),
    ("PSIPHON", "Psiphon", "Psiphon network. Changes exit country on rotation."),
    ("LANTERN", "Lantern", "Lantern network. Changes server on rotation."),
    ("URNETWORK", "URnetwork", "URnetwork. Residential exits. Free account created on first use."),
    ("NONE", "None", "Direct connection, no proxy."),
];

pub fn mode_label(mode: &str) -> &str {
    match mode {
        "AUTO" => "Auto",
        "WARP" => "WARP",
        "TOR" => "Tor",
        "PROXY" => "Proxy",
        "SOCKS" => "SOCKS5",
        "MULLVAD" => "Mullvad",
        "WINDSCRIBE" => "Windscribe",
        "PSIPHON" => "Psiphon",
        "LANTERN" => "Lantern",
        "URNETWORK" => "URnetwork",
        "NONE" => "None",
        other => other,
    }
}

pub fn format_exact(value: u64) -> String {
    let s = value.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub fn format_compact(value: u64) -> String {
    if value >= 1_000_000_000 {
        format!("{:.1}b", value as f64 / 1_000_000_000.0)
    } else if value >= 1_000_000 {
        format!("{:.1}m", value as f64 / 1_000_000.0)
    } else if value >= 1_000 {
        format!("{:.1}k", value as f64 / 1_000.0)
    } else {
        value.to_string()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialogKind {
    #[default]
    Closed,
    Status,
    SettingsBasic,
    SettingsAdvanced,
    #[allow(dead_code)]
    Providers,
    Personalization,
}

pub fn parse_hex_color(raw: &str) -> Option<Color> {
    let hex = raw.trim().strip_prefix('#').unwrap_or(raw.trim());
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let to_lin = |byte: u8| -> f32 {
        let s = f32::from(byte) / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Color { r: to_lin(r), g: to_lin(g), b: to_lin(b), a: 1.0 })
}
