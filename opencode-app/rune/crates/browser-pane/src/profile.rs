
use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;
use rune::time::Instant;

use crate::installer::exe_tag;

pub const PROFILE_ENV: &str = "OPENCODE_BROWSER_PROFILE";

pub(crate) const UNLOCK_WAIT: Duration = Duration::from_secs(20);

pub fn shared_profile_dir() -> PathBuf {
    try_shared_profile_dir().unwrap_or_else(|| crate::installer::fallback_dir().join("browser-profile"))
}

pub fn try_shared_profile_dir() -> Option<PathBuf> {
    Some(crate::installer::engine_dirs()?.state().join("browser-profile"))
}

pub fn profile_dir_for(root: &Path, exe: &Path) -> PathBuf {
    root.join(format!("browser-profile-{}", exe_tag(exe)))
}

pub(crate) fn resolve(env: Option<OsString>, chosen: Option<&Path>, exe: &Path) -> Option<PathBuf> {
    if let Some(dir) = env.filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    if let Some(dir) = chosen {
        return Some(dir.to_owned());
    }
    Some(profile_dir_for(crate::installer::engine_dirs()?.state(), exe))
}

pub(crate) fn for_spawn(chosen: Option<&Path>) -> Option<PathBuf> {
    let exe = std::env::current_exe().unwrap_or_default();
    resolve(std::env::var_os(PROFILE_ENV), chosen, &exe)
}

pub(crate) fn wait_until_free(dir: &Path, timeout: Duration) -> bool {
    let start = Instant::now();
    loop {
        if is_free(dir) {
            return true;
        }
        if start.elapsed() >= timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub(crate) fn is_free(dir: &Path) -> bool {
    let Ok(file) = File::open(dir.join("engine.lock")) else {
        return true;
    };
    file.try_lock().is_ok()
}

pub(crate) fn try_lock_exclusive(dir: &Path) -> Option<File> {
    if !dir.is_dir() {
        return None;
    }
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("engine.lock"))
        .ok()?;
    file.try_lock().is_ok().then_some(file)
}