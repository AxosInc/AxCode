
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformPaths {
    pub data_dir: Option<PathBuf>,
    pub config_dir: Option<PathBuf>,
    pub cache_dir: Option<PathBuf>,
    pub logs_dir: Option<PathBuf>,
    pub updates_dir: Option<PathBuf>,
    pub downloads_dir: Option<PathBuf>,
    pub home_dir: Option<PathBuf>,
}

impl PlatformPaths {
    pub fn new(data_dir: Option<PathBuf>, cache_dir: Option<PathBuf>, updates_dir: Option<PathBuf>) -> Self {
        Self {
            data_dir,
            config_dir: None,
            cache_dir,
            logs_dir: None,
            updates_dir,
            downloads_dir: None,
            home_dir: None,
        }
    }

    pub fn with_config_dir(mut self, dir: Option<PathBuf>) -> Self {
        self.config_dir = dir;
        self
    }

    pub fn with_logs_dir(mut self, dir: Option<PathBuf>) -> Self {
        self.logs_dir = dir;
        self
    }

    pub fn with_downloads_dir(mut self, dir: Option<PathBuf>) -> Self {
        self.downloads_dir = dir;
        self
    }

    pub fn with_home_dir(mut self, dir: Option<PathBuf>) -> Self {
        self.home_dir = dir;
        self
    }

    pub fn motion_log(&self) -> Option<PathBuf> {
        Some(self.logs_dir.as_ref()?.join("motion.jsonl"))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformInfo {
    pub paths: PlatformPaths,
    pub is_headless: bool,
    pub is_rooted: bool,
    pub is_wasm: bool,
}

impl PlatformInfo {
    pub fn new(paths: PlatformPaths, is_headless: bool) -> Self {
        Self {
            paths,
            is_headless,
            is_rooted: false,
            is_wasm: cfg!(target_arch = "wasm32"),
        }
    }

    pub const fn with_rooted(mut self, is_rooted: bool) -> Self {
        self.is_rooted = is_rooted;
        self
    }

    pub fn data_dir(&self) -> Option<&Path> {
        self.paths.data_dir.as_deref()
    }

    pub fn config_dir(&self) -> Option<&Path> {
        self.paths.config_dir.as_deref()
    }

    pub fn cache_dir(&self) -> Option<&Path> {
        self.paths.cache_dir.as_deref()
    }

    pub fn logs_dir(&self) -> Option<&Path> {
        self.paths.logs_dir.as_deref()
    }

    pub fn updates_dir(&self) -> Option<&Path> {
        self.paths.updates_dir.as_deref()
    }

    pub fn downloads_dir(&self) -> Option<&Path> {
        self.paths.downloads_dir.as_deref()
    }

    pub fn home_dir(&self) -> Option<&Path> {
        self.paths.home_dir.as_deref()
    }
}