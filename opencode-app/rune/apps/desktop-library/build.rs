
include!("../desktop/delay_loaded.rs");

fn main() {
    let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../desktop/assets/icon.ico");
    println!("cargo:rerun-if-changed={}", assets.display());
    if std::env::var_os("CARGO_CFG_TARGET_OS").is_none_or(|os| os != "windows") {
        return;
    }
    for dll in DELAY_LOADED {
        println!("cargo:rustc-link-arg-cdylib=/DELAYLOAD:{dll}");
    }
    println!("cargo:rustc-link-arg-cdylib=delayimp.lib");
    for name in ["OPENCODE_RUNE_BUILD_CHANNEL", "OPENCODE_RUNE_WINDOW_TITLE", "OPENCODE_RUNE_VERSION"] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    #[allow(clippy::disallowed_methods)]
    let env = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let title = env("OPENCODE_RUNE_WINDOW_TITLE").unwrap_or_else(|| win_install::default_name(env("OPENCODE_RUNE_BUILD_CHANNEL").as_deref()).into());
    let version = env("OPENCODE_RUNE_VERSION").or_else(|| env("CARGO_PKG_VERSION")).unwrap_or_default();
    let icon = std::path::PathBuf::from(env("CARGO_MANIFEST_DIR").unwrap_or_default()).join("../desktop/assets/icon.ico");
    if let Err(e) = win_install::resources::embed_library(&icon, "opencode-desktop.dll", &version, &title, &title) {
        panic!("{e}");
    }
}