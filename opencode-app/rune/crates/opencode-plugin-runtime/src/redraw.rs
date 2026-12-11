
use rune_psychoscript::Script;

use crate::sources::Tier;

#[cfg(windows)]
const LIVE: &[&str] = &["context", "goal", "rune-ui", "sources", "ssh", "terminal", "updater", "wsl"];
#[cfg(target_os = "macos")]
const LIVE: &[&str] = &["context", "goal", "rune-ui", "terminal"];
#[cfg(not(any(windows, target_os = "macos")))]
const LIVE: &[&str] = &[];

pub fn explicit(tier: Tier, id: &str) -> bool {
    tier == Tier::Bundled && comparison(id).unwrap_or_else(|| LIVE.contains(&id))
}

#[cfg(debug_assertions)]
fn comparison(id: &str) -> Option<bool> {
    static MODE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    #[allow(clippy::disallowed_methods)]
    let mode = MODE.get_or_init(|| std::env::var("OPENCODE_PLUGIN_REDRAW").ok()).as_deref()?;
    if mode == "implicit" {
        return Some(false);
    }
    mode.strip_prefix("explicit:").and_then(|ids| ids.split(',').any(|n| n == id).then_some(true))
}

#[cfg(not(debug_assertions))]
fn comparison(_: &str) -> Option<bool> {
    None
}

pub fn surface_version(script: Option<&Script>, epoch: u64, owns_redraw: bool) -> (Option<u64>, u64, u64) {
    (
        script.and_then(Script::vm_id),
        epoch,
        if owns_redraw { 0 } else { script.map_or(0, Script::version) },
    )
}