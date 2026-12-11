
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::fmt;

use crate::local_path::{is_macos_bundle_path, safe_local_reveal_path};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedLocalPath {
    pub path: String,
    pub is_dir: bool,
    pub is_file: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocalPathError {
    UnsafePath,
    NonLocalDrive,
    SymlinkOrReparse,
    NotFound,
    RevealFailed(String),
}

impl fmt::Display for LocalPathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsafePath => f.write_str("Refusing non-local or unsafe path"),
            Self::NonLocalDrive => f.write_str("Only local fixed drives can be accessed"),
            Self::SymlinkOrReparse => f.write_str("Refusing symlink or reparse point"),
            Self::NotFound => f.write_str("Path doesn't exist"),
            Self::RevealFailed(why) => f.write_str(why),
        }
    }
}

pub fn is_local_fixed_drive(raw: &str) -> bool {
    let Some(clean) = safe_local_reveal_path(raw) else {
        return false;
    };
    #[cfg(windows)]
    {
        windows::is_safe_fixed_drive(&clean, 0)
    }
    #[cfg(unix)]
    {
        let _ = clean;
        true
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = clean;
        false
    }
}

pub fn verify_local_path(raw: &str) -> Result<VerifiedLocalPath, LocalPathError> {
    let Some(clean) = safe_local_reveal_path(raw) else {
        return Err(LocalPathError::UnsafePath);
    };
    #[cfg(windows)]
    {
        windows::verify_path(&clean, 0)
    }
    #[cfg(unix)]
    {
        unix::verify_path(&clean)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = clean;
        Err(LocalPathError::UnsafePath)
    }
}

pub fn resolve_local_root(raw: &str) -> Result<VerifiedLocalPath, LocalPathError> {
    let Some(clean) = safe_local_reveal_path(raw) else {
        return Err(LocalPathError::UnsafePath);
    };
    #[cfg(windows)]
    {
        windows::resolve_root(&clean, 0)
    }
    #[cfg(unix)]
    {
        unix::resolve_root_open(&clean, 0).map(|(verified, _)| verified)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = clean;
        Err(LocalPathError::UnsafePath)
    }
}

pub fn verify_within_root(target_lex: &str, root: &str, require_existing_leaf: bool) -> Option<String> {
    if safe_local_reveal_path(root).is_none() {
        return None;
    }
    #[cfg(windows)]
    {
        windows::verify_within_root(target_lex, root, require_existing_leaf)
    }
    #[cfg(unix)]
    {
        unix::verify_within_root(target_lex, root, require_existing_leaf)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (target_lex, require_existing_leaf);
        None
    }
}

pub fn is_macos_bundle(verified_path: &str) -> bool {
    if is_macos_bundle_path(verified_path) {
        return true;
    }
    #[cfg(target_os = "macos")]
    {
        unix::has_macos_bundle_marker(verified_path)
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub fn reveal_in_file_manager(raw: &str) -> Result<VerifiedLocalPath, LocalPathError> {
    let verified = verify_local_path(raw)?;
    #[cfg(windows)]
    {
        if windows::shell_select(&verified.path) {
            return Ok(verified);
        }
        Err(LocalPathError::RevealFailed("Couldn't reveal this path in File Explorer".into()))
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("/usr/bin/open")
            .args(["-R", "--", &verified.path])
            .output()
            .map_err(|e| LocalPathError::RevealFailed(e.to_string()))?;
        if out.status.success() {
            Ok(verified)
        } else {
            Err(LocalPathError::RevealFailed(String::from_utf8_lossy(&out.stderr).trim().to_owned()))
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let target = if verified.is_dir {
            verified.path.as_str()
        } else {
            std::path::Path::new(&verified.path)
                .parent()
                .and_then(std::path::Path::to_str)
                .unwrap_or(verified.path.as_str())
        };
        let out = std::process::Command::new("xdg-open")
            .arg(target)
            .output()
            .map_err(|e| LocalPathError::RevealFailed(e.to_string()))?;
        if out.status.success() {
            Ok(verified)
        } else {
            Err(LocalPathError::RevealFailed(String::from_utf8_lossy(&out.stderr).trim().to_owned()))
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = verified;
        Err(LocalPathError::RevealFailed("Revealing local files is not supported in the browser".into()))
    }
}