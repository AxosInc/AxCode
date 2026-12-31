use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

fn path() -> Option<PathBuf> {
    // The bundled AxCode CLI keeps this beside its own data (~/.local/share/axcode), not in the
    // desktop profile; rooted test runs stay inside their scratch tree.
    if !crate::dirs::rooted() {
        let home = crate::dirs::home();
        if !home.is_empty() {
            return Some(PathBuf::from(home).join(".local").join("share").join("axcode").join("context-limit.json"));
        }
    }
    crate::dirs::data().map(|d| d.join("context-limit.json"))
}

fn cache() -> &'static Mutex<Option<Option<u64>>> {
    static CACHE: OnceLock<Mutex<Option<Option<u64>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub fn get() -> Option<u64> {
    let mut guard = cache().lock().ok()?;
    if let Some(saved) = *guard {
        return saved;
    }
    let loaded = path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|v| v.get("limit").and_then(|l| l.as_u64()));
    *guard = Some(loaded);
    loaded
}

pub fn set(limit: Option<u64>) -> Result<(), String> {
    let mut guard = cache().lock().map_err(|e| e.to_string())?;
    if let Some(p) = path() {
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::json!({ "limit": limit });
        std::fs::write(&p, serde_json::to_string(&json).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    }
    *guard = Some(limit);
    Ok(())
}
