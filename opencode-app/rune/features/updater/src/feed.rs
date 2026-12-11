
use std::time::Duration;

#[cfg_attr(not(any(target_os = "macos", target_os = "linux", windows)), allow(unused_imports))]
pub use super::protocol::DEFAULT_SERVICE_URL;

#[cfg_attr(not(windows), allow(dead_code))]
pub const WINDOWS_SERVICE_URL: &str = DEFAULT_SERVICE_URL;

pub const INITIAL_DELAY: Duration = Duration::from_secs(10);
pub const INTERVAL: Duration = Duration::from_secs(600);

#[cfg_attr(not(any(target_os = "macos", target_os = "linux", windows)), allow(dead_code))]
pub fn target_name() -> &'static str {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        super::protocol::TARGET_MACOS_ARM64
    } else if cfg!(target_os = "macos") {
        "macos-x64"
    } else if cfg!(all(windows, target_arch = "aarch64")) {
        "windows-arm64"
    } else if cfg!(windows) {
        "windows-x64"
    } else if cfg!(target_arch = "aarch64") {
        "linux-arm64"
    } else {
        "linux-x64"
    }
}

pub fn preferred_targets() -> &'static [&'static str] {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        &["macos-arm64-zst", super::protocol::TARGET_MACOS_ARM64]
    } else if cfg!(target_os = "macos") {
        &["macos-x64-zst", "macos-x64"]
    } else if cfg!(all(windows, target_arch = "aarch64")) {
        &["windows-arm64-zst", "windows-arm64"]
    } else if cfg!(windows) {
        &["windows-x64-zst", "windows-x64"]
    } else if cfg!(target_arch = "aarch64") {
        &["linux-arm64"]
    } else {
        &["linux-x64"]
    }
}

pub const CHANNEL: &str = "latest";

pub fn feed_channel() -> String {
    CHANNEL.to_owned()
}

pub fn initial_delay() -> Duration {
    env("OPENCODE_RUNE_UPDATE_INITIAL_DELAY_MS").and_then(|v| v.parse::<u64>().ok()).map_or(INITIAL_DELAY, Duration::from_millis)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn debug_feed() -> Option<String> {
    if cfg!(debug_assertions) { env("OPENCODE_RUNE_UPDATE_FEED") } else { None }
}

#[cfg_attr(not(any(target_os = "macos", target_os = "linux")), allow(dead_code))]
pub fn debug_release_url() -> Option<String> {
    if cfg!(debug_assertions) {
        env("OPENCODE_RUNE_UPDATE_FEED").or_else(|| env("OPENCODE_RUNE_RELEASE_URL"))
    } else {
        None
    }
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn debug_skip_gatekeeper() -> bool {
    cfg!(debug_assertions) && env("OPENCODE_RUNE_SKIP_GATEKEEPER").as_deref() == Some("1")
}

pub fn harness_opt_in() -> bool {
    let update_feed = env("OPENCODE_RUNE_UPDATE_FEED");
    let release_url = env("OPENCODE_RUNE_RELEASE_URL");
    let allow = env("OPENCODE_RUNE_ALLOW_HARNESS_UPDATES");
    super::policy::opt_in_active(
        cfg!(debug_assertions),
        cfg!(any(target_os = "macos", target_os = "linux")),
        update_feed.as_deref(),
        release_url.as_deref(),
        allow.as_deref(),
    )
}

#[allow(clippy::disallowed_methods)]
pub fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

pub fn loopback(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return false;
    }
    let host = if let Some(after) = authority.strip_prefix('[') {
        let Some((h, tail)) = after.split_once(']') else {
            return false;
        };
        if !tail.is_empty() && !tail.starts_with(':') {
            return false;
        }
        h
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

pub fn allowed_update_url(url: &str) -> bool {
    url.starts_with("https://") || (cfg!(debug_assertions) && loopback(url))
}

pub fn requires_https(url: &str) -> bool {
    !(cfg!(debug_assertions) && loopback(url))
}