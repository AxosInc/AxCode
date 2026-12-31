use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use rusty_leveldb::{DB, LdbIterator, Options};
use serde_json::{Map, Value, json};

const SENTINEL_NS: &str = "rune.storage";
const SENTINEL_KEY: &str = "electron_local_imported";
const ORIGIN: &str = "oc://renderer";
const MAX_LDB_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
const MAX_LDB_FILE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_VALUE_BYTES: usize = 48 * 1024 * 1024;
const MAX_BG_BYTES: usize = 32 * 1024 * 1024;
const MAX_SCENE_BYTES: usize = 2 * 1024 * 1024;
const KEY_WALL: &str = "opencode.infinite.background.animation";
const KEY_SCENE: &str = "axcode.ambience.scene.v1";
const IMPORT_PREFIXES: &[&str] = &[
    "infinite-",
    "opencode.infinite.",
    "opencode-color-scheme",
    "opencode-theme-id",
    "axcode.ambience.",
];

static SNAP_SEQ: AtomicU64 = AtomicU64::new(1);

enum Profile {
    NoProfile,
    Unreadable,
    Ready(BTreeMap<String, String>),
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn relevant(key: &str) -> bool {
    IMPORT_PREFIXES.iter().any(|p| key.starts_with(p))
}

fn decode_key(raw: &[u8]) -> Option<(String, String)> {
    let rest = raw.strip_prefix(b"_")?;
    let end = rest.iter().position(|b| *b == 0)?;
    let origin = String::from_utf8_lossy(&rest[..end]).into_owned();
    let key = String::from_utf8_lossy(&rest[end + 1..]).into_owned();
    Some((origin, key))
}

fn decode_value(raw: &[u8]) -> Option<String> {
    let (&tag, body) = raw.split_first()?;
    match tag {
        0 => Some(body.iter().map(|&b| b as char).collect()),
        1 => {
            if body.len() % 2 != 0 {
                return None;
            }
            let units: Vec<u16> = body.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            Some(String::from_utf16_lossy(&units))
        }
        _ => String::from_utf8(raw.to_vec()).ok(),
    }
}

fn copy_leveldb(src: &Path, dst: &Path) -> Result<(), ()> {
    fs::create_dir_all(dst).map_err(|_| ())?;
    let mut budget = MAX_LDB_TOTAL_BYTES;
    for entry in fs::read_dir(src).map_err(|_| ())?.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name == "LOCK" || name.starts_with('.') {
            continue;
        }
        let meta = fs::symlink_metadata(entry.path()).map_err(|_| ())?;
        if !meta.file_type().is_file() {
            continue;
        }
        let len = meta.len();
        if len > MAX_LDB_FILE_BYTES || len > budget {
            return Err(());
        }
        budget -= len;
        fs::copy(entry.path(), dst.join(name.as_ref())).map_err(|_| ())?;
    }
    Ok(())
}

fn pick(map: &BTreeMap<String, String>) -> Profile {
    Profile::Ready(map.clone())
}

fn read_profile(dirs: &[PathBuf], scratch_parent: &Path) -> Profile {
    let mut saw_unreadable = false;
    for dir in dirs {
        let folder = dir.join("Local Storage").join("leveldb");
        if !folder.is_dir() {
            continue;
        }
        let seq = SNAP_SEQ.fetch_add(1, Ordering::Relaxed);
        let snap = scratch_parent.join(format!("opencode-rune-ls-{}-{seq}", std::process::id()));
        let result = (|| -> Result<BTreeMap<String, String>, ()> {
            let _ = fs::remove_dir_all(&snap);
            copy_leveldb(&folder, &snap)?;
            let options = Options { create_if_missing: false, paranoid_checks: false, ..Options::default() };
            let mut db = DB::open(&snap, options).map_err(|_| ())?;
            let mut preferred = BTreeMap::new();
            let mut fallback = BTreeMap::new();
            let mut it = db.new_iter().map_err(|_| ())?;
            while let Some((key, raw)) = it.next() {
                if raw.len() > MAX_VALUE_BYTES {
                    continue;
                }
                let Some((origin, name)) = decode_key(&key) else { continue };
                if !relevant(&name) {
                    continue;
                }
                let Some(value) = decode_value(&raw) else { continue };
                if origin == ORIGIN {
                    preferred.insert(name, value);
                } else {
                    fallback.insert(name, value);
                }
            }
            drop(it);
            let _ = db.close();
            for (k, v) in fallback {
                preferred.entry(k).or_insert(v);
            }
            Ok(preferred)
        })();
        let _ = fs::remove_dir_all(&snap);
        match result {
            Ok(map) => return pick(&map),
            Err(()) => saw_unreadable = true,
        }
    }
    if saw_unreadable { Profile::Unreadable } else { Profile::NoProfile }
}

fn hex_color(map: &BTreeMap<String, String>, key: &str) -> Option<String> {
    let raw = map.get(key)?.trim();
    let bytes = raw.as_bytes();
    if bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(|b| b.is_ascii_hexdigit()) {
        Some(raw.to_owned())
    } else {
        None
    }
}

fn clamp_int(map: &BTreeMap<String, String>, key: &str, lo: i64, hi: i64) -> Option<i64> {
    let n = map.get(key)?.trim().parse::<f64>().ok()?;
    if !n.is_finite() {
        return None;
    }
    Some(n.round().clamp(lo as f64, hi as f64) as i64)
}

fn decode_background(map: &BTreeMap<String, String>, data_dir: &Path) -> Option<String> {
    let raw = map.get("infinite-bg")?.trim();
    let rest = raw.strip_prefix("data:image/")?;
    let (meta, payload) = rest.split_once(";base64,")?;
    let mime = meta.split(';').next().unwrap_or("");
    let ext = match mime {
        "jpeg" | "jpg" => "jpg",
        "png" => "png",
        "gif" => "gif",
        "webp" => "webp",
        _ => "img",
    };
    let payload = payload.trim();
    if payload.len() > (MAX_BG_BYTES * 4) / 3 + 16 {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(payload).ok()?;
    if bytes.is_empty() || bytes.len() > MAX_BG_BYTES {
        return None;
    }
    let dir = data_dir.join("infinite");
    fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!("electron-background.{ext}"));
    fs::write(&path, bytes).ok()?;
    Some(path.to_string_lossy().into_owned())
}

fn default_look() -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("dialogOpacity".into(), json!(95));
    out.insert("modalW".into(), json!(1120.0));
    out.insert("modalH".into(), json!(840.0));
    out.insert("bgPath".into(), json!(""));
    out.insert("bgOpacity".into(), json!(78));
    out.insert("bgBlur".into(), json!(0));
    out.insert("bgFit".into(), json!("fill"));
    out.insert("bgPaused".into(), json!(false));
    out.insert("accentColor".into(), json!(""));
    out.insert("textColor".into(), json!(""));
    out.insert("composerColor".into(), json!(""));
    out.insert("composerOpacity".into(), json!(100));
    out.insert("composerBorder".into(), json!(""));
    out.insert("recoveryColor".into(), json!(""));
    out.insert("recoveryOpacity".into(), json!(100));
    out.insert("rainbowTarget".into(), json!("text"));
    out.insert("showAllModes".into(), json!(false));
    out.insert("verboseStatus".into(), json!(false));
    out.insert("winDictation".into(), json!(false));
    out
}

fn build_look(map: &BTreeMap<String, String>, data_dir: &Path) -> Option<Map<String, Value>> {
    if map.keys().all(|k| !relevant(k)) {
        return None;
    }
    let mut changed = false;
    let mut out = default_look();
    let mut set = |field: &str, value: Value| {
        out.insert(field.to_owned(), value);
        changed = true;
    };
    if let Some(n) = clamp_int(map, "infinite-dialog-opacity", 0, 100) {
        set("dialogOpacity", json!(n));
    }
    if let Some(n) = clamp_int(map, "infinite-bg-opacity", 0, 100) {
        set("bgOpacity", json!(n));
    }
    if let Some(n) = clamp_int(map, "infinite-bg-blur", 0, 100) {
        set("bgBlur", json!(n));
    }
    if let Some(fit) = map.get("infinite-bg-fit") {
        set("bgFit", json!(if fit.trim() == "fit" { "fit" } else { "fill" }));
    }
    if let Some(paused) = map.get("infinite-bg-paused") {
        set("bgPaused", json!(paused.trim() == "true"));
    }
    if let Some(c) = hex_color(map, "infinite-accent-color") {
        set("accentColor", json!(c));
    }
    if let Some(c) = hex_color(map, "infinite-text-color") {
        set("textColor", json!(c));
    }
    if let Some(c) = hex_color(map, "infinite-composer-color") {
        set("composerColor", json!(c));
    }
    if let Some(n) = clamp_int(map, "infinite-composer-opacity", 0, 100) {
        set("composerOpacity", json!(n));
    }
    if let Some(c) = hex_color(map, "infinite-composer-border") {
        set("composerBorder", json!(c));
    }
    if let Some(c) = hex_color(map, "infinite-recovery-color") {
        set("recoveryColor", json!(c));
    }
    if let Some(n) = clamp_int(map, "infinite-recovery-opacity", 0, 100) {
        set("recoveryOpacity", json!(n));
    }
    if let Some(r) = map.get("infinite-rainbow") {
        set("rainbowTarget", json!(if r.trim() == "background" { "background" } else { "text" }));
    }
    if let Some(v) = map.get("opencode.infinite.advanced") {
        set("showAllModes", json!(v.trim() == "1"));
    }
    if let Some(v) = map.get("opencode.infinite.verbose") {
        set("verboseStatus", json!(v.trim() == "1"));
    }
    if let Some(v) = map.get("opencode.infinite.dictation")
        && let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(v)
    {
        set("winDictation", json!(obj.get("on").and_then(Value::as_bool).unwrap_or(false)));
    }
    if let Some(path) = decode_background(map, data_dir) {
        set("bgPath", json!(path));
    }
    changed.then_some(out)
}

fn valid_theme_id(raw: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= 128
        && raw.chars().all(|c| c.is_ascii_alphanumeric() || "-_:./@+".contains(c))
}

fn apply(conn: &mut Connection, map: &BTreeMap<String, String>, data_dir: &Path) -> Result<(), String> {
    let look_file = data_dir.join("infinite").join("infinite-look.json");
    if let Some(imported) = build_look(map, data_dir) {
        let existing = fs::read_to_string(&look_file)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| match v {
                Value::Object(m) => Some(m),
                _ => None,
            });
        let defaults = default_look();
        let (out, changed) = match existing {
            None => (imported, true),
            Some(mut current) => {
                let mut changed = false;
                for (key, value) in imported {
                    let untouched = match current.get(&key) {
                        None => true,
                        Some(cur) => match (defaults.get(&key), cur) {
                            (Some(Value::Number(d)), Value::Number(n)) => d.as_f64() == n.as_f64(),
                            (Some(d), c) => d == c,
                            (None, _) => false,
                        },
                    };
                    if untouched {
                        current.insert(key, value);
                        changed = true;
                    }
                }
                (current, changed)
            }
        };
        if changed {
            if let Some(parent) = look_file.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("create infinite dir: {e}"))?;
            }
            let body = serde_json::to_string_pretty(&Value::Object(out)).unwrap_or_default();
            fs::write(&look_file, body).map_err(|e| format!("write infinite-look.json: {e}"))?;
        }
    }

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
    let now = now_ms();

    let existing_v3: Option<String> = tx
        .query_row("SELECT value FROM state WHERE name = 'opencode.global.dat' AND key = 'settings.v3'", [], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    let mut v3: Map<String, Value> = existing_v3
        .as_deref()
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .and_then(|v| match v {
            Value::Object(m) => Some(m),
            _ => None,
        })
        .unwrap_or_default();
    let mut v3_changed = false;
    if let Some(raw) = map.get(KEY_WALL)
        && let Ok(Value::Object(wall)) = serde_json::from_str::<Value>(raw)
        && !v3.get("wall").is_some_and(Value::is_object)
    {
        v3.insert("wall".into(), Value::Object(wall));
        v3_changed = true;
    }
    if let Some(raw) = map.get(KEY_SCENE)
        && raw.len() <= MAX_SCENE_BYTES
        && serde_json::from_str::<Value>(raw).is_ok_and(|v| v.is_object())
    {
        let slot = v3.entry("ambience".to_owned()).or_insert_with(|| json!({}));
        if let Some(amb) = slot.as_object_mut()
            && !amb.get("scene").and_then(Value::as_str).is_some_and(|s| !s.is_empty())
        {
            amb.insert("scene".into(), json!(raw));
            v3_changed = true;
        }
    }
    if v3_changed {
        let text = Value::Object(v3).to_string();
        tx.execute(
            "INSERT INTO state (name, key, value, updated_at) VALUES ('opencode.global.dat', 'settings.v3', ?1, ?2) ON CONFLICT(name, key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            (&text, now),
        )
        .map_err(|e| e.to_string())?;
    }

    let existing_rs: Option<String> = tx
        .query_row("SELECT value FROM state WHERE name = 'opencode.global.dat' AND key = 'rune.settings'", [], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    let mut rs: Map<String, Value> = existing_rs
        .as_deref()
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .and_then(|v| match v {
            Value::Object(m) => Some(m),
            _ => None,
        })
        .unwrap_or_default();
    let mut rs_changed = false;
    if !rs.contains_key("appearance")
        && let Some(raw) = map.get("opencode-color-scheme")
    {
        let name = raw.trim().to_ascii_lowercase();
        if matches!(name.as_str(), "system" | "light" | "dark") {
            rs.insert("appearance".into(), json!(name));
            rs_changed = true;
        }
    }
    if !rs.contains_key("theme")
        && let Some(raw) = map.get("opencode-theme-id")
    {
        let id = raw.trim();
        if valid_theme_id(id) {
            rs.insert("theme".into(), json!(id));
            rs_changed = true;
        }
    }
    if rs_changed {
        let text = Value::Object(rs).to_string();
        tx.execute(
            "INSERT INTO state (name, key, value, updated_at) VALUES ('opencode.global.dat', 'rune.settings', ?1, ?2) ON CONFLICT(name, key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            (&text, now),
        )
        .map_err(|e| e.to_string())?;
    }

    tx.execute(
        "INSERT INTO state (name, key, value, updated_at) VALUES (?1, ?2, '1', ?3) ON CONFLICT(name, key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        (SENTINEL_NS, SENTINEL_KEY, now),
    )
    .map_err(|e| e.to_string())?;
    crate::native::boot_record::rebuild(&tx).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

fn mark_done(conn: &mut Connection) {
    let _ = (|| -> rusqlite::Result<()> {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO state (name, key, value, updated_at) VALUES (?1, ?2, '1', ?3) ON CONFLICT(name, key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            (SENTINEL_NS, SENTINEL_KEY, now_ms()),
        )?;
        tx.commit()
    })();
}

/// One-time import of the Desktop app's localStorage (background picture, look dials, animated wall,
/// colour scheme/theme, spilled ambience scene) into the Rune profile. Runs once per profile; values
/// already present in Rune are left alone.
pub(crate) fn import(conn: &mut Connection, official: &[PathBuf], data_dir: Option<&Path>, scratch_parent: &Path) {
    let done: Option<String> = conn
        .query_row("SELECT value FROM state WHERE name = ?1 AND key = ?2", [SENTINEL_NS, SENTINEL_KEY], |r| r.get(0))
        .optional()
        .ok()
        .flatten();
    if done.is_some_and(|v| v == "1") {
        return;
    }
    let Some(data_dir) = data_dir else {
        mark_done(conn);
        return;
    };
    match read_profile(official, scratch_parent) {
        Profile::NoProfile => mark_done(conn),
        Profile::Unreadable => {}
        Profile::Ready(map) => {
            if let Err(e) = apply(conn, &map, data_dir) {
                eprintln!("opencode-storage: electron localStorage import deferred: {e}");
            }
        }
    }
}
