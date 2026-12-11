
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use rusqlite::Connection;

use super::boot_record::{self, BootPacket, BootSource, FastBoot};
use super::import::{self, ImportSummary};
use super::writer::OpenJournal;
use super::{Backend, StorageConfig, journal, writer};

mod damaged;
mod owed;
mod profile;
mod sqlite;
use damaged::{adopt_shown, damaged, keep_damaged};
use owed::{Owe, attach_journal, owned_journal};
use sqlite::{Lock, stage_b};
use crate::cache::{Cache, OutboxCache};
use crate::Storage;

#[derive(Clone, Debug, Default)]
pub struct BootReport {
    pub started: Option<Instant>,
    pub stage_a_ns: u64,
    pub boot_source: BootSource,
    pub boot_bytes: usize,
    pub plugin_bytes: usize,
    pub raw_read_ns: u64,
    pub decode_ns: u64,
    pub raw_miss: Option<&'static str>,
    pub created: bool,
    pub error: Option<String>,
    pub busy_retries: u32,
    pub early_cache_ns: u64,
    pub early_cache_bytes: usize,
    pub open_ns: u64,
    pub pragma_ns: u64,
    pub schema_ns: u64,
    pub import_ns: u64,
    pub read_ns: u64,
    pub total_ns: u64,
    pub state_rows: usize,
    pub value_bytes: usize,
    pub document_keys: usize,
    pub documents: usize,
    pub windows: usize,
    pub plugins: usize,
    pub migrated: Vec<&'static str>,
    pub import: ImportSummary,
    pub journal_ns: u64,
    pub journal_reserved: bool,
    pub journal_recovered: usize,
    pub journal_written: usize,
    pub journal_replayed: bool,
    pub journal_error: Option<String>,
    pub damaged: Option<std::path::PathBuf>,
}

const BUSY_TRIES: u32 = 6;

fn is_busy(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::SqliteFailure(f, _) if matches!(f.code, rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked))
}

fn ns(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

pub(super) fn open(config: StorageConfig) -> (Storage, BootReport, BootPacket) {
    let (tx, rx) = mpsc::channel();
    let gate = Gate { go: None, wanted: Arc::new(std::sync::atomic::AtomicBool::new(true)) };
    let (storage, report) = run(
        config,
        &|p| {
            tx.send(p).ok();
        },
        &gate,
    );
    (storage, report, rx.try_recv().unwrap_or_default())
}

pub struct Opening {
    boot: Receiver<BootPacket>,
    join: Option<std::thread::JoinHandle<(Storage, BootReport)>>,
    go: Option<mpsc::Sender<()>>,
    wanted: Arc<std::sync::atomic::AtomicBool>,
}

impl Opening {
    pub(super) fn start(config: StorageConfig) -> Opening {
        if journal::SUPPORTED {
            journal::pending();
        }
        let (tx, boot) = mpsc::channel();
        let (go, gate) = match config.after_claim {
            true => {
                let (go, rx) = mpsc::channel();
                (Some(go), Gate { go: Some(rx), ..Gate::default() })
            }
            false => (None, Gate::default()),
        };
        let wanted = gate.wanted.clone();
        let on_packet = config.on_packet;
        let join = std::thread::Builder::new()
            .name("opencode-storage-open".into())
            .spawn(move || {
                priority(1);
                run(
                    config,
                    &|p| {
                        if let Some(sent) = on_packet {
                            sent();
                        }
                        tx.send(p).ok();
                        priority(-1);
                    },
                    &gate,
                )
            })
            .ok();
        Opening { boot, join, go, wanted }
    }

    pub fn boot(&self) -> BootPacket {
        self.wanted.store(true, std::sync::atomic::Ordering::Release);
        self.boot.recv().unwrap_or_default()
    }

    pub fn proceed(&self) {
        if let Some(go) = &self.go {
            go.send(()).ok();
        }
    }

    pub fn try_storage(&mut self) -> Option<(Storage, BootReport)> {
        if !self.join.as_ref().is_some_and(std::thread::JoinHandle::is_finished) {
            return None;
        }
        self.join.take().and_then(|j| j.join().ok())
    }

    pub fn storage(self) -> (Storage, BootReport) {
        self.join.and_then(|j| j.join().ok()).unwrap_or_else(|| (Storage::memory(), BootReport { error: Some("the open thread didn't run".into()), ..BootReport::default() }))
    }
}

#[allow(unsafe_code)]
pub(super) fn priority(level: i32) {
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::System::Threading::SetThreadPriority(windows_sys::Win32::System::Threading::GetCurrentThread(), level);
    }
    #[cfg(not(windows))]
    let _ = level;
}

fn run(mut config: StorageConfig, send: &dyn Fn(BootPacket), gate: &Gate) -> (Storage, BootReport) {
    let t0 = Instant::now();
    let mut early = std::mem::take(&mut config.early);
    let mut report = BootReport { started: Some(t0), ..BootReport::default() };
    let mut packet: Option<BootPacket> = None;
    let mut held: Option<BootPacket> = None;
    let mut owe = Owe { want_journal: true, ..Owe::default() };
    match boot_record::read_raw(&config.path) {
        FastBoot::Record(bytes) => {
            report.raw_read_ns = ns(t0);
            let t = Instant::now();
            report.boot_bytes = bytes.len();
            match BootPacket::parse(bytes) {
                Some(mut p) => {
                    report.decode_ns = ns(t);
                    report.boot_source = BootSource::Raw;
                    report.plugin_bytes = p.plugin_bytes();
                    p.source = BootSource::Raw;
                    p.read_ns = report.raw_read_ns;
                    p.decode_ns = report.decode_ns;
                    report.stage_a_ns = ns(t0);
                    owe.hint = owned_journal(&p);
                    if owe.hint.is_some() || profile::relaunch() {
                        owe.packet = Some(p);
                    } else {
                        packet = Some(p.clone());
                        send(p);
                    }
                }
                None => report.raw_miss = Some("torn record"),
            }
        }
        FastBoot::Checkpointed(bytes) => {
            report.raw_miss = Some("the WAL holds frames");
            held = BootPacket::parse(bytes).map(|mut p| {
                p.source = BootSource::Checkpoint;
                p
            });
            owe.hint = held.as_ref().and_then(owned_journal);
        }
        FastBoot::Denied => {
            report.raw_miss = Some("another process holds the file");
            held = Some(BootPacket::held_empty());
        }
        FastBoot::UseSqlite(why) if why == "no database file" && no_legacy_files(&config) => {
            report.raw_miss = Some(why);
            let collected = config.import.as_ref().map(|import| super::seed::collect(&config.official, &config.path.parent().map_or_else(|| import.dir.clone(), std::path::Path::to_path_buf)));
            rune::marks::mark("storage.seed.read");
            let p = collected.as_ref().and_then(super::seed::Collected::packet).unwrap_or_default();
            owe.seed = collected;
            report.boot_bytes = p.len();
            report.plugin_bytes = p.plugin_bytes();
            report.stage_a_ns = ns(t0);
            packet = Some(p.clone());
            send(p);
        }
        FastBoot::UseSqlite(why) => report.raw_miss = Some(why),
    }
    if !gate.wait() {
        if let Some(p) = owe.packet.take() {
            send(p);
        }
        journal::decided();
        return (Storage::memory(), report);
    }
    match profile::hold(&config, &mut report, t0, send, &mut owe, &mut packet, &mut held) {
        profile::Hold::Go => {}
        profile::Hold::Memory(why) => return profile::in_memory(&mut report, t0, send, &mut owe, packet, held, why),
    }
    if let Some(mut p) = owe.packet.take() {
        if journal::SUPPORTED
            && p.source == BootSource::Raw
            && let Some(loc) = owe.hint.take()
            && attach_journal(&config, &mut report, &mut owe, &loc, false)
        {
            p.apply_journal(&owe.recovered);
            journal::decided();
        }
        report.stage_a_ns = ns(t0);
        packet = Some(p.clone());
        send(p);
    }
    let mut result = match held.take() {
        Some(fallback) => held_open(&config, &mut report, t0, send, &mut owe, &mut early, gate, fallback, &mut packet),
        None => stage_b(&config, &mut report, t0, if packet.is_some() { None } else { Some(send) }, &mut owe, &mut early, Lock::Wait),
    };
    if let Some(p) = owe.sent.take().or_else(|| owe.packet.take().inspect(|p| send(p.clone()))) {
        packet = Some(p);
    }
    let mut tries = 1;
    while tries < if packet.is_some() { BUSY_TRIES } else { 2 } && result.as_ref().is_err_and(|e| is_held(e, &config)) {
        tries += 1;
        report.busy_retries += 1;
        result = stage_b(&config, &mut report, t0, if packet.is_some() { None } else { Some(send) }, &mut owe, &mut early, Lock::Wait);
        if let Some(p) = owe.sent.take() {
            packet = Some(p);
        }
    }
    if result.as_ref().is_err_and(|e| !is_held(e, &config)) && damaged(&config.path) {
        journal::abandon();
        report.journal_replayed = false;
        match keep_damaged(&config.path, (config.clock)()) {
            Ok(kept) => {
                eprintln!("opencode-storage: the database was damaged; kept as {} and started a new one", kept.display());
                report.damaged = Some(kept);
                result = stage_b(&config, &mut report, t0, if packet.is_some() { None } else { Some(send) }, &mut owe, &mut early, Lock::Wait);
                if let Some(p) = owe.sent.take() {
                    packet = Some(p);
                }
                if let (Ok((conn, cache, _)), Some(p)) = (&mut result, &packet)
                    && p.source == BootSource::Raw
                {
                    match adopt_shown(conn, p, (config.clock)()) {
                        Ok(()) => p.fill_cache(cache),
                        Err(e) => eprintln!("opencode-storage: couldn't keep what the damaged file showed ({e})"),
                    }
                }
            }
            Err(e) => eprintln!("opencode-storage: the database is damaged and couldn't be moved aside ({e})"),
        }
    }
    if let (Ok((conn, ..)), Some(p)) = (&result, &packet)
        && p.source.held()
        && !shows_the_same(conn, p)
    {
        result = Err(rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY), Some("the saved state changed while another process held it".into())));
    }
    report.total_ns = ns(t0);
    if owe.journal != OpenJournal::Owed || result.is_err() { journal::decided(); }
    match result {
        Ok((conn, cache, deferred)) => {
            let cache = super::shared(cache);
            let wal_dirty = report.boot_source != BootSource::Raw
                || boot_record::wal_len(&std::path::PathBuf::from(format!("{}-wal", config.path.display()))) > 0;
            let w = writer::Writer::new(conn, cache.clone(), config.clock, deferred, wal_dirty, owe.journal, report.created);
            (Storage::from_parts(cache, Backend::parked(w)), report)
        }
        Err(e) => {
            report.error = Some(e.to_string());
            report.journal_replayed = false;
            let mut cache = crate::cache::Cache { complete: true, outbox: OutboxCache::Loaded(BTreeMap::new()), ..Default::default() };
            match &packet {
                Some(p) => p.fill_cache(&mut cache),
                None => {
                    if let Some(import) = config.import.as_ref().filter(|_| !config.path.exists()) {
                        import::hydrate_memory(&mut cache, import);
                    }
                    send(boot_record::from_cache(&cache));
                }
            }
            eprintln!("opencode-storage: the database couldn't open ({}); this run keeps its changes in memory", report.error.as_deref().unwrap_or_default());
            (Storage::from_parts(super::shared(cache), Backend::memory()), report)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn held_open(
    config: &StorageConfig,
    report: &mut BootReport,
    t0: Instant,
    send: &dyn Fn(BootPacket),
    owe: &mut Owe,
    early: &mut Vec<super::EarlyCache>,
    gate: &Gate,
    fallback: BootPacket,
    packet: &mut Option<BootPacket>,
) -> rusqlite::Result<(Connection, Cache, import::Deferred)> {
    loop {
        if fallback.source == BootSource::Checkpoint {
            let result = stage_b(config, report, t0, Some(send), owe, early, Lock::Probe);
            if result.as_ref().is_ok() || result.as_ref().is_err_and(|e| !is_held(e, config)) {
                return result;
            }
        }
        if gate.wanted() || t0.elapsed() > HELD_GRACE {
            report.boot_source = fallback.source;
            report.boot_bytes = fallback.len();
            report.stage_a_ns = ns(t0);
            *packet = Some(fallback.clone());
            send(fallback);
            owe.want_journal = false;
            journal::decided();
            return stage_b(config, report, t0, None, owe, early, Lock::Wait);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

fn shows_the_same(conn: &Connection, shown: &BootPacket) -> bool {
    let fresh = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)
        .and_then(|tx| {
            boot_record::rebuild(&tx)?;
            tx.commit()
        })
        .and_then(|()| boot_record::from_sqlite(conn));
    match fresh {
        Ok(Some(bytes)) => BootPacket::parse(bytes).is_some_and(|p| p.shown_entries().eq(shown.shown_entries())),
        _ => false,
    }
}

fn no_legacy_files(config: &StorageConfig) -> bool {
    config.import.as_ref().is_none_or(|i| import::shapes::scan(i).is_empty())
}

fn is_held(e: &rusqlite::Error, config: &StorageConfig) -> bool {
    is_busy(e) || (matches!(e, rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::CannotOpen) && config.path.exists())
}

const HELD_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

#[derive(Default)]
pub(crate) struct Gate {
    go: Option<Receiver<()>>,
    wanted: Arc<std::sync::atomic::AtomicBool>,
}

impl Gate {
    fn wait(&self) -> bool {
        self.go.as_ref().is_none_or(|go| go.recv().is_ok())
    }

    fn wanted(&self) -> bool {
        self.wanted.load(std::sync::atomic::Ordering::Acquire)
    }
}