
use std::sync::{Arc, OnceLock};

use serde_json::{Map, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocLookup {
    Ready(Option<Arc<str>>),
    Pending,
}

#[derive(Clone, Copy)]
pub struct StoragePort {
    pub is_ready: fn() -> bool,
    pub attended: fn() -> bool,
    pub read_json: fn(namespace: &str, key: &str) -> Option<Value>,
    pub write_json: fn(namespace: &str, key: &str, value: &Value),
    pub delete: fn(namespace: &str, key: &str),
    pub doc: fn(key: &str) -> DocLookup,
    pub load_docs: fn(keys: &[&str], done: Box<dyn FnOnce() + Send>),
    pub set_doc: fn(key: &str, value: Option<String>),
    pub hand_off_doc: fn(key: &str) -> u64,
}

fn noop_bool() -> bool {
    false
}

fn noop_read_json(_: &str, _: &str) -> Option<Value> {
    None
}

fn noop_write_json(_: &str, _: &str, _: &Value) {}

fn noop_delete(_: &str, _: &str) {}

fn noop_doc(_: &str) -> DocLookup {
    DocLookup::Ready(None)
}

fn noop_load_docs(_: &[&str], _: Box<dyn FnOnce() + Send>) {}

fn noop_set_doc(_: &str, _: Option<String>) {}

fn noop_hand_off_doc(_: &str) -> u64 {
    0
}

impl StoragePort {
    pub const fn noop() -> Self {
        Self {
            is_ready: noop_bool,
            attended: noop_bool,
            read_json: noop_read_json,
            write_json: noop_write_json,
            delete: noop_delete,
            doc: noop_doc,
            load_docs: noop_load_docs,
            set_doc: noop_set_doc,
            hand_off_doc: noop_hand_off_doc,
        }
    }
}

impl Default for StoragePort {
    fn default() -> Self {
        Self::noop()
    }
}

static PORT: OnceLock<StoragePort> = OnceLock::new();

pub fn configure(port: StoragePort) {
    PORT.get_or_init(|| port);
}

pub fn port() -> Option<&'static StoragePort> {
    PORT.get()
}

pub fn is_configured() -> bool {
    PORT.get().is_some()
}

pub fn is_ready() -> bool {
    PORT.get().is_some_and(|p| (p.is_ready)())
}

pub fn attended() -> bool {
    PORT.get().is_some_and(|p| (p.attended)())
}

pub fn read_json(namespace: &str, key: &str) -> Option<Value> {
    PORT.get().and_then(|p| (p.read_json)(namespace, key))
}

pub fn write_json(namespace: &str, key: &str, value: &Value) {
    if let Some(p) = PORT.get() {
        (p.write_json)(namespace, key, value);
    }
}

pub fn update_json(namespace: &str, key: &str, f: impl FnOnce(&mut Map<String, Value>)) {
    let Some(p) = PORT.get() else { return };
    let before = (p.read_json)(namespace, key)
        .filter(Value::is_object)
        .unwrap_or_else(|| Value::Object(Map::new()));
    let mut after = before.clone();
    if let Some(map) = after.as_object_mut() {
        f(map);
    }
    if after != before {
        (p.write_json)(namespace, key, &after);
    }
}

pub fn delete(namespace: &str, key: &str) {
    if let Some(p) = PORT.get() {
        (p.delete)(namespace, key);
    }
}

pub fn doc(key: &str) -> DocLookup {
    PORT.get().map_or(DocLookup::Ready(None), |p| (p.doc)(key))
}

pub fn load_docs(keys: &[&str], done: Box<dyn FnOnce() + Send>) {
    if let Some(p) = PORT.get() {
        (p.load_docs)(keys, done);
    }
}

pub fn load_docs_wake(keys: &[&str], waker: Option<rune::Waker>) {
    let Some(p) = PORT.get() else { return };
    let done: Box<dyn FnOnce() + Send> = match waker {
        Some(w) => Box::new(move || w()),
        None => Box::new(|| {}),
    };
    (p.load_docs)(keys, done);
}

pub fn set_doc(key: &str, value: Option<String>) {
    if let Some(p) = PORT.get() {
        (p.set_doc)(key, value);
    }
}

pub fn hand_off_doc(key: &str) -> u64 {
    PORT.get().map_or(0, |p| (p.hand_off_doc)(key))
}