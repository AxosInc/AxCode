
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use rusqlite::{Connection, OpenFlags};

use super::owed::{Owe, attach_journal, record_owns_journal};
use super::{BootReport, ns};
use crate::cache::{Cache, Doc, Namespace, OutboxCache};
use crate::native::boot_record::{self, BootPacket, BootSource};
use crate::native::import;
use crate::native::schema::{self, FLAG_BITS, FLAG_BOOT_PAGE2, FLAG_MASK, FLAG_SEED_SETTLED, ImportGroup, SCHEMA_VERSION};
use crate::native::writer::OpenJournal;
use crate::native::{EarlyCache, StorageConfig, journal, sql};
use crate::WindowFrame;

const MMAP_SIZE: i64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Lock {
    Wait,
    Probe,
}

pub(super) fn stage_b(
    config: &StorageConfig,
    report: &mut BootReport,
    t0: Instant,
    mut send: Option<&dyn Fn(BootPacket)>,
    owe: &mut Owe,
    early: &mut Vec<EarlyCache>,
    lock: Lock,
) -> rusqlite::Result<(Connection, Cache, import::Deferred)> {
    let mut at = Instant::now();
    let lap = |at: &mut Instant| {
        let n = ns(*at);
        *at = Instant::now();
        n
    };
    let (mut conn, mut created) = connect(&config.path)?;
    report.open_ns = lap(&mut at);
    if lock == Lock::Probe {
        conn.busy_timeout(std::time::Duration::ZERO)?;
    }
    configure(&conn, lock == Lock::Wait)?;
    report.pragma_ns = lap(&mut at);
    let mut version = schema::user_version(&conn)?;
    if version == 0 && !created {
        drop(conn);
        for suffix in ["", "-wal", "-shm"] {
            std::fs::remove_file(format!("{}{suffix}", config.path.display())).ok();
        }
        (conn, created) = connect(&config.path)?;
        configure(&conn, lock == Lock::Wait)?;
        version = 0;
    }
    report.created = created;
    if lock == Lock::Probe {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
    }
    let mut flags = version & FLAG_MASK;
    if version >> FLAG_BITS > SCHEMA_VERSION {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let new = version >> FLAG_BITS < schema::BASE_SCHEMA;
    rune::marks::mark("storage.sqlite");
    if new {
        conn.execute_batch("PRAGMA journal_mode = OFF")?;
    }
    if owe.want_journal && journal::SUPPORTED && !journal::attached() {
        owe.journal = OpenJournal::Settled;
        let hinted = owe.hint.take().is_some_and(|loc| journal::row_ok(&conn, &loc) && attach_journal(config, report, owe, &loc, false));
        let existing = if hinted { None } else { journal::location(&conn)? };
        if !hinted && !new && existing.is_none() && !schema::upgrade_existing() {
            report.journal_error = Some("off for profiles made before it (RUNE_STORAGE_V2)".into());
        } else if !hinted {
            if let Some(loc) = existing.as_ref().filter(|_| !new)
                && !journal::current(&conn, record_owns_journal(&conn, loc.instance))
            {
                conn.execute_batch("DELETE FROM journal_meta")?;
            }
            let t = Instant::now();
            if !new && journal::kept(&conn)?.is_none() {
                owe.journal = OpenJournal::Owed;
                rune::marks::mark("journal.owed");
            } else {
                match journal::provision(&conn, &config.path, config.clock) {
                    Ok((loc, fresh)) => {
                        report.journal_reserved = fresh;
                        report.journal_ns += ns(t);
                        owe.journal = OpenJournal::Reserved;
                        if !attach_journal(config, report, owe, &loc, fresh) && !fresh {
                            conn.execute_batch("DELETE FROM journal_meta")?;
                            owe.journal = OpenJournal::Owed;
                        }
                    }
                    Err(e) => report.journal_error = Some(e.to_string()),
                }
            }
        }
    }
    if owe.journal != OpenJournal::Owed {
        journal::decided();
    }
    if let (Some(s), Some(mut p)) = (send, owe.packet.take()) {
        p.apply_journal(&owe.recovered);
        report.stage_a_ns = ns(t0);
        owe.sent = Some(p.clone());
        s(p);
        send = None;
    }
    if new {
        conn.execute_batch("PRAGMA synchronous = OFF; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        rune::marks::mark("storage.wal");
        let (migrated, page2) = schema::migrate(&mut conn, (config.clock)())?;
        report.migrated = migrated;
        flags = if page2 { flags | FLAG_BOOT_PAGE2 } else { flags & !FLAG_BOOT_PAGE2 };
        schema::set_flags(&conn, flags)?;
    }
    report.schema_ns = lap(&mut at);
    let mut sums = Vec::new();
    if send.is_none() {
        sums = offer_early(&conn, early, report, t0);
        at = Instant::now();
    }
    let deferred = match &config.import {
        Some(import) => {
            let path = config.path.clone();
            let scratch_parent = config.path.parent().map_or_else(|| import.dir.clone(), Path::to_path_buf);
            let reopen = move || connect(&path).and_then(|(c, _)| configure(&c, true).map(|()| c));
            let (summary, deferred, settled) = import::run(&mut conn, &reopen, import, &config.official, scratch_parent.clone(), flags, (config.clock)(), owe.seed.take());
            report.import = summary;
            if settled != flags {
                schema::set_flags(&conn, settled)?;
            }
            let data_dir = config.path.parent().map(Path::to_path_buf);
            crate::native::local_settings::import(&mut conn, &config.official, data_dir.as_deref(), &scratch_parent);
            deferred
        }
        None => {
            let settled = ImportGroup::ALL.iter().fold(flags | FLAG_SEED_SETTLED, |f, g| f | g.flag());
            if flags != settled {
                schema::set_flags(&conn, settled)?;
            }
            import::Deferred::default()
        }
    };
    report.import_ns = lap(&mut at);
    if let Some(send) = send {
        let t = Instant::now();
        conn.execute_batch("PRAGMA synchronous = OFF; PRAGMA wal_autocheckpoint = 0")?;
        let rebuilt = rusqlite::Transaction::new_unchecked(&conn, rusqlite::TransactionBehavior::Immediate).and_then(|tx| {
            boot_record::rebuild(&tx)?;
            tx.commit()
        });
        conn.execute_batch("PRAGMA synchronous = NORMAL; PRAGMA wal_autocheckpoint = 1000")?;
        rebuilt?;
        let stored = boot_record::from_sqlite(&conn)?;
        let packet = stored.and_then(BootPacket::parse).map(|mut p| {
            p.source = BootSource::Sqlite;
            p.apply_journal(&owe.recovered);
            p
        });
        report.boot_source = packet.as_ref().map_or(BootSource::Empty, |p| p.source);
        report.boot_bytes = packet.as_ref().map_or(0, BootPacket::len);
        report.plugin_bytes = packet.as_ref().map_or(0, BootPacket::plugin_bytes);
        report.decode_ns = ns(t);
        report.stage_a_ns = ns(t0);
        send(packet.unwrap_or_default());
        sums = offer_early(&conn, early, report, t0);
        at = Instant::now();
    }
    if journal::attached() && !owe.recovered.is_empty() {
        let t = Instant::now();
        conn.execute_batch("PRAGMA synchronous = OFF; PRAGMA wal_autocheckpoint = 0")?;
        boot_record::unstamp(&conn)?;
        report.journal_written = journal::reconcile(&conn, &std::mem::take(&mut owe.recovered), (config.clock)()).len();
        conn.execute_batch("PRAGMA synchronous = NORMAL; PRAGMA wal_autocheckpoint = 1000")?;
        report.journal_ns += ns(t);
        if report.journal_written > 0 && owe.journal == OpenJournal::Settled { owe.journal = OpenJournal::Reserved; }
    }
    let mut cache = read(&conn, report)?;
    cache.cache_sums.extend(sums);
    cache.complete = report.created && report.import.rows == 0 && report.import.seeded_rows == 0;
    if cache.complete {
        cache.outbox = OutboxCache::Loaded(BTreeMap::new());
    }
    report.read_ns = lap(&mut at);
    Ok((conn, cache, deferred))
}

fn offer_early(conn: &Connection, early: &mut Vec<EarlyCache>, report: &mut BootReport, t0: Instant) -> Vec<(String, (i64, u64))> {
    use rusqlite::OptionalExtension;
    let mut sums = Vec::new();
    for e in early.drain(..) {
        let row: Option<Vec<u8>> = conn.query_row("SELECT data FROM cache WHERE key = ?1 AND version = ?2", rusqlite::params![e.key, e.version], |r| r.get(0)).optional().ok().flatten();
        let Some(bytes) = row else { continue };
        report.early_cache_bytes += bytes.len();
        sums.push((e.key.to_owned(), (e.version, twox_hash::XxHash3_64::oneshot(&bytes))));
        (e.offer)(Arc::from(bytes));
        report.early_cache_ns = ns(t0);
    }
    sums
}

fn connect(path: &Path) -> rusqlite::Result<(Connection, bool)> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_EXRESCODE;
    match Connection::open_with_flags(path, flags) {
        Ok(conn) => {
            sql::persist_wal(&conn);
            Ok((conn, false))
        }
        Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == rusqlite::ErrorCode::CannotOpen => {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).ok();
            }
            let conn = Connection::open_with_flags(path, flags | OpenFlags::SQLITE_OPEN_CREATE)?;
            sql::persist_wal(&conn);
            conn.execute_batch("PRAGMA page_size = 16384")?;
            Ok((conn, true))
        }
        Err(e) => Err(e),
    }
}

fn configure(conn: &Connection, wait: bool) -> rusqlite::Result<()> {
    let busy = if wait { "PRAGMA busy_timeout = 5000;" } else { "" };
    conn.execute_batch(&format!(
        "{busy} PRAGMA locking_mode = EXCLUSIVE; PRAGMA synchronous = NORMAL; PRAGMA temp_store = MEMORY; PRAGMA cache_size = -8000; \
         PRAGMA wal_autocheckpoint = 1000; PRAGMA journal_size_limit = 0; PRAGMA mmap_size = {MMAP_SIZE};"
    ))
}

fn read(conn: &Connection, report: &mut BootReport) -> rusqlite::Result<Cache> {
    let tx = conn.unchecked_transaction()?;
    let mut cache = Cache::default();
    let mut rows: HashMap<String, BTreeMap<String, Arc<str>>> = HashMap::new();
    let mut recent: Vec<String> = Vec::new();
    {
        let mut stmt = tx.prepare_cached(
            crate::boot_state_query(),
        )?;
        let mut q = stmt.query([])?;
        while let Some(r) = q.next()? {
            let (name, key, value) = (r.get_ref(0)?.as_str()?, r.get_ref(1)?.as_str()?, r.get_ref(2)?.as_str()?);
            report.state_rows += 1;
            report.value_bytes += value.len();
            if key == "tabs.recent"
                && let Some(k) = serde_json::from_str::<serde_json::Value>(value).ok().and_then(|v| v["key"].as_str().map(str::to_owned))
            {
                recent.push(format!("{name}:draft:{k}"));
            }
            rows.entry(name.to_owned()).or_default().insert(key.to_owned(), value.into());
        }
    }
    {
        let mut stmt = tx.prepare_cached("SELECT key FROM document")?;
        let mut q = stmt.query([])?;
        while let Some(r) = q.next()? {
            cache.docs.insert(r.get(0)?, Doc::Stored);
            report.document_keys += 1;
        }
    }
    for key in recent {
        if !matches!(cache.docs.get(&key), Some(Doc::Stored)) {
            continue;
        }
        if let Some(value) = sql::read_document(&tx, &key)? {
            report.value_bytes += value.len();
            report.documents += 1;
            cache.docs.insert(key, Doc::Present(value.into()));
        }
    }
    {
        let mut stmt = tx.prepare_cached("SELECT id, x, y, width, height, maximized, full_screen, display_x, display_y, display_w, display_h FROM window_state")?;
        let mut q = stmt.query([])?;
        while let Some(r) = q.next()? {
            let display = match (r.get::<_, Option<i32>>(7)?, r.get::<_, Option<i32>>(8)?, r.get::<_, Option<i32>>(9)?, r.get::<_, Option<i32>>(10)?) {
                (Some(x), Some(y), Some(w), Some(h)) => Some([x, y, w, h]),
                _ => None,
            };
            let frame = WindowFrame { x: r.get(1)?, y: r.get(2)?, width: r.get(3)?, height: r.get(4)?, maximized: r.get(5)?, full_screen: r.get(6)?, display };
            cache.windows.insert(r.get(0)?, frame);
            report.windows += 1;
        }
    }
    {
        let mut stmt = tx.prepare_cached("SELECT id, enabled FROM plugin")?;
        let mut q = stmt.query([])?;
        while let Some(r) = q.next()? {
            cache.plugins.insert(r.get(0)?, r.get(1)?);
            report.plugins += 1;
        }
        let mut stmt = tx.prepare_cached("SELECT id, sha256 FROM plugin_trust")?;
        let mut q = stmt.query([])?;
        while let Some(r) = q.next()? {
            cache.trust.insert(r.get(0)?, r.get(1)?);
        }
    }
    tx.commit()?;
    for (name, rows) in rows {
        cache.state.insert(name, Namespace::Loaded { rows, revision: 1 });
    }
    Ok(cache)
}