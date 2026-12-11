
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use rune::machine::{Attempt, Effects, Seq};
use rusqlite::{Connection, Transaction, TransactionBehavior};

use super::reserve::Reservation;
use super::rows::{note, slow};
use super::{
    Batch, CACHES_MS, DOCS_MS, PREVIEWS_MS, STATE_MS, Stamp, WINDOWS_MS, Writer, step_buffer,
};
use crate::machine::checkpoint::IDLE_CHECKPOINT_MS;
use crate::machine::draft_gc::{self, DraftGcEffect, DraftGcEvent};
use crate::machine::write_behind::{self as wb, WriteBehindEvent};
use crate::native::{boot_record, sql};
use crate::{FlushReason, FlushReport, StorageError};

const REPAGE_TO: i64 = 16384;
const REPAGE_MAX: i64 = 64 * 1024 * 1024;
pub(super) const UNSYNCED: &str = "PRAGMA synchronous = OFF; PRAGMA wal_autocheckpoint = 0";
pub(super) const SYNCED: &str = "PRAGMA synchronous = NORMAL; PRAGMA wal_autocheckpoint = 1000";
const DURABLE: &str = "PRAGMA synchronous = FULL; PRAGMA wal_autocheckpoint = 0";
const UNSYNCED_FOR: Duration = Duration::from_secs(30);
const UNSYNCED_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Default)]
pub(super) enum WalFile {
    #[default]
    Unopened,
    Open(std::fs::File),
}

impl WalFile {
    fn get_or_open(&mut self, conn: &Connection) -> Option<&std::fs::File> {
        if matches!(self, Self::Unopened)
            && let Some(file) = conn
                .path()
                .map(|p| format!("{p}-wal"))
                .and_then(|p| std::fs::OpenOptions::new().write(true).open(p).ok())
        {
            *self = Self::Open(file);
        }
        match self {
            Self::Open(file) => Some(file),
            Self::Unopened => None,
        }
    }

    fn len(&mut self, conn: &Connection) -> u64 {
        if let Some(len) = self.get_or_open(conn).and_then(|f| f.metadata().ok()).map(|m| m.len()) {
            return len;
        }
        conn.path().and_then(|p| std::fs::metadata(format!("{p}-wal")).ok()).map_or(0, |m| m.len())
    }

    fn sync_all(&mut self, conn: &Connection) -> Option<u64> {
        let file = self.get_or_open(conn)?;
        file.sync_all().ok()?;
        Some(file.metadata().ok().map_or(0, |m| m.len()))
    }

    fn close(&mut self) {
        *self = Self::Unopened;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WalSync {
    Synced { base_bytes: u64 },
    Unsynced { since: Instant, base_bytes: u64 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Wal {
    #[default]
    Clean,
    Dirty {
        attempt: Attempt,
        boot_stale: bool,
        sync: WalSync,
    },
}

impl Wal {
    pub(super) fn is_clean(self) -> bool {
        self == Self::Clean
    }
}

pub(super) enum WalEvent {
    OpenedDirty { boot_stale: bool, now: Instant },
    BootStale,
    DurableCommitted { boot: bool, wal_bytes: u64 },
    UnsyncedCommitted { boot: bool, now: Instant, wal_bytes: u64 },
    PassiveCheckpointed,
    PassiveCheckpointIncomplete { now: Instant },
    WalSynced { wal_bytes: u64 },
    WalSyncFailed { now: Instant },
    TimerFired { attempt: Attempt },
    QuitRequested,
    Checkpointed,
    CheckpointFailed { boot_rebuilt: bool, now: Instant },
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum WalEffect {
    ArmTimer { attempt: Attempt, delay_ms: u64 },
    CancelTimer,
    PassiveCheckpoint,
    SyncWal,
    Checkpoint { rebuild_boot: bool },
}

fn wal_step(seq: &mut Seq, state: &mut Wal, event: WalEvent) -> Effects<WalEffect> {
    match (*state, event) {
        (Wal::Clean, WalEvent::OpenedDirty { boot_stale, now }) => {
            let attempt = seq.next();
            *state = Wal::Dirty { attempt, boot_stale, sync: WalSync::Unsynced { since: now, base_bytes: 0 } };
            Effects::one(WalEffect::ArmTimer { attempt, delay_ms: IDLE_CHECKPOINT_MS })
        }
        (s, WalEvent::BootStale) => {
            let sync = match s {
                Wal::Clean => WalSync::Synced { base_bytes: 0 },
                Wal::Dirty { sync, .. } => sync,
            };
            let attempt = seq.next();
            *state = Wal::Dirty { attempt, boot_stale: true, sync };
            Effects::one(WalEffect::ArmTimer { attempt, delay_ms: IDLE_CHECKPOINT_MS })
        }
        (s, WalEvent::DurableCommitted { boot, wal_bytes }) => {
            let prev_boot = matches!(s, Wal::Dirty { boot_stale: true, .. });
            let attempt = seq.next();
            *state = Wal::Dirty { attempt, boot_stale: prev_boot || boot, sync: WalSync::Synced { base_bytes: wal_bytes } };
            Effects::one(WalEffect::ArmTimer { attempt, delay_ms: IDLE_CHECKPOINT_MS })
        }
        (s, WalEvent::UnsyncedCommitted { boot, now, wal_bytes }) => {
            let (prev_boot, since, base_bytes) = match s {
                Wal::Dirty { boot_stale, sync: WalSync::Unsynced { since, base_bytes }, .. } => (boot_stale, since, base_bytes),
                Wal::Dirty { boot_stale, sync: WalSync::Synced { base_bytes }, .. } => (boot_stale, now, base_bytes),
                Wal::Clean => (false, now, 0),
            };
            let base_bytes = if wal_bytes < base_bytes { 0 } else { base_bytes };
            let attempt = seq.next();
            let boot_stale = prev_boot || boot;
            *state = Wal::Dirty { attempt, boot_stale, sync: WalSync::Unsynced { since, base_bytes } };
            if now.saturating_duration_since(since) >= UNSYNCED_FOR || wal_bytes - base_bytes >= UNSYNCED_BYTES {
                Effects::two(WalEffect::PassiveCheckpoint, WalEffect::ArmTimer { attempt, delay_ms: IDLE_CHECKPOINT_MS })
            } else {
                Effects::one(WalEffect::ArmTimer { attempt, delay_ms: IDLE_CHECKPOINT_MS })
            }
        }
        (Wal::Dirty { attempt, boot_stale, .. }, WalEvent::PassiveCheckpointed) => {
            *state = Wal::Dirty { attempt, boot_stale, sync: WalSync::Synced { base_bytes: 0 } };
            Effects::none()
        }
        (Wal::Dirty { attempt, boot_stale, sync }, WalEvent::PassiveCheckpointIncomplete { now }) => {
            let sync = match sync {
                WalSync::Unsynced { since, base_bytes } => WalSync::Unsynced { since, base_bytes },
                WalSync::Synced { base_bytes } => WalSync::Unsynced { since: now, base_bytes },
            };
            *state = Wal::Dirty { attempt, boot_stale, sync };
            Effects::one(WalEffect::SyncWal)
        }
        (Wal::Dirty { attempt, boot_stale, .. }, WalEvent::WalSynced { wal_bytes }) => {
            *state = Wal::Dirty { attempt, boot_stale, sync: WalSync::Synced { base_bytes: wal_bytes } };
            Effects::none()
        }
        (Wal::Dirty { attempt, boot_stale, sync }, WalEvent::WalSyncFailed { now }) => {
            let sync = match sync {
                WalSync::Unsynced { since, base_bytes } => WalSync::Unsynced { since, base_bytes },
                WalSync::Synced { base_bytes } => WalSync::Unsynced { since: now, base_bytes },
            };
            *state = Wal::Dirty { attempt, boot_stale, sync };
            Effects::none()
        }
        (Wal::Dirty { attempt, boot_stale, .. }, WalEvent::TimerFired { attempt: fired }) if attempt == fired => {
            Effects::one(WalEffect::Checkpoint { rebuild_boot: boot_stale })
        }
        (Wal::Dirty { boot_stale, .. }, WalEvent::QuitRequested) => {
            Effects::two(WalEffect::CancelTimer, WalEffect::Checkpoint { rebuild_boot: boot_stale })
        }
        (Wal::Dirty { .. }, WalEvent::Checkpointed) => {
            *state = Wal::Clean;
            Effects::one(WalEffect::CancelTimer)
        }
        (Wal::Dirty { boot_stale, sync, .. }, WalEvent::CheckpointFailed { boot_rebuilt, now }) => {
            let attempt = seq.next();
            let boot_stale = boot_stale && !boot_rebuilt;
            let sync = match sync {
                WalSync::Unsynced { since, base_bytes } => WalSync::Unsynced { since, base_bytes },
                WalSync::Synced { base_bytes } if boot_rebuilt => WalSync::Unsynced { since: now, base_bytes },
                WalSync::Synced { base_bytes } => WalSync::Synced { base_bytes },
            };
            *state = Wal::Dirty { attempt, boot_stale, sync };
            if matches!(sync, WalSync::Unsynced { .. }) {
                Effects::two(WalEffect::SyncWal, WalEffect::ArmTimer { attempt, delay_ms: IDLE_CHECKPOINT_MS })
            } else {
                Effects::one(WalEffect::ArmTimer { attempt, delay_ms: IDLE_CHECKPOINT_MS })
            }
        }
        _ => Effects::none(),
    }
}

impl Writer {
    pub(super) fn wal_unsynced(&mut self, boot: bool) {
        let wal_bytes = self.wal_file.len(&self.conn);
        self.wal_event(WalEvent::UnsyncedCommitted { boot, now: Instant::now(), wal_bytes });
    }

    pub(super) fn durable(&mut self, boot: bool, f: impl FnOnce(&Connection, i64) -> rusqlite::Result<()>) -> Result<(), StorageError> {
        let now = (self.clock)();
        let changes_before = self.conn.total_changes();
        let unstamp = boot && self.stamp == Stamp::Carried;
        let result = (|| {
            self.conn.execute_batch(DURABLE)?;
            let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
            if unstamp {
                boot_record::unstamp(&tx)?;
            }
            f(&tx, now)?;
            tx.commit()
        })();
        note(&result);
        self.conn.execute_batch(SYNCED).ok();
        match result {
            Ok(()) => {
                if unstamp {
                    self.stamp = Stamp::Moved;
                }
                if self.conn.total_changes() != changes_before {
                    let wal_bytes = self.wal_file.len(&self.conn);
                    self.wal_event(WalEvent::DurableCommitted { boot, wal_bytes });
                }
                Ok(())
            }
            Err(e) => Err(StorageError(e.to_string())),
        }
    }

    fn has_pending(&self) -> bool {
        wb::has_pending(&self.state) || wb::has_pending(&self.docs) || wb::has_pending(&self.windows) || wb::has_pending(&self.previews) || wb::has_pending(&self.caches)
    }

    pub(super) fn flush(&mut self, reason: FlushReason, started: Instant) -> FlushReport {
        let quit = matches!(reason, FlushReason::Quit | FlushReason::SessionEnd | FlushReason::UpdateRestart);
        if !self.has_pending() && (!quit || self.wal.is_clean()) {
            return FlushReport { clean: true, micros: super::super::micros(started), ..FlushReport::default() };
        }
        self.written = 0;
        let mut batches: Vec<Batch> = Vec::new();
        batches.extend(step_buffer(&mut self.seq, &mut self.state, WriteBehindEvent::FlushRequested, STATE_MS, "state", &mut self.timers).into_iter().map(|(a, m)| Batch::State(a, m)));
        batches.extend(step_buffer(&mut self.seq, &mut self.docs, WriteBehindEvent::FlushRequested, DOCS_MS, "docs", &mut self.timers).into_iter().map(|(a, m)| Batch::Docs(a, m)));
        batches.extend(step_buffer(&mut self.seq, &mut self.windows, WriteBehindEvent::FlushRequested, WINDOWS_MS, "windows", &mut self.timers).into_iter().map(|(a, m)| Batch::Windows(a, m)));
        batches.extend(step_buffer(&mut self.seq, &mut self.previews, WriteBehindEvent::FlushRequested, PREVIEWS_MS, "previews", &mut self.timers).into_iter().map(|(a, m)| Batch::Previews(a, m)));
        batches.extend(step_buffer(&mut self.seq, &mut self.caches, WriteBehindEvent::FlushRequested, CACHES_MS, "caches", &mut self.timers).into_iter().map(|(a, m)| Batch::Caches(a, m)));
        self.commit(batches);
        let had_wal = !self.wal.is_clean();
        self.quit_checkpoint(reason);
        if quit {
            rune::marks::mark("writer.checkpointed");
        }
        let checkpointed = quit && had_wal && self.wal.is_clean();
        FlushReport { clean: false, rows: self.written, micros: super::super::micros(started), checkpointed, timed_out: false }
    }

    pub(super) fn repage(&mut self) {
        if !self.wal.is_clean() || self.has_pending() || crate::write_trouble().is_some() || !super::super::journal::is_clean() {
            return;
        }
        let get = |pragma: &str| self.conn.query_row(&format!("PRAGMA {pragma}"), [], |r| r.get::<_, i64>(0)).unwrap_or(0);
        let (page, pages) = (get("page_size"), get("page_count"));
        if page <= REPAGE_TO || page * pages > REPAGE_MAX {
            return;
        }
        let t = Instant::now();
        self.conn.execute_batch("DELETE FROM journal_meta; DELETE FROM journal;").ok();
        self.wal_file.close();
        let done = self.conn.execute_batch(&format!("PRAGMA journal_mode = DELETE; PRAGMA page_size = {REPAGE_TO}; VACUUM; PRAGMA journal_mode = WAL;"));
        if done.is_err() {
            self.conn.execute_batch("PRAGMA journal_mode = WAL;").ok();
        }
        let root: i64 = self.conn.query_row("SELECT rootpage FROM sqlite_schema WHERE name = 'boot'", [], |r| r.get(0)).unwrap_or(0);
        if root != 2
            && let Ok(version) = super::super::schema::user_version(&self.conn)
        {
            super::super::schema::set_flags(&self.conn, version & super::super::schema::FLAG_MASK & !super::super::schema::FLAG_BOOT_PAGE2).ok();
        }
        self.conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(())).ok();
        eprintln!("opencode-storage: {} {} pages of {page} B into {REPAGE_TO} B pages in {} us", if done.is_ok() { "rewrote" } else { "couldn't rewrite" }, pages, t.elapsed().as_micros());
    }

    pub(super) fn commit_buffered(&mut self) {
        let mut batches: Vec<Batch> = Vec::new();
        batches.extend(step_buffer(&mut self.seq, &mut self.state, WriteBehindEvent::FlushRequested, STATE_MS, "state", &mut self.timers).into_iter().map(|(a, m)| Batch::State(a, m)));
        batches.extend(step_buffer(&mut self.seq, &mut self.docs, WriteBehindEvent::FlushRequested, DOCS_MS, "docs", &mut self.timers).into_iter().map(|(a, m)| Batch::Docs(a, m)));
        batches.extend(step_buffer(&mut self.seq, &mut self.windows, WriteBehindEvent::FlushRequested, WINDOWS_MS, "windows", &mut self.timers).into_iter().map(|(a, m)| Batch::Windows(a, m)));
        self.commit(batches);
    }

    pub(super) fn quit_checkpoint(&mut self, reason: FlushReason) {
        if matches!(reason, FlushReason::Quit | FlushReason::SessionEnd | FlushReason::UpdateRestart) {
            self.wal_event(WalEvent::QuitRequested);
        }
    }

    pub(super) fn close_machines(&mut self) {
        let effects = draft_gc::step(&mut self.seq, &mut self.gc, DraftGcEvent::CloseRequested);
        self.gc_effects(effects);
        self.state_event(WriteBehindEvent::CloseRequested);
        self.docs_event(WriteBehindEvent::CloseRequested);
        self.windows_event(WriteBehindEvent::CloseRequested);
        self.previews_event(WriteBehindEvent::CloseRequested);
        self.caches_event(WriteBehindEvent::CloseRequested);
    }

    pub(super) fn sync_reservation(&mut self) {
        let t = Instant::now();
        let synced = self.conn.path().map(std::path::PathBuf::from).ok_or(std::io::ErrorKind::NotFound.into()).and_then(|p| super::super::dbfile::get(&p)).and_then(|f| f.sync_all());
        rune::marks::mark("storage.reservation.synced");
        match synced {
            Ok(()) => self.reservation = Reservation::Durable,
            Err(e) => eprintln!("opencode-storage: couldn't sync the draft journal's reservation ({e}); the next synced checkpoint does"),
        }
        slow("syncing the draft journal's reservation", t);
    }

    pub(super) fn gc_effects(&mut self, effects: Effects<DraftGcEffect>) {
        for effect in effects {
            match effect {
                DraftGcEffect::ArmTimer { attempt, delay_ms } => {
                    self.timers.insert("gc", Some((attempt, Instant::now() + Duration::from_millis(u64::try_from(delay_ms).unwrap_or(0)))));
                }
                DraftGcEffect::CancelTimer => {
                    self.timers.insert("gc", None);
                }
                DraftGcEffect::Collect { attempt, at_ms, before_ms } => {
                    let event = match sql::collect_blobs(&self.conn, before_ms) {
                        Ok((oldest, deleted)) => {
                            self.touched.retain(|_, t| *t >= before_ms);
                            if deleted > 0 {
                                self.wal_unsynced(false);
                            }
                            DraftGcEvent::CollectSucceeded { attempt, at_ms, oldest_orphan_ms: oldest }
                        }
                        Err(e) => DraftGcEvent::CollectFailed { attempt, at_ms, error: e.to_string() },
                    };
                    let next = draft_gc::step(&mut self.seq, &mut self.gc, event);
                    self.gc_effects(next);
                }
                DraftGcEffect::ReportError(e) => eprintln!("opencode-storage: blob sweep failed: {e}"),
            }
        }
    }

    pub(super) fn wal_event(&mut self, event: WalEvent) {
        let mut queue: VecDeque<WalEffect> = wal_step(&mut self.seq, &mut self.wal, event).into_iter().collect();
        while let Some(effect) = queue.pop_front() {
            match effect {
                WalEffect::ArmTimer { attempt, delay_ms } => {
                    self.timers.insert("wal", Some((attempt, Instant::now() + Duration::from_millis(delay_ms))));
                }
                WalEffect::CancelTimer => {
                    self.timers.insert("wal", None);
                }
                WalEffect::PassiveCheckpoint => {
                    let complete = matches!(
                        self.conn.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))),
                        Ok((0, log, ckpt)) if log >= 0 && ckpt >= log
                    );
                    let event = if complete { WalEvent::PassiveCheckpointed } else { WalEvent::PassiveCheckpointIncomplete { now: Instant::now() } };
                    queue.extend(wal_step(&mut self.seq, &mut self.wal, event));
                }
                WalEffect::SyncWal => {
                    let event = match self.wal_file.sync_all(&self.conn) {
                        Some(wal_bytes) => {
                            rune::marks::mark("wal.synced");
                            WalEvent::WalSynced { wal_bytes }
                        }
                        None => WalEvent::WalSyncFailed { now: Instant::now() },
                    };
                    queue.extend(wal_step(&mut self.seq, &mut self.wal, event));
                }
                WalEffect::Checkpoint { rebuild_boot } => {
                    let rebuilt = !rebuild_boot || self.rebuild_record().is_ok();
                    rune::marks::mark("writer.rebuilt");
                    let complete = rebuilt
                        && matches!(
                            self.conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))),
                            Ok((0, log, ckpt)) if log >= 0 && ckpt >= log
                        );
                    let event = if complete {
                        WalEvent::Checkpointed
                    } else {
                        WalEvent::CheckpointFailed { boot_rebuilt: rebuild_boot && rebuilt, now: Instant::now() }
                    };
                    queue.extend(wal_step(&mut self.seq, &mut self.wal, event));
                }
            }
        }
    }
}