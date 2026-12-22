
#[cfg(not(target_arch = "wasm32"))]
use crate::local_fs;
#[cfg(not(target_arch = "wasm32"))]
use crate::local_path::is_unc_or_device_path;

fn normalize_root_lex(root: &str) -> Option<String> {
    let trimmed = root.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    let norm_raw = trimmed.replace('\\', "/");
    if norm_raw.starts_with("//./") || norm_raw.starts_with("/??/") {
        return None;
    }
    let stripped = if let Some(after_ext) = norm_raw.strip_prefix("//?/") {
        let ab = after_ext.as_bytes();
        if ab.len() < 3 || !ab[0].is_ascii_alphabetic() || ab[1] != b':' || ab[2] != b'/' {
            return None;
        }
        after_ext
    } else {
        norm_raw.as_str()
    };
    let stripped = if stripped.len() >= 3
        && stripped.as_bytes()[0] == b'/'
        && stripped.as_bytes()[1].is_ascii_alphabetic()
        && stripped.as_bytes()[2] == b':'
    {
        &stripped[1..]
    } else {
        stripped
    };
    if stripped.starts_with("///") {
        return None;
    }
    let sb = stripped.as_bytes();
    let is_drive_abs = sb.len() >= 3 && sb[0].is_ascii_alphabetic() && sb[1] == b':' && sb[2] == b'/';
    let is_drive_bare = sb.len() == 2 && sb[0].is_ascii_alphabetic() && sb[1] == b':';
    let is_slash_abs = stripped.starts_with('/');
    if !(is_drive_abs || is_drive_bare || is_slash_abs) {
        return None;
    }
    let clean = if stripped == "/" { "/" } else { stripped.trim_end_matches('/') };
    if clean.is_empty() {
        return None;
    }
    let body = clean.strip_prefix("//").unwrap_or(clean);
    if body.is_empty() || body.contains("//") {
        return None;
    }
    if clean.split('/').any(|seg| seg == "." || seg == "..") {
        return None;
    }
    Some(if cfg!(windows) { clean.to_ascii_lowercase() } else { clean.to_owned() })
}

#[cfg(target_arch = "wasm32")]
fn lex_within(target: &str, root_lex: &str) -> bool {
    let cmp_target = if cfg!(windows) { target.to_ascii_lowercase() } else { target.to_owned() };
    if root_lex == "/" {
        return cmp_target.starts_with('/');
    }
    cmp_target == root_lex
        || (cmp_target.len() > root_lex.len()
            && cmp_target.starts_with(root_lex)
            && cmp_target.as_bytes()[root_lex.len()] == b'/')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceRootSafety {
    Safe,
    Home,
    Broad,
    Invalid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocalWorkspaceRoot {
    Safe(String),
    Home,
    Broad,
    Unsafe,
}

pub fn classify_workspace_root(root: &str, home: Option<&str>) -> WorkspaceRootSafety {
    let Some(lex) = normalize_root_lex(root) else {
        return WorkspaceRootSafety::Invalid;
    };
    if is_broad_root_lex(&lex) {
        return WorkspaceRootSafety::Broad;
    }
    if let Some(home_lex) = home.and_then(normalize_root_lex) {
        if eq_path_lex(&lex, &home_lex) {
            return WorkspaceRootSafety::Home;
        }
        if is_home_broad_lex(&lex, &home_lex) {
            return WorkspaceRootSafety::Broad;
        }
    }
    WorkspaceRootSafety::Safe
}

pub fn is_safe_workspace_root(root: &str, home: Option<&str>) -> bool {
    classify_workspace_root(root, home) == WorkspaceRootSafety::Safe
}

pub fn path_within_root_lex(target: &str, root: &str) -> bool {
    let Some(root_lex) = normalize_root_lex(root) else {
        return false;
    };
    let Some(target_lex) = normalize_root_lex(target) else {
        return false;
    };
    if root_lex == "/" {
        return target_lex.starts_with('/') && target_lex.len() > 1;
    }
    target_lex.len() > root_lex.len()
        && target_lex.as_bytes()[root_lex.len()] == b'/'
        && eq_path_lex(&target_lex[..root_lex.len()], &root_lex)
}

pub fn resolve_local_home(raw_home: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        normalize_root_lex(raw_home)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        static HOME_CACHE: std::sync::OnceLock<std::sync::Mutex<Option<(String, Option<String>)>>> =
            std::sync::OnceLock::new();
        let lock = HOME_CACHE.get_or_init(|| std::sync::Mutex::new(None));
        if let Ok(guard) = lock.lock()
            && let Some((cached_raw, cached_val)) = guard.as_ref()
            && cached_raw == raw_home
        {
            return cached_val.clone();
        }
        let resolved = local_fs::resolve_local_root(raw_home).ok().map(|v| v.path);
        if let Ok(mut guard) = lock.lock() {
            *guard = Some((raw_home.to_owned(), resolved.clone()));
        }
        resolved
    }
}

fn refusal_from_safety(safety: WorkspaceRootSafety) -> Option<LocalWorkspaceRoot> {
    match safety {
        WorkspaceRootSafety::Safe => None,
        WorkspaceRootSafety::Home => Some(LocalWorkspaceRoot::Home),
        WorkspaceRootSafety::Broad => Some(LocalWorkspaceRoot::Broad),
        WorkspaceRootSafety::Invalid => Some(LocalWorkspaceRoot::Unsafe),
    }
}

pub fn resolve_local_workspace_root_status(root: &str, home: Option<&str>) -> LocalWorkspaceRoot {
    if let Some(refused) = refusal_from_safety(classify_workspace_root(root, home)) {
        return refused;
    }
    #[cfg(target_arch = "wasm32")]
    {
        normalize_root_lex(root).map_or(LocalWorkspaceRoot::Unsafe, LocalWorkspaceRoot::Safe)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if is_unc_or_device_path(root) {
            return LocalWorkspaceRoot::Unsafe;
        }
        match local_fs::resolve_local_root(root) {
            Ok(verified) => {
                if let Some(refused) = refusal_from_safety(classify_workspace_root(&verified.path, home)) {
                    return refused;
                }
                if let Some(h_raw) = home
                    && let Some(canon_home) = resolve_local_home(h_raw)
                    && let Some(refused) =
                        refusal_from_safety(classify_workspace_root(&verified.path, Some(&canon_home)))
                {
                    return refused;
                }
                LocalWorkspaceRoot::Safe(verified.path)
            }
            Err(_) => LocalWorkspaceRoot::Unsafe,
        }
    }
}

pub fn resolve_safe_local_workspace_root(root: &str, home: Option<&str>) -> Option<String> {
    match resolve_local_workspace_root_status(root, home) {
        LocalWorkspaceRoot::Safe(path) => Some(path),
        _ => None,
    }
}

pub fn is_safe_local_workspace_root(root: &str, home: Option<&str>) -> bool {
    if !is_safe_workspace_root(root, home) {
        return false;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if is_unc_or_device_path(root) {
            return false;
        }
        match local_fs::verify_local_path(root) {
            Ok(verified) => {
                if !is_safe_workspace_root(&verified.path, home) {
                    return false;
                }
                if let Some(h_raw) = home
                    && let Some(canon_home) = resolve_local_home(h_raw)
                    && !is_safe_workspace_root(&verified.path, Some(&canon_home))
                {
                    return false;
                }
            }
            Err(local_fs::LocalPathError::NotFound) => {
                if !local_fs::is_local_fixed_drive(root) {
                    return false;
                }
            }
            Err(_) => return false,
        }
    }
    true
}

fn is_broad_root_lex(lex: &str) -> bool {
    let lower = lex.to_ascii_lowercase();
    if lower == "/" {
        return true;
    }
    if lower.len() == 2 && lower.as_bytes()[0].is_ascii_alphabetic() && lower.as_bytes()[1] == b':' {
        return true;
    }
    if let Some(rest) = lower.strip_prefix("//") {
        return rest.split('/').filter(|s| !s.is_empty()).count() <= 2;
    }
    if matches!(lower.as_str(), "/users" | "/home" | "/var/home" | "/var" | "/private/var") {
        return true;
    }
    if lower.len() >= 3 && lower.as_bytes()[0].is_ascii_alphabetic() && lower.as_bytes()[1] == b':' && lower.as_bytes()[2] == b'/' {
        let tail = &lower[2..];
        if tail == "/users" {
            return true;
        }
        const WIN_SYSTEM_TREES: &[&str] = &[
            "/windows",
            "/program files",
            "/program files (x86)",
            "/programdata",
            "/system volume information",
        ];
        if WIN_SYSTEM_TREES.iter().any(|sys| tail == *sys || tail.starts_with(&format!("{sys}/"))) {
            return true;
        }
    }
    const UNIX_SYSTEM_TREES: &[&str] = &[
        "/etc",
        "/private/etc",
        "/system",
        "/library",
        "/usr",
        "/bin",
        "/sbin",
        "/dev",
        "/proc",
        "/sys",
        "/boot",
        "/root",
    ];
    UNIX_SYSTEM_TREES.iter().any(|sys| lower == *sys || lower.starts_with(&format!("{sys}/")))
}

fn eq_path_lex(a: &str, b: &str) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

fn is_home_broad_lex(lex: &str, home_lex: &str) -> bool {
    if home_lex.len() > lex.len()
        && home_lex.as_bytes()[lex.len()] == b'/'
        && if cfg!(any(windows, target_os = "macos")) {
            home_lex.as_bytes()[..lex.len()].eq_ignore_ascii_case(lex.as_bytes())
        } else {
            home_lex.as_bytes()[..lex.len()] == *lex.as_bytes()
        }
    {
        return true;
    }
    const SYSTEM_SUFFIXES: &[&str] = &[
        "",
        "/Desktop",
        "/Documents",
        "/Downloads",
        "/AppData",
        "/AppData/Local",
        "/AppData/Roaming",
        "/Library",
    ];
    SYSTEM_SUFFIXES.iter().any(|suffix| {
        let candidate = if suffix.is_empty() {
            home_lex.to_owned()
        } else {
            format!("{home_lex}{suffix}")
        };
        if cfg!(any(windows, target_os = "macos")) {
            lex.eq_ignore_ascii_case(&candidate)
        } else {
            lex == candidate
        }
    })
}

pub(crate) fn path_within_root(target_lex: &str, root: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        if !is_safe_workspace_root(root, None) {
            return false;
        }
        let Some(root_lex) = normalize_root_lex(root) else { return false };
        lex_within(target_lex, &root_lex)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        is_safe_local_workspace_root(root, None) && local_fs::verify_within_root(target_lex, root, false).is_some()
    }
}