
mod path;

use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::json;

use path::{real_root, safe_log};
pub use path::{Recording, recording};

enum Target {
    Anywhere(PathBuf),
    Rooted { env: OsString, root: Option<PathBuf> },
}

static TARGET: OnceLock<Target> = OnceLock::new();
static SAID_NO_LOG: AtomicBool = AtomicBool::new(false);

pub fn configure(anywhere: bool, root: Option<&Path>) {
    let Some(env) = std::env::var_os("HARNESS_OPEN_EXTERNAL_LOG") else {
        return;
    };
    let Recording::On { log } = recording(Some(&env), anywhere, root) else {
        return;
    };
    if log.is_none() {
        say_no_log();
    }
    let target = if anywhere { Target::Anywhere(PathBuf::from(env)) } else { Target::Rooted { env, root: root.and_then(real_root) } };
    drop(TARGET.set(target));
}

pub fn record(kind: &str, fields: &[(&str, &str)]) -> bool {
    let Some(target) = TARGET.get() else {
        return false;
    };
    let log = match target {
        Target::Anywhere(log) => Some(log.clone()),
        Target::Rooted { env, root } => root.as_deref().and_then(|root| safe_log(Path::new(env), root)),
    };
    let Some(log) = log else {
        say_no_log();
        return true;
    };
    if let Some(parent) = log.parent() {
        drop(std::fs::create_dir_all(parent));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log) {
        let mut entry = json!({ "pid": std::process::id(), "kind": kind });
        for (k, v) in fields {
            entry[*k] = json!(v);
        }
        drop(f.write_all(format!("{entry}\n").as_bytes()));
    }
    true
}

#[allow(clippy::disallowed_methods)]
pub fn open_url(tx: &mut rune::Tx, url: &str) -> bool {
    record("openExternal", &[("url", url)]) || tx.open_url(url).is_ok()
}

#[allow(clippy::disallowed_methods)]
pub fn reveal(path: &str) -> Result<browser_policy::VerifiedLocalPath, browser_policy::LocalPathError> {
    let verified = browser_policy::verify_local_path(path)?;
    if record("reveal", &[("path", &verified.path)]) {
        return Ok(verified);
    }
    browser_policy::reveal_in_file_manager(&verified.path)
}

fn say_no_log() {
    if !SAID_NO_LOG.swap(true, Ordering::Relaxed) {
        eprintln!("harness open log: recording is on but has no safe log path inside the run's root; external opens are dropped");
    }
}