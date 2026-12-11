
pub const MAX_DOWNLOAD_NAME_CHARS: usize = 120;
const MAX_DOWNLOAD_MIME_CHARS: usize = 128;

pub fn is_bidi_control(c: char) -> bool {
    matches!(
        c,
        '\u{061C}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

pub fn sanitize_download_name(raw: &str) -> String {
    let bounded = tail_bytes(raw, 4096);
    let cleaned: String = bounded
        .chars()
        .filter(|&c| !is_bidi_control(c))
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_start_matches(' ').trim_end_matches(['.', ' ']);
    let chars: Vec<char> = trimmed.chars().collect();
    let tail: String = chars[chars.len().saturating_sub(MAX_DOWNLOAD_NAME_CHARS)..]
        .iter()
        .collect();
    let tail = tail.trim_start_matches(' ').trim_end_matches(['.', ' ']);
    if tail.is_empty() || tail == "." || tail == ".." {
        return "file".to_owned();
    }
    let stem = tail.split('.').next().unwrap_or_default().trim_end();
    if crate::is_windows_device_name(stem) {
        let mut out = String::with_capacity(tail.len().min(MAX_DOWNLOAD_NAME_CHARS) + 1);
        out.push('_');
        if tail.chars().count() >= MAX_DOWNLOAD_NAME_CHARS {
            for c in tail.chars().skip(1) {
                out.push(c);
            }
        } else {
            out.push_str(tail);
        }
        return out.trim_end_matches(['.', ' ']).to_owned();
    }
    tail.to_owned()
}

pub fn sanitize_download_mime(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|&c| !is_bidi_control(c) && !c.is_control())
        .take(MAX_DOWNLOAD_MIME_CHARS)
        .collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        "application/octet-stream".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub fn is_dangerous_download_extension(name: &str) -> bool {
    let clean = sanitize_download_name(name);
    let Some((stem, ext)) = clean.rsplit_once('.') else {
        return false;
    };
    if stem.is_empty() || ext.is_empty() {
        return false;
    }
    let ext = ext.to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "exe"
            | "bat"
            | "cmd"
            | "com"
            | "cpl"
            | "pif"
            | "scr"
            | "ps1"
            | "psm1"
            | "psd1"
            | "ps1xml"
            | "msi"
            | "msp"
            | "mst"
            | "msix"
            | "msixbundle"
            | "appx"
            | "appxbundle"
            | "lnk"
            | "url"
            | "scf"
            | "inf"
            | "ins"
            | "isp"
            | "reg"
            | "msc"
            | "vbs"
            | "vbe"
            | "vb"
            | "wsf"
            | "wsh"
            | "hta"
            | "jse"
            | "chm"
            | "sct"
            | "wsc"
            | "application"
            | "gadget"
            | "diagcab"
            | "settingcontent-ms"
            | "library-ms"
            | "searchconnector-ms"
            | "shb"
            | "shs"
            | "dll"
            | "sys"
            | "drv"
            | "ocx"
            | "jar"
            | "jnlp"
            | "iso"
            | "img"
            | "vhd"
            | "vhdx"
            | "app"
            | "dmg"
            | "pkg"
            | "mpkg"
            | "command"
            | "tool"
            | "action"
            | "workflow"
            | "terminal"
            | "scpt"
            | "applescript"
            | "osa"
            | "inetloc"
            | "webloc"
            | "fileloc"
            | "sh"
            | "bash"
            | "zsh"
            | "csh"
            | "ksh"
            | "run"
            | "desktop"
            | "appimage"
            | "deb"
            | "rpm"
    )
}

pub fn is_dangerous_download_mime(mime: &str) -> bool {
    let base = mime.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    matches!(
        base.as_str(),
        "application/x-msdownload"
            | "application/x-msdos-program"
            | "application/x-dosexec"
            | "application/x-executable"
            | "application/x-mach-binary"
            | "application/x-elf"
            | "application/x-sharedlib"
            | "application/x-msi"
            | "application/x-ms-shortcut"
            | "application/x-bat"
            | "application/x-csh"
            | "application/x-sh"
            | "application/x-shellscript"
            | "text/x-shellscript"
            | "application/hta"
            | "application/x-apple-diskimage"
            | "application/java-archive"
            | "application/x-java-jnlp-file"
            | "application/x-powershell"
            | "application/vnd.microsoft.portable-executable"
    )
}

pub fn is_dangerous_download(name: &str, mime: &str) -> bool {
    is_dangerous_download_extension(name) || is_dangerous_download_mime(mime)
}

pub fn download_url_allowed(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return false;
    }
    if crate::destination_origin(trimmed).is_some() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("data:") {
        return true;
    }
    if let Some(rest) = trimmed.strip_prefix("blob:").or_else(|| {
        lower.starts_with("blob:").then(|| &trimmed[5..])
    }) {
        let rest_lower = rest.to_ascii_lowercase();
        return rest_lower.starts_with("null/") || crate::destination_origin(rest).is_some();
    }
    false
}

fn tail_bytes(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut start = s.len() - max_bytes;
    while start < s.len() && !s.is_char_boundary(start) {
        start += 1;
    }
    &s[start..]
}