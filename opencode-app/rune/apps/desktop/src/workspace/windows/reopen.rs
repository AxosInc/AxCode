
use std::sync::Mutex;

use serde_json::{Map, Value, json};

use super::store::Frame;
use super::{OPEN, Window, open};
use crate::App;

const NAMESPACE: &str = "rune.closedWindows";
const KEEP: usize = 10;
const BYTES: u64 = 256 << 20;
const DAY_MS: i64 = 24 * 3600 * 1000;

static BACK: Mutex<Vec<(String, Option<Frame>)>> = Mutex::new(Vec::new());

fn kept_draft(id: &str, key: &str) -> String {
    format!("{NAMESPACE}:{id}:draft:{key}")
}

fn image_bytes(doc: &str) -> u64 {
    let Ok(v) = serde_json::from_str::<Value>(doc) else { return 0 };
    v["files"].as_array().into_iter().flatten().filter(|f| f["blob"].is_object()).filter_map(|f| f["size"].as_u64()).sum()
}

impl App {
    pub(super) fn keep_closed_window(&self, frame: Option<Frame>) -> bool {
        let id = self.window.id.clone();
        if id.is_empty() || self.tabs.is_empty() {
            return false;
        }
        let rows: Map<String, Value> = crate::storage::window_rows(&id).into_iter().map(|(k, v)| (k, Value::String(v.to_string()))).collect();
        let drafts = self.draft_documents();
        let bytes: u64 = drafts.values().map(|d| image_bytes(d)).sum();
        let keys: Vec<String> = drafts.keys().cloned().collect();
        let now = *self.now_ms;
        let snapshot = json!({ "closedAt": now, "tabs": self.tabs.len(), "rows": rows, "drafts": keys, "bytes": bytes, "frame": frame.map(|f| f.to_json()) });
        crate::storage::with_storage(move |s| {
            for (k, d) in drafts {
                s.documents().set(&kept_draft(&id, &k), Some(d));
            }
            let store = s.clone();
            s.state().load(&[NAMESPACE], Some(Box::new(move || {
                store.state().set_json(NAMESPACE, &id, &snapshot);
                let mut index: Vec<String> = store.state().json(NAMESPACE, "index").unwrap_or_default();
                index.retain(|x| *x != id);
                index.insert(0, id);
                trim(&store, index, now);
                store.commit_soon();
            })));
        });
        let front = OPEN.with(|o| o.borrow().iter().filter(|w| w.id != self.window.id && w.life.saved()).max_by_key(|w| w.focused).map(|w| w.app.clone()));
        if let Some(app) = front {
            let id = self.window.id.clone();
            app.update_if(move |s, _| {
                crate::undo::offer(s, opencode_i18n::t!("rune.undo.windowClosed"), crate::undo::Undoable::Window { id });
                true
            });
        }
        true
    }
}

pub fn keep_orphans(ids: Vec<String>, now_ms: i64) {
    crate::storage::with_storage(move |s| keep_lost(s, ids, now_ms));
}

#[cfg(not(target_arch = "wasm32"))]
pub fn sweep_lost(now_ms: i64) {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let open: Vec<String> = OPEN.with(|o| o.borrow().iter().map(|w| w.id.clone()).collect());
        let mark = super::store::new_id();
        crate::storage::with_storage(move |s| {
            let listed = s.windows().ids().unwrap_or_default();
            let mut lost: Vec<String> = s.windows().stored().into_iter().filter(|id| !listed.contains(id) && !open.contains(id) && super::store::made_before(id, &mark)).collect();
            if lost.is_empty() {
                return;
            }
            lost.sort_by_key(|id| !super::store::ours(id));
            keep_lost(s, lost, now_ms);
        });
    });
}

fn keep_lost(s: &opencode_storage::Storage, ids: Vec<String>, now_ms: i64) {
    let store = s.clone();
    s.state().load(&[NAMESPACE], Some(Box::new(move || {
        let docs: Vec<String> = ids.iter().flat_map(|id| store.documents().keys(&opencode_storage::draft_document(id, ""))).collect();
        let refs: Vec<&str> = docs.iter().map(String::as_str).collect();
        let again = store.clone();
        store.documents().load(&refs, Some(Box::new(move || {
            let store = again;
            let mut index: Vec<String> = store.state().json(NAMESPACE, "index").unwrap_or_default();
            let listed = store.windows().ids().unwrap_or_default();
            for id in ids.iter().rev().filter(|id| !listed.contains(*id)) {
                let rows: Map<String, Value> = store.state().items(&opencode_storage::window_namespace(id)).unwrap_or_default().into_iter().map(|(k, v)| (k, Value::String(v.to_string()))).collect();
                let tabs = rows.get("tabs").and_then(Value::as_str).and_then(|t| serde_json::from_str::<Vec<Value>>(t).ok()).map_or(0, |t| t.len());
                if tabs > 0 {
                    let prefix = opencode_storage::draft_document(id, "");
                    let (mut keys, mut bytes) = (Vec::new(), 0u64);
                    for doc_key in store.documents().keys(&prefix) {
                        if let opencode_storage::Lookup::Ready(Some(doc)) = store.documents().get(&doc_key) {
                            let key = doc_key[prefix.len()..].to_owned();
                            bytes += image_bytes(&doc);
                            store.documents().set(&kept_draft(id, &key), Some(doc.to_string()));
                            keys.push(key);
                        }
                    }
                    let frame = store.windows().frame(id).map(|f| f.to_json());
                    store.state().set_json(NAMESPACE, id, &json!({ "closedAt": now_ms, "tabs": tabs, "rows": rows, "drafts": keys, "bytes": bytes, "frame": frame }));
                    index.retain(|x| x != id);
                    index.insert(0, id.clone());
                }
                store.windows().forget(id);
            }
            trim(&store, index, now_ms);
            store.commit_soon();
        })));
    })));
}

fn trim(store: &opencode_storage::Storage, index: Vec<String>, now_ms: i64) {
    let (mut kept, mut bytes) = (Vec::new(), 0u64);
    for id in index {
        let snapshot: Option<Value> = store.state().json(NAMESPACE, &id);
        let fresh = snapshot.as_ref().and_then(|s| s["closedAt"].as_i64()).is_some_and(|at| now_ms - at <= crate::tabs::DRAFT_DAYS * DAY_MS);
        let size = snapshot.as_ref().and_then(|s| s["bytes"].as_u64()).unwrap_or(0);
        if fresh && kept.len() < KEEP && (kept.is_empty() || bytes + size <= BYTES) {
            bytes += size;
            kept.push(id);
            continue;
        }
        for key in snapshot.iter().flat_map(|s| s["drafts"].as_array().cloned().unwrap_or_default()) {
            if let Some(key) = key.as_str() {
                store.documents().set(&kept_draft(&id, key), None);
            }
        }
        store.state().delete(NAMESPACE, &id);
    }
    store.state().set_json(NAMESPACE, "index", &kept);
}

pub fn expire(now_ms: i64) {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        crate::storage::with_storage(move |s| {
            let store = s.clone();
            s.state().load(&[NAMESPACE], Some(Box::new(move || {
                let index: Vec<String> = store.state().json(NAMESPACE, "index").unwrap_or_default();
                if !index.is_empty() {
                    trim(&store, index, now_ms);
                }
            })));
        });
    });
}

pub fn reopen(s: &App, id: &str) {
    let (id, wake) = (id.to_owned(), (*s.waker).clone());
    crate::storage::with_storage(move |st| {
        let store = st.clone();
        st.state().load(&[NAMESPACE], Some(Box::new(move || {
            let Some(snapshot) = store.state().json::<Value>(NAMESPACE, &id) else { return };
            let keys: Vec<String> = snapshot["drafts"].as_array().into_iter().flatten().filter_map(|k| k.as_str().map(str::to_owned)).collect();
            let docs: Vec<String> = keys.iter().map(|k| kept_draft(&id, k)).collect();
            let refs: Vec<&str> = docs.iter().map(String::as_str).collect();
            let again = store.clone();
            store.documents().load(&refs, Some(Box::new(move || {
                let store = again;
                let ns = opencode_storage::window_namespace(&id);
                for (k, v) in snapshot["rows"].as_object().into_iter().flatten() {
                    if let Some(v) = v.as_str() {
                        store.state().set(&ns, k, v.to_owned());
                    }
                }
                for key in &keys {
                    let kept = kept_draft(&id, key);
                    if let opencode_storage::Lookup::Ready(Some(doc)) = store.documents().get(&kept) {
                        store.documents().set(&opencode_storage::draft_document(&id, key), Some(doc.to_string()));
                    }
                    store.documents().set(&kept, None);
                }
                for (k, v) in snapshot["drafts"].as_object().into_iter().flatten() {
                    store.documents().set(&opencode_storage::draft_document(&id, k), v.as_str().map(str::to_owned));
                }
                store.state().delete(NAMESPACE, &id);
                let mut index: Vec<String> = store.state().json(NAMESPACE, "index").unwrap_or_default();
                index.retain(|x| *x != id);
                store.state().set_json(NAMESPACE, "index", &index);
                store.commit_soon();
                let frame = Frame::from_json(&snapshot["frame"]);
                BACK.lock().unwrap_or_else(|e| e.into_inner()).push((id, frame));
                if let Some(w) = wake {
                    w();
                }
            })));
        })));
    });
}

pub fn poll(s: &App) {
    let back = std::mem::take(&mut *BACK.lock().unwrap_or_else(|e| e.into_inner()));
    for (id, frame) in back {
        if OPEN.with(|o| o.borrow().iter().any(|w| w.id == id)) {
            continue;
        }
        let _ = open::open(s, Window::new(id, false), frame.and_then(open::refit), false);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn reopen_newest(s: &App) {
    let wake = (*s.waker).clone();
    crate::storage::with_storage(move |st| {
        let store = st.clone();
        st.state().load(&[NAMESPACE], Some(Box::new(move || {
            let index: Vec<String> = store.state().json(NAMESPACE, "index").unwrap_or_default();
            if let Some(id) = index.first() {
                BACK_ASK.lock().unwrap_or_else(|e| e.into_inner()).push(id.clone());
                if let Some(w) = wake {
                    w();
                }
            }
        })));
    });
}

static BACK_ASK: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn poll_asked(s: &App) {
    let asked = std::mem::take(&mut *BACK_ASK.lock().unwrap_or_else(|e| e.into_inner()));
    for id in asked {
        reopen(s, &id);
    }
}