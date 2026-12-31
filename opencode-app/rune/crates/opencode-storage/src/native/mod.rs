
mod boot;
mod dbfile;
pub(crate) mod lease;
pub mod boot_record;
pub mod import;
pub mod journal;
mod local_settings;
mod schema;
pub mod search;
pub mod seed;
pub(crate) mod sql;
mod writer;

use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

pub use boot::{BootReport, Opening};
pub use import::{ImportConfig, ImportGroup};
pub use schema::SCHEMA_VERSION;

use crate::{BootPacket, Cmd, FlushReason, FlushReport, Loaded, Storage};

pub struct StorageConfig {
    pub(crate) path: PathBuf,
    pub(crate) import: Option<ImportConfig>,
    pub(crate) official: Vec<PathBuf>,
    pub(crate) clock: fn() -> i64,
    pub(crate) early: Vec<EarlyCache>,
    pub(crate) after_claim: bool,
    pub(crate) on_packet: Option<fn()>,
}

pub(crate) struct EarlyCache {
    pub(crate) key: &'static str,
    pub(crate) version: i64,
    pub(crate) offer: Box<dyn FnOnce(Arc<[u8]>) + Send>,
}

impl StorageConfig {
    pub fn native(path: impl Into<PathBuf>, clock: fn() -> i64) -> StorageConfig {
        StorageConfig { path: path.into(), import: None, official: Vec::new(), clock, early: Vec::new(), after_claim: false, on_packet: None }
    }

    pub fn after_claim(mut self) -> StorageConfig {
        self.after_claim = true;
        self
    }

    pub fn on_packet(mut self, sent: fn()) -> StorageConfig {
        self.on_packet = Some(sent);
        self
    }

    pub fn early_cache(mut self, key: &'static str, version: i64, offer: impl FnOnce(Arc<[u8]>) + Send + 'static) -> StorageConfig {
        self.early.push(EarlyCache { key, version, offer: Box::new(offer) });
        self
    }

    pub fn import(mut self, import: ImportConfig) -> StorageConfig {
        self.import = Some(import);
        self
    }

    pub fn app(app: crate::AppStorage) -> Option<StorageConfig> {
        let data = app.data?;
        let context = opencode_servers::migration::Context { sidecar: app.sidecar, ..Default::default() };
        let mut import = ImportConfig::new(&data).context(context).groups(&app.groups);
        if let Some(updates) = app.updates {
            import = import.updates_dir(updates);
        }
        Some(StorageConfig::native(data.join("opencode.sqlite"), app.clock).import(import).official(app.official))
    }

    pub fn official(mut self, dirs: Vec<PathBuf>) -> StorageConfig {
        self.official = dirs;
        self
    }
}

impl Storage {
    pub fn open(config: StorageConfig) -> (Storage, BootReport) {
        let (storage, report, _) = boot::open(config);
        (storage, report)
    }

    pub fn open_with_boot(config: StorageConfig) -> (Storage, BootReport, BootPacket) {
        boot::open(config)
    }

    pub fn open_async(config: StorageConfig) -> Opening {
        Opening::start(config)
    }
}
pub(crate) enum Writer {
    Parked(Box<writer::Writer>),
    Running { tx: Sender<writer::Msg>, join: std::thread::JoinHandle<()> },
    Off,
}

#[derive(Default)]
pub(crate) struct Queue {
    queries: search::query::Lane,
    pub(crate) cmds: Vec<Cmd>,
    pub(crate) armed: u8,
    pub(crate) commit_queued: bool,
}

pub(crate) type SharedQueue = Arc<Mutex<Queue>>;

pub(crate) fn lock_queue(q: &SharedQueue) -> std::sync::MutexGuard<'_, Queue> {
    q.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) struct Backend {
    writer: Mutex<Writer>,
    queue: SharedQueue,
    urgent: Arc<AtomicU64>,
}

impl Backend {
    pub(crate) fn memory() -> Backend {
        Backend { writer: Mutex::new(Writer::Off), queue: SharedQueue::default(), urgent: Arc::default() }
    }

    pub(crate) fn parked(w: writer::Writer) -> Backend {
        let dirty = w.wal_dirty();
        let backend = Backend { writer: Mutex::new(Writer::Parked(Box::new(w))), queue: SharedQueue::default(), urgent: Arc::default() };
        if dirty {
            backend.sender();
        }
        backend
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Writer> {
        self.writer.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn sender(&self) -> Option<Sender<writer::Msg>> {
        let mut w = self.lock();
        match std::mem::replace(&mut *w, Writer::Off) {
            Writer::Parked(parked) => {
                let (tx, rx) = mpsc::channel();
                let queue = self.queue.clone();
                let urgent = self.urgent.clone();
                let spawned = std::thread::Builder::new().name("opencode-storage".into()).spawn(move || {
                    boot::priority(-1);
                    parked.run(rx, queue, urgent)
                });
                match spawned {
                    Ok(join) => {
                        *w = Writer::Running { tx: tx.clone(), join };
                        Some(tx)
                    }
                    Err(_) => None,
                }
            }
            Writer::Running { tx, join } => {
                *w = Writer::Running { tx: tx.clone(), join };
                Some(tx)
            }
            Writer::Off => None,
        }
    }

    pub(crate) fn send(&self, cmd: Cmd) {
        {
            let w = self.lock();
            if let Writer::Running { tx, .. } = &*w {
                if self.enqueue(cmd) {
                    tx.send(writer::Msg::Wake).ok();
                }
                return;
            }
        }
        match self.sender() {
            Some(tx) => {
                self.enqueue(cmd);
                tx.send(writer::Msg::Wake).ok();
            }
            None => answer_offline(cmd),
        }
    }

    fn enqueue(&self, cmd: Cmd) -> bool {
        let mut q = lock_queue(&self.queue);
        self.urgent.fetch_add(1, Ordering::Release);
        if matches!(cmd, Cmd::CommitSoon) {
            if q.commit_queued {
                return false;
            }
            q.commit_queued = true;
        }
        let wake = q.armed & cmd.buffer() == 0;
        q.cmds.push(cmd);
        wake
    }

    fn query(&self, q: search::query::Query) {
        let Some(tx) = self.sender() else { return q.unavailable("storage is in memory".into()) };
        lock_queue(&self.queue).queries.replace(q);
        tx.send(writer::Msg::Wake).ok();
    }

    pub(crate) fn flush(&self, reason: FlushReason, deadline: Duration) -> FlushReport {
        let started = Instant::now();
        let quit = matches!(reason, FlushReason::Quit | FlushReason::SessionEnd | FlushReason::UpdateRestart);
        let parked_work = match &*self.lock() {
            Writer::Running { .. } => true,
            Writer::Parked(w) => quit && w.wal_dirty(),
            Writer::Off => false,
        };
        if !parked_work {
            return FlushReport { clean: true, ..FlushReport::default() };
        }
        let Some(tx) = self.sender() else {
            return FlushReport { clean: false, micros: micros(started), ..FlushReport::default() };
        };
        let (reply, answer) = mpsc::sync_channel(1);
        if tx.send(writer::Msg::Flush { reason, started, reply }).is_err() {
            return FlushReport { clean: false, micros: micros(started), ..FlushReport::default() };
        }
        self.urgent.fetch_add(1, Ordering::Release);
        answer.recv_timeout(deadline).unwrap_or(FlushReport { timed_out: true, micros: micros(started), ..FlushReport::default() })
    }

    pub(crate) fn first_frame(&self, done: Option<Loaded>) {
        if let Some(tx) = self.sender() {
            tx.send(writer::Msg::FirstFrame { done }).ok();
        }
    }

    pub(crate) fn close(&self) -> FlushReport {
        let report = self.flush(FlushReason::Quit, Duration::from_secs(2));
        journal::finish(!report.timed_out && crate::write_trouble().is_none() && (report.clean || report.checkpointed));
        let w = std::mem::replace(&mut *self.lock(), Writer::Off);
        if let Writer::Running { tx, join } = w {
            tx.send(writer::Msg::Stop).ok();
            join.join().ok();
        }
        lease::release();
        report
    }
}

fn answer_offline(cmd: Cmd) {
    match cmd {
        Cmd::PluginRecord { done: Some(done), .. } => done(Ok(())),
        Cmd::Outbox { op, done } => crate::outbox::offline(op, done),
        Cmd::LoadState { done: Some(done), .. } | Cmd::LoadDocs { done: Some(done), .. } | Cmd::LoadOutbox { done: Some(done) } => done(),
        Cmd::GetBlob { done, .. } => done(None),
        Cmd::GetPreview { done, .. } => done(None),
        Cmd::GetCache { done, .. } => done(None),
        Cmd::CommitSoon => {}
        _ => {}
    }
}

pub(crate) fn micros(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_micros()).unwrap_or(u64::MAX)
}

pub(crate) fn shared(cache: crate::cache::Cache) -> Arc<Mutex<crate::cache::Cache>> {
    Arc::new(Mutex::new(cache))
}

pub fn desktop_recent_tabs(dirs: &[PathBuf]) -> Option<(serde_json::Value, serde_json::Value)> {
    seed::recent_tabs_in(dirs)
}
pub fn count_sqlite_memory() {
    #[allow(unsafe_code)]
    unsafe {
        rusqlite::ffi::sqlite3_config(9, 1 as std::ffi::c_int);
    }
}

pub fn sqlite_memory() -> (i64, i64) {
    #[allow(unsafe_code)]
    unsafe {
        (rusqlite::ffi::sqlite3_memory_used(), rusqlite::ffi::sqlite3_memory_highwater(0))
    }
}