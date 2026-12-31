
use std::path::PathBuf;
use std::sync::OnceLock;

use rune::dirs::AppDirs;

use crate::App;

const APP_ID: &str = "ai.axcode.desktop";
const DEBUG_APP_ID: &str = "ai.axcode.desktop.debug";

pub(crate) fn app() -> Option<&'static AppDirs> {
    static DIRS: OnceLock<Option<AppDirs>> = OnceLock::new();
    DIRS.get_or_init(|| {
        let dirs = AppDirs::new(APP_ID)?;
        if dirs.is_rooted() {
            return Some(dirs);
        }
        AppDirs::new(if cfg!(debug_assertions) { DEBUG_APP_ID } else { release_id() })
    })
    .as_ref()
}

fn release_id() -> &'static str {
    static ID: OnceLock<String> = OnceLock::new();
    ID.get_or_init(pr_id)
}

fn pr_id() -> String {
    match option_env!("OPENCODE_RUNE_BUNDLE_ID").and_then(|id| id.strip_prefix("anomaly.opencode-rune.pr.")) {
        Some(n) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => format!("{APP_ID}.pr-{n}"),
        _ => match option_env!("OPENCODE_RUNE_BUILD_CHANNEL") {
            Some("beta") => format!("{APP_ID}.beta"),
            _ => APP_ID.to_owned(),
        },
    }
}

pub fn rooted() -> bool {
    app().is_some_and(AppDirs::is_rooted)
}

pub fn data() -> Option<PathBuf> {
    Some(app()?.data().to_owned())
}

pub fn config() -> Option<PathBuf> {
    Some(app()?.config().to_owned())
}

pub fn cache() -> Option<PathBuf> {
    Some(app()?.cache().to_owned())
}

pub fn logs() -> Option<PathBuf> {
    let app = app()?;
    Some(if cfg!(target_os = "macos") { app.sibling("opencode-rune").logs().to_owned() } else { app.logs().to_owned() })
}

pub fn motion_log() -> Option<PathBuf> {
    Some(logs()?.join("motion.jsonl"))
}

pub fn updates() -> Option<PathBuf> {
    let app = app()?;
    let bundle = match option_env!("OPENCODE_RUNE_BUILD_CHANNEL") {
        Some("beta") => "ai.axcode.desktop.beta".to_owned(),
        _ => "ai.axcode.desktop".to_owned(),
    };
    let cache = if cfg!(target_os = "macos") { app.sibling(&bundle).cache().to_owned() } else { app.cache().to_owned() };
    Some(cache.join("Updates"))
}

pub fn official() -> Vec<PathBuf> {
    let Some(app) = app() else { return Vec::new() };
    let mut ids = vec![app.id().to_owned()];
    for id in [
        "ai.axcode.desktop",
        "ai.axcode.desktop.beta",
        "ai.axcode.desktop.dev",
        "ai.opencode.desktop",
        "ai.opencode.desktop.beta",
        "ai.opencode.desktop.dev",
    ] {
        if !ids.iter().any(|known| known == id) {
            ids.push(id.to_owned());
        }
    }
    ids.iter().map(|n| app.sibling(n).config().to_owned()).collect()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn engine() -> Option<AppDirs> {
    Some(app()?.sibling("co.anomaly.opencode"))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn hex_support() -> Option<PathBuf> {
    Some(app()?.sibling("hex").data().to_owned())
}

pub fn downloads() -> Option<PathBuf> {
    let app = app()?;
    #[cfg(target_os = "windows")]
    if !app.is_rooted()
        && let Some(dir) = win_install::downloads()
    {
        return Some(dir);
    }
    Some(app.downloads()?.to_owned())
}

pub fn home() -> String {
    app().and_then(AppDirs::home).map(|h| h.to_string_lossy().into_owned()).unwrap_or_default()
}

impl App {
    pub(crate) fn tilde(&self, server: &opencode_kit::servers::ServerKey, dir: &str) -> String {
        if server.is_sidecar() {
            return opencode_kit::path::tilde(dir, &self.home);
        }
        crate::servers::health::home(server).map_or_else(|| dir.to_owned(), |home| opencode_kit::path::tilde(dir, &home))
    }
}