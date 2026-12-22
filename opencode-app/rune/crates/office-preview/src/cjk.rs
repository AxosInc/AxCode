
use std::path::{Path, PathBuf};

use office_protocol::cjk::{BASE_URL, FILES};
use sha2::{Digest, Sha256};

pub use office_protocol::cjk::VERSION;

pub fn dir(fonts: &Path) -> PathBuf {
    fonts.join("cjk").join(VERSION)
}

pub fn installed(fonts: &Path) -> bool {
    let dir = dir(fonts);
    FILES.iter().all(|(name, size, _)| std::fs::metadata(dir.join(name)).is_ok_and(|m| m.len() == *size))
}

pub fn install(fonts: &Path, fetch: &dyn Fn(&str) -> Result<Vec<u8>, String>) -> Result<PathBuf, String> {
    let dir = dir(fonts);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (name, size, sha) in FILES {
        let path = dir.join(name);
        if std::fs::metadata(&path).is_ok_and(|m| m.len() == *size) {
            continue;
        }
        let bytes = fetch(&format!("{BASE_URL}/{name}"))?;
        let digest: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if bytes.len() as u64 != *size || digest != *sha {
            return Err(format!("{name} does not match the pinned font pack"));
        }
        let partial = path.with_extension("part");
        std::fs::write(&partial, &bytes).map_err(|e| format!("{}: {e}", partial.display()))?;
        std::fs::rename(&partial, &path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(dir)
}