
mod boot_packet;
pub mod cache;
pub mod chunk;
pub mod machine;
pub mod model;
mod outbox;
mod plugins;
mod stores;

pub mod journal {
    #[cfg(not(target_arch = "wasm32"))]
    pub use crate::native::journal::{is_draft_key, latest, record};

    #[cfg(target_arch = "wasm32")]
    pub fn record(_key: &str, _text: Option<&str>) -> u64 {
        0
    }

    #[cfg(target_arch = "wasm32")]
    pub fn latest(_key: &str) -> u64 {
        0
    }

    #[cfg(target_arch = "wasm32")]
    pub fn is_draft_key(key: &str) -> bool {
        key.starts_with("opencode.window.") && key.contains(".dat:draft:")
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub mod native;
#[cfg(target_arch = "wasm32")]
pub mod web;

use std::sync::{Arc, Mutex, MutexGuard};

pub use boot_packet::{BootPacket, BootSource};
pub use cache::Lookup;
pub use model::{FlushReason, FlushReport, ImportGroup, OutboxAttachment, OutboxRow, WindowFrame};
pub use outbox::{OutboxBuild, OutboxEntry, OutboxPut, OutboxRead, OutboxStore, OutboxUpdate};
pub use plugins::{HOST_KEY_PREFIX, PluginRecord, PluginStore};
pub use stores::{CacheStore, DocumentStore, PreviewStore, StateStore, WindowStore};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteTrouble {
    DiskFull,
    Failed(String),
}

static TROUBLE: Mutex<Option<WriteTrouble>> = Mutex::new(None);

pub fn write_trouble() -> Option<WriteTrouble> {
    TROUBLE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
}

pub fn holds_profile() -> Option<bool> {
    #[cfg(not(target_arch = "wasm32"))]
    return native::lease::holds();
    #[cfg(target_arch = "wasm32")]
    Some(true)
}

pub fn held_by_another_copy() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    return native::lease::held_by_copy();
    #[cfg(target_arch = "wasm32")]
    false
}

pub const IN_USE: &str = "another copy of OpenCode has this profile open";

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn note_write(error: Option<(String, bool)>) {
    *TROUBLE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = error.map(|(why, full)| if full { WriteTrouble::DiskFull } else { WriteTrouble::Failed(why) });
}

#[cfg(not(target_arch = "wasm32"))]
use native::Backend;
#[cfg(not(target_arch = "wasm32"))]
pub use native::{BootReport, Opening, StorageConfig, count_sqlite_memory, desktop_recent_tabs, sqlite_memory};
#[cfg(target_arch = "wasm32")]
use web::Backend;
#[cfg(target_arch = "wasm32")]
pub use web::{BootReport, Opening, StorageConfig, desktop_recent_tabs};

pub struct AppStorage {
    pub data: Option<std::path::PathBuf>,
    pub updates: Option<std::path::PathBuf>,
    pub official: Vec<std::path::PathBuf>,
    pub sidecar: Vec<String>,
    pub groups: Vec<ImportGroup>,
    pub clock: fn() -> i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageError(pub String);

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub type Done = Box<dyn FnOnce(Result<(), StorageError>) + Send>;
pub type PreviewRead = Box<dyn FnOnce(Option<(i64, Vec<u8>)>) + Send>;
pub type Loaded = Box<dyn FnOnce() + Send>;

pub const BOOT_NAMESPACES: [&str; 7] = ["opencode.settings", "opencode.global.dat", "plugin.file", "plugin.browser", "plugin.updater", "rune.dev", "rune.plugins"];

pub fn is_boot_namespace(name: &str) -> bool {
    BOOT_NAMESPACES.contains(&name) || name.starts_with("opencode.window.")
}

pub const LAZY_PLUGIN_NAMESPACES: [&str; 1] = ["plugin.terminal"];

pub fn is_lazy_plugin_namespace(name: &str) -> bool {
    LAZY_PLUGIN_NAMESPACES.contains(&name)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn in_boot_record(name: &str, key: &str) -> bool {
    is_boot_namespace(name)
        || (name.starts_with("plugin.")
            && !is_lazy_plugin_namespace(name)
            && !key.starts_with(HOST_KEY_PREFIX))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn boot_state_query() -> &'static str {
    static SQL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SQL.get_or_init(|| {
        let names: Vec<String> = BOOT_NAMESPACES.iter().map(|n| format!("'{n}'")).collect();
        format!("SELECT name, key, value FROM state WHERE name IN ({}) OR (name >= 'opencode.window.' AND name < 'opencode.window/')", names.join(", "))
    })
}

pub fn window_namespace(window_id: &str) -> String {
    let safe: String = window_id.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '-' }).collect();
    format!("opencode.window.{}.dat", if safe.is_empty() { "browser" } else { &safe })
}

pub fn draft_document(window_id: &str, tab_key: &str) -> String {
    format!("{}:draft:{tab_key}", window_namespace(window_id))
}

pub fn plugin_namespace(plugin_id: &str) -> String {
    format!("plugin.{plugin_id}")
}

pub const PROMPT_HISTORY_DOCUMENT: &str = "opencode.global.dat:prompt-history.v1";

pub(crate) use outbox::OutboxOp;

pub(crate) enum Cmd {
    State { name: String, key: String, value: Option<Arc<str>> },
    ClearState { name: String },
    Doc {
        key: String,
        value: Option<Arc<str>>,
        #[cfg(not(target_arch = "wasm32"))]
        rev: u64,
    },
    Blob { id: String, data: Arc<[u8]> },
    Window { id: String, frame: Option<WindowFrame> },
    PluginRecord { id: String, record: PluginRecord, done: Option<Done> },
    Outbox { op: OutboxOp, done: Option<Done> },
    LoadState { names: Vec<String>, done: Option<Loaded> },
    LoadDocs { keys: Vec<String>, done: Option<Loaded> },
    LoadOutbox { done: Option<Loaded> },
    GetBlob { id: String, done: Box<dyn FnOnce(Option<Vec<u8>>) + Send> },
    Preview { server: String, session: String, value: Option<(i64, Arc<[u8]>)> },
    GetPreview { server: String, session: String, done: PreviewRead },
    Cache { key: String, value: Option<(i64, Arc<[u8]>)> },
    GetCache { key: String, version: i64, done: Box<dyn FnOnce(Option<Vec<u8>>) + Send> },
    CommitSoon,
}

pub(crate) const BUFFER_STATE: u8 = 1;
pub(crate) const BUFFER_DOCS: u8 = 2;
pub(crate) const BUFFER_WINDOWS: u8 = 4;
pub(crate) const BUFFER_PREVIEWS: u8 = 8;
pub(crate) const BUFFER_CACHES: u8 = 16;

impl Cmd {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn buffer(&self) -> u8 {
        match self {
            Cmd::State { .. } => BUFFER_STATE,
            Cmd::Doc { .. } => BUFFER_DOCS,
            Cmd::Window { .. } => BUFFER_WINDOWS,
            Cmd::Preview { .. } => BUFFER_PREVIEWS,
            Cmd::Cache { .. } => BUFFER_CACHES,
            _ => 0,
        }
    }
}

#[derive(Clone)]
pub struct Storage {
    inner: Arc<Inner>,
}

pub(crate) struct Inner {
    pub(crate) cache: Arc<Mutex<cache::Cache>>,
    pub(crate) backend: Backend,
}

impl Storage {
    pub fn memory() -> Storage {
        let cache = Arc::new(Mutex::new(cache::Cache { complete: true, outbox: cache::OutboxCache::Loaded(Default::default()), ..Default::default() }));
        Storage { inner: Arc::new(Inner { backend: Backend::memory(), cache }) }
    }

    pub(crate) fn from_parts(cache: Arc<Mutex<cache::Cache>>, backend: Backend) -> Storage {
        Storage { inner: Arc::new(Inner { cache, backend }) }
    }

    pub fn state(&self) -> StateStore<'_> {
        StateStore { storage: self }
    }

    pub fn documents(&self) -> DocumentStore<'_> {
        DocumentStore { storage: self }
    }

    pub fn windows(&self) -> WindowStore<'_> {
        WindowStore { storage: self }
    }

    pub fn plugins(&self) -> PluginStore<'_> {
        PluginStore { storage: self }
    }

    pub fn outbox(&self) -> OutboxStore<'_> {
        OutboxStore { storage: self }
    }

    pub fn previews(&self) -> PreviewStore<'_> {
        PreviewStore { storage: self }
    }

    pub fn caches(&self) -> CacheStore<'_> {
        CacheStore { storage: self }
    }

    pub fn flush(&self, reason: FlushReason, deadline: std::time::Duration) -> FlushReport {
        self.inner.backend.flush(reason, deadline)
    }

    pub fn commit_soon(&self) {
        self.send(Cmd::CommitSoon);
    }

    pub fn first_frame_presented(&self, done: Option<Loaded>) {
        self.inner.backend.first_frame(done);
    }

    pub fn close(&self) -> FlushReport {
        self.inner.backend.close()
    }

    pub(crate) fn cache(&self) -> MutexGuard<'_, cache::Cache> {
        self.inner.cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn send(&self, cmd: Cmd) {
        self.inner.backend.send(cmd);
    }
}

pub type StorageOp = Box<dyn FnOnce(&Storage) + Send>;

static RUNNER: std::sync::OnceLock<fn(StorageOp)> = std::sync::OnceLock::new();

pub fn configure_runner(run: fn(StorageOp)) {
    RUNNER.get_or_init(|| run);
}

pub fn with_storage(op: StorageOp) {
    if let Some(run) = RUNNER.get() {
        run(op);
    }
}