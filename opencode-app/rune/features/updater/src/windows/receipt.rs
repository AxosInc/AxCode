use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::super::engine::NAMESPACE;
use super::bundle::{self, BundleId};

const STAGE: &str = "rune.stagedBundle";
const INSTALL: &str = "rune.installedBundle";
const APPLY_FAILED: &str = "apply-failed.json";

#[derive(Serialize, Deserialize)]
pub(crate) struct Release {
    pub version: String,
    pub sha256: String,
    pub bundle: BundleId,
    #[serde(default)]
    pub dir: Option<String>,
}

impl Release {
    pub(super) fn staged_path(&self, root: &Path) -> PathBuf {
        let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let base = format!(".{name}.ready-{}", self.sha256);
        if let Some(dir) = self.dir.as_deref()
            && (dir == base || dir.starts_with(&format!("{base}-")))
            && !dir.contains(['/', '\\', '\0', ':'])
            && !dir.contains("..")
        {
            return root.parent().unwrap_or(root).join(dir);
        }
        super::beside(root, &format!("ready-{}", self.sha256))
    }
}

#[derive(Serialize, Deserialize)]
struct ApplyFailure {
    version: String,
    error: String,
}

pub(super) fn staged() -> Option<Release> {
    read(STAGE)
}

fn read(key: &str) -> Option<Release> {
    serde_json::from_value(opencode_platform::storage::read_json(NAMESPACE, key)?).ok()
}

pub(super) fn stage(path: &Path, version: &str, sha256: &str) -> Result<(), String> {
    let bundle = bundle::identify(path).map_err(|e| format!("could not identify staged bundle: {e}"))?;
    let dir = path.file_name().map(|n| n.to_string_lossy().into_owned());
    opencode_platform::storage::write_json(NAMESPACE, STAGE, &serde_json::json!(Release { version: version.into(), sha256: sha256.into(), bundle, dir }));
    Ok(())
}

pub(super) fn staged_dir_if_matches(root: &Path, version: &str, sha256: &str) -> Option<PathBuf> {
    let r = read(STAGE)?;
    if r.version != version || r.sha256 != sha256 {
        return None;
    }
    let path = r.staged_path(root);
    bundle::matches_id(&path, &r.bundle).then_some(path)
}

pub(super) fn at(root: &Path) -> Option<Release> {
    if let Some(mut r) = read(STAGE).filter(|r| bundle::matches_id(root, &r.bundle)) {
        r.bundle.file_id = bundle::current_file_id(root);
        opencode_platform::storage::write_json(NAMESPACE, INSTALL, &serde_json::json!(r));
        super::super::engine::record_installed(&r.version, &r.sha256);
        opencode_platform::storage::delete(NAMESPACE, STAGE);
        return Some(r);
    }
    read(INSTALL).filter(|r| bundle::matches_id(root, &r.bundle))
}

pub(crate) fn record_apply_failure(updates: &Path, version: &str, error: &str) {
    std::fs::create_dir_all(updates).ok();
    let payload = serde_json::to_vec(&ApplyFailure { version: version.into(), error: error.into() }).unwrap_or_default();
    std::fs::write(updates.join(APPLY_FAILED), payload).ok();
}

pub(crate) fn clear_apply_failure(updates: &Path) {
    std::fs::remove_file(updates.join(APPLY_FAILED)).ok();
}

pub(super) fn take_apply_failure(updates: &Path, running_version: &str, installed_version: Option<&str>) -> Option<String> {
    let path = updates.join(APPLY_FAILED);
    let raw = std::fs::read(&path).ok()?;
    std::fs::remove_file(&path).ok();
    let f: ApplyFailure = serde_json::from_slice(&raw).ok()?;
    if f.version == running_version || installed_version == Some(f.version.as_str()) {
        return None;
    }
    eprintln!("updater: previous helper couldn't install {}: {}", f.version, f.error);
    Some(opencode_i18n::t!("rune.updater.applyFailed", version = &f.version, why = crate::plain_error(&f.error)).to_string())
}