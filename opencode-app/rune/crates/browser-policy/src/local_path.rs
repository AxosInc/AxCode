
use crate::is_windows_device_name;

const CODE_LINK_PREFIX: &str = "opencode-code-path:";

pub fn is_unc_or_device_path(raw: &str) -> bool {
    is_unc_or_device_path_for(raw, cfg!(windows))
}

pub fn is_unc_or_device_path_for(raw: &str, windows: bool) -> bool {
    if raw.is_empty() || raw.len() > 4096 || has_control_or_bidi(raw) {
        return true;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return true;
    }
    if has_unc_or_device_prefix(trimmed) || is_unc_file_uri(trimmed) {
        return true;
    }
    if trimmed.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("file:")) {
        return true;
    }
    let normalized = trimmed.replace('\\', "/");
    if windows {
        let after_drive = if is_drive_prefix(&normalized) {
            if normalized.as_bytes().get(2) != Some(&b'/') {
                return true;
            }
            &normalized[3..]
        } else {
            normalized.as_str()
        };
        if after_drive.contains(':') {
            return true;
        }
        for seg in after_drive.split('/') {
            if seg.is_empty() || seg == "." || seg == ".." {
                continue;
            }
            let clean = seg.trim_end_matches(['.', ' ']);
            let stem = clean.split('.').next().unwrap_or(clean);
            if is_windows_device_name(stem) {
                return true;
            }
        }
    } else if is_unix_autofs_path(&normalized) {
        return true;
    }
    false
}

pub fn is_raw_unc_href(href: &str) -> bool {
    if is_raw_unc_href_inner(href) {
        return true;
    }
    if let Some(code) = href.trim().strip_prefix(CODE_LINK_PREFIX) {
        return is_raw_unc_href_inner(code);
    }
    false
}

fn is_raw_unc_href_inner(href: &str) -> bool {
    if has_control_or_bidi(href) {
        return true;
    }
    let trimmed = href.trim();
    if has_unc_or_device_prefix(trimmed) || is_unc_file_uri(trimmed) {
        return true;
    }
    let decoded = percent_decode_ascii(trimmed);
    if decoded != trimmed {
        if has_control_or_bidi(&decoded) {
            return true;
        }
        let dec_trim = decoded.trim();
        if has_unc_or_device_prefix(dec_trim) || is_unc_file_uri(dec_trim) {
            return true;
        }
    }
    false
}

pub fn safe_local_reveal_path(raw: &str) -> Option<String> {
    if raw.trim() != raw || raw.contains('"') || is_unc_or_device_path(raw) {
        return None;
    }
    let normalized = raw.replace('\\', "/");
    if normalized.split('/').any(|seg| seg == "..") {
        return None;
    }
    #[cfg(windows)]
    {
        if !is_drive_prefix(&normalized) || normalized.as_bytes().get(2) != Some(&b'/') {
            return None;
        }
        Some(raw.to_owned())
    }
    #[cfg(not(windows))]
    {
        if !normalized.starts_with('/') || normalized.starts_with("//") || is_unix_autofs_path(&normalized) {
            return None;
        }
        Some(raw.to_owned())
    }
}

pub fn is_unix_autofs_path(normalized: &str) -> bool {
    const ROOTS: &[&str] = &["/net", "/network", "/misc", "/afs"];
    let lower = normalized.to_ascii_lowercase();
    if ROOTS
        .iter()
        .any(|r| lower == *r || lower.strip_prefix(r).is_some_and(|rest| rest.starts_with('/')))
    {
        return true;
    }
    if let Some(rest) = lower.strip_prefix("/run/user/")
        && let Some((_, tail)) = rest.split_once('/')
        && (tail == "gvfs" || tail.starts_with("gvfs/"))
    {
        return true;
    }
    false
}

pub fn is_clsid_folder_name(path: &str) -> bool {
    path.split(['/', '\\']).any(|seg| {
        let Some((_, rest)) = seg.rsplit_once(".{") else { return false };
        let Some(inner) = rest.strip_suffix('}') else { return false };
        inner.len() >= 32 && inner.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
    })
}

pub fn is_macos_bundle_path(path: &str) -> bool {
    const BUNDLES: &[&str] = &[
        ".app",
        ".appex",
        ".pkg",
        ".mpkg",
        ".bundle",
        ".prefpane",
        ".workflow",
        ".action",
        ".command",
        ".tool",
        ".dmg",
        ".scptd",
        ".service",
        ".osax",
        ".plugin",
        ".wdgt",
        ".saver",
        ".qlgenerator",
        ".xcodeproj",
        ".xcworkspace",
        ".playground",
        ".framework",
        ".kext",
        ".xpc",
        ".component",
        ".mdimporter",
        ".importer",
        ".vst",
        ".vst3",
        ".au",
        ".rtfd",
        ".pages",
        ".numbers",
        ".key",
    ];
    let trimmed = path.trim_end_matches(['/', '\\']);
    let lower = trimmed.to_ascii_lowercase();
    BUNDLES.iter().any(|ext| lower.ends_with(ext))
}

fn has_control_or_bidi(s: &str) -> bool {
    s.chars().any(|c| {
        let n = c as u32;
        n <= 0x1f
            || (0x7f..=0x9f).contains(&n)
            || matches!(n, 0x061c | 0x200e | 0x200f | 0x202a..=0x202e | 0x2066..=0x2069 | 0xfeff)
    })
}

fn has_unc_or_device_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() >= 2 && matches!(b[0], b'/' | b'\\') && matches!(b[1], b'/' | b'\\') {
        return true;
    }
    b.len() >= 4
        && matches!(b[0], b'/' | b'\\')
        && b[1] == b'?'
        && b[2] == b'?'
        && matches!(b[3], b'/' | b'\\')
}

fn is_unc_file_uri(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() < 6 || !b[..5].eq_ignore_ascii_case(b"file:") {
        return false;
    }
    if b[5] == b'\\' {
        return true;
    }
    let Some(after) = strip_file_scheme_slashes(s) else {
        return has_unc_or_device_prefix(&s[5..]);
    };
    if after.is_empty() {
        return false;
    }
    if after.starts_with('\\') || has_unc_or_device_prefix(after) || is_dot_or_q_device(after) {
        return true;
    }
    if let Some(rest) = after.strip_prefix('/') {
        return rest.starts_with(['/', '\\'])
            || is_dot_or_q_device(rest)
            || has_unc_or_device_prefix(&format!("/{rest}"));
    }
    let host = after.split(['/', '\\', '?', '#']).next().unwrap_or("");
    if !host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let tail = &after[host.len()..];
    if tail.starts_with('\\') || has_unc_or_device_prefix(tail) {
        return true;
    }
    if let Some(rest) = tail.strip_prefix('/') {
        return rest.starts_with(['/', '\\']) || is_dot_or_q_device(rest);
    }
    false
}

fn is_dot_or_q_device(s: &str) -> bool {
    let b = s.as_bytes();
    (b.len() >= 2 && matches!(b[0], b'?' | b'.') && matches!(b[1], b'/' | b'\\'))
        || (b.len() >= 3 && b[0] == b'?' && b[1] == b'?' && matches!(b[2], b'/' | b'\\'))
}

fn percent_decode_ascii(s: &str) -> String {
    if !s.contains('%') {
        return s.to_owned();
    }
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && b[i + 1].is_ascii_hexdigit()
            && b[i + 2].is_ascii_hexdigit()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn is_drive_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

fn strip_file_scheme_slashes(s: &str) -> Option<&str> {
    let b = s.as_bytes();
    if b.len() >= 7
        && b[..5].eq_ignore_ascii_case(b"file:")
        && matches!(b[5], b'/' | b'\\')
        && matches!(b[6], b'/' | b'\\')
    {
        Some(&s[7..])
    } else {
        None
    }
}

pub const fn is_allowed_local_reparse_tag(tag: u32) -> bool {
    const NAME_SURROGATE_BIT: u32 = 0x2000_0000;
    const IO_REPARSE_TAG_CLOUD_BASE: u32 = 0x9000_001A;
    const IO_REPARSE_TAG_CLOUD_MASK: u32 = 0x0000_F000;
    const IO_REPARSE_TAG_ONEDRIVE: u32 = 0x8000_0021;
    const IO_REPARSE_TAG_WOF: u32 = 0x8000_0017;
    const IO_REPARSE_TAG_DEDUP: u32 = 0x8000_0013;

    if (tag & NAME_SURROGATE_BIT) != 0 {
        return false;
    }
    (tag & !IO_REPARSE_TAG_CLOUD_MASK) == IO_REPARSE_TAG_CLOUD_BASE
        || matches!(tag, IO_REPARSE_TAG_ONEDRIVE | IO_REPARSE_TAG_WOF | IO_REPARSE_TAG_DEDUP)
}