
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::machine::Target;

pub trait Platform: Send + Sync + 'static {
    fn version(&self) -> &str;

    fn check(&self) -> Result<Option<Target>, String>;

    fn stage(&self, progress: &dyn Fn(u64, u64)) -> Result<(), String>;

    fn install(&self) -> Result<(), String>;

    fn relaunches(&self) -> bool {
        false
    }

    fn installs_on_quit(&self) -> bool {
        false
    }

    fn install_on_quit(&self) {}

    fn auto_install(&self) -> bool {
        false
    }

    fn external(&self) -> bool {
        false
    }

    fn external_install(&self, _url: &str) -> Result<(), String> {
        Err("External installer is unavailable".into())
    }

    fn fallback_download_url(&self) -> Option<String> {
        None
    }

    fn take_last_error(&self) -> Option<String> {
        None
    }
}

pub fn make(exe: &Path, version: &str, build_channel: &str, updates: PathBuf) -> Option<Arc<dyn Platform>> {
    #[cfg(target_os = "macos")]
    {
        let _ = (version, build_channel);
        super::mac::platform(exe, updates).map(|p| Arc::new(p) as Arc<dyn Platform>)
    }
    #[cfg(windows)]
    {
        super::windows::platform(exe, version, build_channel, updates).map(|p| Arc::new(p) as Arc<dyn Platform>)
    }
    #[cfg(target_os = "linux")]
    {
        super::linux::platform(exe, version, build_channel, updates).map(|p| Arc::new(p) as Arc<dyn Platform>)
    }
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    {
        let _ = (exe, version, build_channel, updates);
        None
    }
}