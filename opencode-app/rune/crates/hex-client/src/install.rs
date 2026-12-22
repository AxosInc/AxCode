
use std::path::{Path, PathBuf};

pub const DOWNLOAD: &str = "https://anoma.ly/hex/";

pub const MIC_WITHOUT_HEX: bool = cfg!(windows);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Missing,
    Stopped,
    Running,
}

pub fn presence(file: &Path, support: &Path) -> Presence {
    if file.exists() {
        return Presence::Running;
    }
    if app(support).is_some() { Presence::Stopped } else { Presence::Missing }
}

#[cfg(windows)]
pub fn app(support: &Path) -> Option<PathBuf> {
    let version = std::fs::read_to_string(support.join("current-version")).ok()?;
    let exe = support.join("versions").join(version.trim()).join("hex.exe");
    exe.is_file().then_some(exe)
}

#[cfg(not(windows))]
pub fn app(_support: &Path) -> Option<PathBuf> {
    None
}

#[cfg(windows)]
pub fn launch(support: &Path, show: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    if recorded_launch(show) {
        return Ok(());
    }
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    let exe = app(support).ok_or("Hex isn't installed")?;
    let mut cmd = std::process::Command::new(&exe);
    cmd.arg("app");
    if !show {
        cmd.arg("--hidden");
    }
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    let null = std::process::Stdio::null;
    cmd.stdin(null()).stdout(null()).stderr(null());
    cmd.creation_flags(DETACHED_PROCESS).spawn().map(drop).map_err(|e| format!("Couldn't open Hex: {e}"))
}

#[cfg(target_os = "macos")]
pub fn launch(_support: &Path, show: bool) -> Result<(), String> {
    if recorded_launch(show) {
        return Ok(());
    }
    let mut cmd = std::process::Command::new("open");
    if !show {
        cmd.arg("-g");
    }
    cmd.args(["-a", "Hex"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().map(drop).map_err(|e| format!("Couldn't open Hex: {e}"))
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn launch(_support: &Path, show: bool) -> Result<(), String> {
    if recorded_launch(show) {
        return Ok(());
    }
    std::process::Command::new("hex").arg("start").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().map(drop).map_err(|e| format!("Couldn't open Hex: {e}"))
}

fn recorded_launch(show: bool) -> bool {
    harness_log::record("launchApp", &[("app", "hex"), ("show", if show { "true" } else { "false" })])
}

#[cfg(windows)]
pub fn open_mic_settings() {
    if harness_log::record("openSettings", &[("url", "ms-settings:privacy-microphone")]) {
        return;
    }
    std::process::Command::new("explorer.exe").arg("ms-settings:privacy-microphone").spawn().ok();
}

#[cfg(target_os = "macos")]
pub fn open_mic_settings() {
    const PAGE: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone";
    if harness_log::record("openSettings", &[("url", PAGE)]) {
        return;
    }
    std::process::Command::new("open").arg(PAGE).spawn().ok();
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn open_mic_settings() {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    Install,
    OpenHex,
    MicSettings,
}

impl Fix {
    pub fn label(self) -> &'static str {
        match self {
            Fix::Install => "Get Hex",
            Fix::OpenHex => "Open Hex",
            Fix::MicSettings => "Microphone settings",
        }
    }
}