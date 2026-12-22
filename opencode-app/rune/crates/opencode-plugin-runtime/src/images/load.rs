
use std::path::PathBuf;
use std::sync::Arc;

use rune::{Image, Pixels};

pub enum Load {
    Fetching,
    Decoding { image: Image, bytes: Arc<[u8]> },
    Loaded { image: Image, bytes: Arc<[u8]>, size: [u32; 2] },
    Surface { pixels: Pixels, size: [u32; 2], handle_gen: u64 },
    Failed(String),
}

pub enum LoadEvent {
    Fetched(Result<(Image, Arc<[u8]>), String>),
    Decoded,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LoadEffect {
    Changed,
}

impl Load {
    pub fn step(self, event: LoadEvent) -> (Load, Option<LoadEffect>) {
        match (self, event) {
            (Load::Fetching, LoadEvent::Fetched(Ok((image, bytes)))) => (Load::Decoding { image, bytes }, None),
            (Load::Fetching, LoadEvent::Fetched(Err(why))) => (Load::Failed(why), Some(LoadEffect::Changed)),
            (Load::Decoding { image, bytes }, LoadEvent::Decoded) => {
                let next = match (image.error(), image.size()) {
                    (Some(e), _) => Load::Failed(e.to_string()),
                    (None, Some(size @ [w, h])) if w > 0 && h > 0 => Load::Loaded { image, bytes, size },
                    (None, _) => Load::Failed("the image has no pixels".into()),
                };
                (next, Some(LoadEffect::Changed))
            }
            (state, _) => (state, None),
        }
    }

    pub fn status(&self) -> &'static str {
        match self {
            Load::Fetching | Load::Decoding { .. } => "loading",
            Load::Loaded { .. } | Load::Surface { .. } => "loaded",
            Load::Failed(_) => "failed",
        }
    }

    pub fn image(&self) -> Option<&Image> {
        match self {
            Load::Decoding { image, .. } | Load::Loaded { image, .. } => Some(image),
            Load::Fetching | Load::Surface { .. } | Load::Failed(_) => None,
        }
    }

    pub fn pixels(&self) -> Option<&Pixels> {
        match self {
            Load::Decoding { image, .. } | Load::Loaded { image, .. } => Some(image.pixels()),
            Load::Surface { pixels, .. } => Some(pixels),
            Load::Fetching | Load::Failed(_) => None,
        }
    }

    pub fn size(&self) -> Option<[u32; 2]> {
        match self {
            Load::Loaded { size, .. } | Load::Surface { size, .. } => Some(*size),
            Load::Fetching | Load::Decoding { .. } | Load::Failed(_) => None,
        }
    }

    pub fn handle_gen(&self) -> u64 {
        match self {
            Load::Surface { handle_gen, .. } => *handle_gen,
            _ => 0,
        }
    }

    pub fn bytes(&self) -> Option<&Arc<[u8]>> {
        match self {
            Load::Decoding { bytes, .. } | Load::Loaded { bytes, .. } => Some(bytes),
            Load::Fetching | Load::Surface { .. } | Load::Failed(_) => None,
        }
    }
}

pub enum Source {
    Web(String),
    Server { server: opencode_kit::client::Server, path: String },
    Data(String),
    File(PathBuf),
    WorkspaceFile { root: String, path: String },
    Embedded(&'static str),
}

impl Source {
    pub fn read(self) -> Result<Vec<u8>, String> {
        match self {
            Source::Web(url) => opencode_platform::web_fetch::get(&url),
            Source::Server { server, path } => server.get_bytes(&path).map_err(|e| e.to_string()),
            Source::Data(url) => data_url(&url),
            Source::File(path) => read_file_bounded(&path),
            Source::WorkspaceFile { root, path } => read_workspace_file_bounded(&root, &path),
            Source::Embedded(text) => Ok(text.as_bytes().to_vec()),
        }
    }
}

const MAX_FILE_IMAGE_BYTES: u64 = 32 << 20;

#[cfg(not(target_arch = "wasm32"))]
fn read_workspace_file_bounded(root: &str, rel: &str) -> Result<Vec<u8>, String> {
    let (canon_root, target) = crate::watcher::confine_path(root, rel, false)?;
    let canon = std::fs::canonicalize(&target).map_err(|e| format!("{rel}: {e}"))?;
    if !canon.starts_with(&canon_root) {
        return Err("image path escapes the active workspace".into());
    }
    let meta = std::fs::metadata(&canon).map_err(|e| format!("{rel}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{rel}: not a regular file"));
    }
    if meta.len() > MAX_FILE_IMAGE_BYTES {
        return Err(format!("{rel}: image exceeds 32 MiB limit"));
    }
    read_file_bounded(&canon)
}

#[cfg(target_arch = "wasm32")]
fn read_workspace_file_bounded(_root: &str, _rel: &str) -> Result<Vec<u8>, String> {
    Err("workspace image loading is unavailable on wasm32".into())
}

fn read_file_bounded(path: &std::path::Path) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{}: not a regular file", path.display()));
    }
    if meta.len() > MAX_FILE_IMAGE_BYTES {
        return Err(format!("{}: image exceeds 32 MiB limit", path.display()));
    }
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() as u64 > MAX_FILE_IMAGE_BYTES {
        return Err(format!("{}: image exceeds 32 MiB limit", path.display()));
    }
    Ok(bytes)
}

const MAX_DATA_URL_BYTES: usize = 16 << 20;

fn data_url(url: &str) -> Result<Vec<u8>, String> {
    if url.len() > MAX_DATA_URL_BYTES {
        return Err("data URL exceeds 16 MiB limit".into());
    }
    use base64::Engine as _;
    use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
    const LENIENT: GeneralPurpose = GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    let rest = url.get(..5).filter(|s| s.eq_ignore_ascii_case("data:")).map(|_| &url[5..]).ok_or("not a data URL")?;
    let (meta, payload) = rest.split_once(',').ok_or("a data URL needs a comma")?;
    if meta.rsplit(';').next().is_some_and(|p| p.trim().eq_ignore_ascii_case("base64")) {
        let clean: Vec<u8> = percent_decode(payload).into_iter().filter(|c| !c.is_ascii_whitespace()).collect();
        return LENIENT.decode(clean).map_err(|e| format!("data URL: {e}"));
    }
    Ok(percent_decode(payload))
}

fn percent_decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        match (b[i], b.get(i + 1).copied().and_then(hex), b.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, _, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

pub fn mime(bytes: &[u8]) -> &'static str {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xFF, 0xD8, ..] => "image/jpeg",
        [b'G', b'I', b'F', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        [b'B', b'M', ..] => "image/bmp",
        [0, 0, 1, 0, ..] => "image/x-icon",
        [_, _, _, _, b'f', b't', b'y', b'p', b'a', b'v', b'i', b'f', ..] => "image/avif",
        _ => "image/svg+xml",
    }
}