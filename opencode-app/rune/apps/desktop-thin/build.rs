
const THIN_VERSION: &str = "1.0.0";

fn main() {
    let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../desktop/assets/icon.ico");
    println!("cargo:rerun-if-changed={}", assets.display());
    for name in ["OPENCODE_RUNE_BUILD_CHANNEL", "OPENCODE_RUNE_WINDOW_TITLE"] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    #[allow(clippy::disallowed_methods)]
    let env = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    if env("CARGO_CFG_TARGET_OS").as_deref() != Some("windows") {
        return;
    }
    if env("OPENCODE_RUNE_BUILD_CHANNEL").is_some_and(|c| c != "local") || env("PROFILE").as_deref() == Some("release") {
        println!("cargo:rustc-link-arg-bin=opencode-desktop-thin=/SUBSYSTEM:WINDOWS");
        println!("cargo:rustc-link-arg-bin=opencode-desktop-thin=/ENTRY:mainCRTStartup");
    }
    if env("CARGO_CFG_TARGET_ENV").as_deref() == Some("msvc") {
        println!("cargo:rustc-link-arg-bin=opencode-desktop-thin=/STACK:8388608");
        println!("cargo:rustc-link-arg-bin=opencode-desktop-thin=/Brepro");
    }
    let title = env("OPENCODE_RUNE_WINDOW_TITLE").unwrap_or_else(|| win_install::default_name(env("OPENCODE_RUNE_BUILD_CHANNEL").as_deref()).into());
    let dir = std::path::PathBuf::from(env("CARGO_MANIFEST_DIR").unwrap_or_default());
    let (icon, manifest) = (dir.join("../desktop/assets/icon.ico"), dir.join("../desktop/assets/windows/app.manifest"));
    let resources = win_install::resources::Resources::new(&icon, &manifest, win_install::EXE, THIN_VERSION).names(&title, &title);
    if let Err(e) = win_install::resources::embed(&resources) {
        panic!("{e}");
    }
}