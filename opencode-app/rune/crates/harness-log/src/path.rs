
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Recording {
    Off,
    On { log: Option<PathBuf> },
}

pub fn recording(env: Option<&OsStr>, anywhere: bool, root: Option<&Path>) -> Recording {
    let Some(env) = env else {
        return Recording::Off;
    };
    if anywhere {
        if env.is_empty() {
            return Recording::Off;
        }
        return Recording::On { log: Some(PathBuf::from(env)) };
    }
    let Some(root) = root else {
        return Recording::Off;
    };
    Recording::On { log: real_root(root).and_then(|root| safe_log(Path::new(env), &root)) }
}

pub fn real_root(root: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(Some(root).filter(|r| r.is_absolute())?).ok()
}

pub fn safe_log(log: &Path, root: &Path) -> Option<PathBuf> {
    let lexical = log.is_absolute() && !log.components().any(|c| c == Component::ParentDir);
    lexical.then(|| real_inside(log, root)).flatten().or_else(|| real_inside(&root.join("open-external.jsonl"), root))
}

fn real_inside(path: &Path, root: &Path) -> Option<PathBuf> {
    for part in path.ancestors() {
        if let Ok(real) = std::fs::canonicalize(part) {
            if !real.starts_with(root) {
                return None;
            }
            let rest = path.strip_prefix(part).ok()?;
            return Some(if rest.as_os_str().is_empty() { real } else { real.join(rest) });
        }
        if std::fs::symlink_metadata(part).is_ok() {
            return None;
        }
    }
    None
}