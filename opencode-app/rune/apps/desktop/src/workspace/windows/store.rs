
use serde_json::Value;

use super::Window;

pub use opencode_storage::WindowFrame as Frame;

pub fn saved_ids() -> Option<Vec<String>> {
    crate::storage::window_ids()
}

pub fn save_ids(ids: &[String]) {
    crate::storage::save_window_ids(ids);
}

pub fn new_id() -> String {
    let id = opencode_kit::client::session_id();
    id.strip_prefix("ses_").unwrap_or(&id).to_owned()
}

pub fn launch_ids() -> (Vec<String>, bool) {
    let saved = saved_ids();
    let mut ids = saved.clone().unwrap_or_default();
    if saved.is_some() && ids.is_empty() {
        let mut left = orphaned();
        if let Some(at) = left.iter().position(|(_, tabs)| *tabs > 0) {
            ids.push(left.remove(at).0);
            rune::marks::mark("window.adopted");
        }
        if !left.is_empty() {
            super::reopen::keep_orphans(left.into_iter().map(|(id, _)| id).collect(), crate::wall_ms());
        }
    }
    if ids.is_empty() {
        ids.push(new_id());
    }
    if saved.as_ref() != Some(&ids) {
        save_ids(&ids);
    }
    (ids, saved.is_none())
}

fn orphaned() -> Vec<(String, usize)> {
    let Some(boot) = crate::storage::boot_packet() else { return Vec::new() };
    let mut names = boot.window_namespaces();
    names.sort_unstable();
    names.dedup();
    let mut windows: Vec<(String, usize)> = names
        .into_iter()
        .filter_map(|name| {
            let id = name.strip_prefix("opencode.window.")?.strip_suffix(".dat")?;
            let tabs = boot.state(name, "tabs").and_then(|t| serde_json::from_str::<Vec<Value>>(t).ok()).map_or(0, |t| t.len());
            Some((id.to_owned(), tabs))
        })
        .collect();
    windows.sort_by_key(|(id, _)| !ours(id));
    windows
}

pub(super) fn ours(id: &str) -> bool {
    id.len() == 26 && id.as_bytes()[..12].iter().all(u8::is_ascii_hexdigit)
}

pub(super) fn made_before(id: &str, mark: &str) -> bool {
    !ours(id) || id > mark
}

fn namespace(w: &Window) -> String {
    opencode_storage::window_namespace(&w.id)
}

pub fn save(w: &Window, key: &str, value: &Value) {
    if w.id.is_empty() {
        return;
    }
    match value {
        Value::Null => crate::storage::delete(&namespace(w), key),
        v => crate::storage::set_json(&namespace(w), key, v),
    }
}

pub fn forget(id: &str) {
    crate::storage::forget_window(id);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_frame(id: &str) -> Option<Frame> {
    crate::storage::frame(id)
}

const LAYOUT: &str = "rune.layout";

pub fn load_layout(id: &str) -> Option<rune::LayoutSeed> {
    if id.is_empty() || rune::env::var("OPENCODE_RUNE_LAYOUT_SEED").is_some_and(|v| v == "off") {
        return None;
    }
    let v = crate::storage::json(&opencode_storage::window_namespace(id), LAYOUT)?;
    let floats = |v: &Value| v.as_array()?.iter().map(|n| n.as_f64().map(|n| n as f32)).collect::<Option<Vec<f32>>>();
    let &[w, h, scale, zoom] = floats(v.get("view")?)?.as_slice() else { return None };
    let rects = v
        .get("rects")?
        .as_object()?
        .iter()
        .map(|(key, rect)| {
            if rect.is_null() {
                return Some((key.clone(), None));
            }
            let &[x, y, w, h] = floats(rect)?.as_slice() else { return None };
            Some((key.clone(), Some([x, y, w, h])))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(rune::LayoutSeed { viewport: [w, h], scale, zoom, rects })
}

pub fn save_layout(id: &str, seed: &rune::LayoutSeed) {
    if id.is_empty() {
        return;
    }
    let rects: serde_json::Map<String, Value> = seed.rects.iter().map(|(key, rect)| (key.clone(), rect.map_or(Value::Null, |r| serde_json::json!(r)))).collect();
    let value = serde_json::json!({ "view": [seed.viewport[0], seed.viewport[1], seed.scale, seed.zoom], "rects": rects });
    crate::storage::set_json(&opencode_storage::window_namespace(id), LAYOUT, &value);
}

pub fn save_frame(id: &str, frame: Frame) {
    crate::storage::set_frame(id, frame);
}

#[cfg(target_os = "linux")]
const APPEARANCE: &str = "rune.appearance";

#[cfg(target_os = "linux")]
pub fn load_appearance() -> Option<rune::Appearance> {
    let v = crate::storage::json("opencode.global.dat", APPEARANCE)?;
    Some(rune::Appearance { dark: v.get("dark")?.as_bool(), reduced_motion: v.get("reducedMotion")?.as_bool()? })
}

#[cfg(target_os = "linux")]
pub fn save_appearance(seen: rune::Appearance) {
    crate::storage::set_json("opencode.global.dat", APPEARANCE, &serde_json::json!({ "dark": seen.dark, "reducedMotion": seen.reduced_motion }));
}