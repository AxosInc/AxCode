
use super::*;

#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Attachment {
    pub mime: String,
    pub name: String,
    pub bytes: Arc<[u8]>,
    pub media: Option<String>,
}

impl std::fmt::Debug for Attachment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.media {
            Some(hash) => write!(f, "Attachment({}, {}, media:{hash})", self.mime, self.name),
            None => write!(f, "Attachment({}, {}, {} bytes)", self.mime, self.name, self.bytes.len()),
        }
    }
}

impl Attachment {
    pub fn is_image(&self) -> bool {
        self.mime.starts_with("image/")
    }

    pub fn unavailable(&self) -> Option<&str> {
        if self.mime != "text/plain" || self.media.is_some() {
            return None;
        }
        std::str::from_utf8(&self.bytes).ok().filter(|t| t.starts_with("[media unavailable: ") && t.ends_with(']'))
    }
}

pub fn media_hash(uri: &str) -> Option<&str> {
    uri.strip_prefix("media:").filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    use base64::{
        Engine as _, alphabet,
        engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
    };
    const ENGINE: GeneralPurpose = GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new()
            .with_decode_padding_mode(DecodePaddingMode::Indifferent)
            .with_decode_allow_trailing_bits(true),
    );
    ENGINE.decode(s.trim_end_matches('=')).ok()
}

pub fn parse_attachment(f: &Value) -> Option<Attachment> {
    if f["source"]["uri"].as_str().is_some_and(|u| u.starts_with("file:")) {
        return None;
    }
    if let Some(hash) = f["uri"].as_str().and_then(media_hash) {
        return Some(Attachment { mime: s(&f["mime"]), name: s(&f["name"]), media: Some(hash.to_owned()), ..Default::default() });
    }
    let (mime, bytes) = match (f["data"].as_str(), f["uri"].as_str()) {
        (Some(data), _) => (s(&f["mime"]), base64_decode(data)?),
        (None, Some(uri)) => {
            let (head, data) = uri.strip_prefix("data:")?.split_once(',')?;
            let head_mime = head.split(';').next().unwrap_or("");
            if !head.ends_with(";base64") {
                return None;
            }
            let mime = f["mime"].as_str().unwrap_or(head_mime).to_owned();
            (mime, base64_decode(data)?)
        }
        _ => return None,
    };
    Some(Attachment { mime, name: s(&f["name"]), bytes: bytes.into(), media: None })
}

pub(super) fn parse_attachments(list: &Value) -> Vec<Attachment> {
    list.as_array().into_iter().flatten().filter(|c| c["type"].as_str().is_none_or(|t| t == "file")).filter_map(parse_attachment).collect()
}

fn user_file_store() -> &'static Mutex<HashMap<String, Arc<[Attachment]>>> {
    static STORE: OnceLock<Mutex<HashMap<String, Arc<[Attachment]>>>> = OnceLock::new();
    STORE.get_or_init(Default::default)
}

pub(crate) fn retain_user_files(keep: &dyn Fn(&str) -> bool) -> bool {
    let mut store = user_file_store().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let before = store.len();
    store.retain(|id, _| keep(id));
    store.len() != before
}

pub fn prompt_extras_generation() -> u64 {
    EXTRAS.load(std::sync::atomic::Ordering::Relaxed)
}

static EXTRAS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn extras_changed() {
    EXTRAS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

pub fn user_files(id: &str) -> Arc<[Attachment]> {
    user_file_store().lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(id).cloned().unwrap_or_else(|| Arc::from([]))
}

pub fn set_user_files(id: &str, files: Vec<Attachment>) {
    let mut store = user_file_store().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if store.get(id).is_some_and(|old| old.as_ref() == files.as_slice()) { return; }
    if files.is_empty() {
        if store.remove(id).is_some() { extras_changed(); }
    } else {
        store.insert(id.to_owned(), files.into());
        extras_changed();
    }
}