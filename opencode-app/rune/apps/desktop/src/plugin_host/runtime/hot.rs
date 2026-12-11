
pub use opencode_plugin_runtime::hot::{Prepared, Watcher, prepare};

use std::path::PathBuf;

pub fn spawn(dirs: Vec<(usize, PathBuf)>, waker: Option<rune::Waker>) -> Option<Watcher> {
    Watcher::spawn(dirs, waker)
}