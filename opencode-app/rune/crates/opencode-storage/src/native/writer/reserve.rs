
use std::time::{Duration, Instant};

use rusqlite::{Transaction, TransactionBehavior};

use super::super::{boot_record, journal};
use super::Writer;
use super::durability::WalEvent;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum OpenJournal {
    #[default]
    Settled,
    Reserved,
    Owed,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Reservation {
    Durable,
    Unsynced,
    Owed(ReserveStep),
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ReserveStep {
    AfterFrame,
    Insert,
    Locate,
    Attach(journal::Location),
}

const BETWEEN: Duration = Duration::from_millis(1);

impl Writer {
    pub(super) fn reserve_after_frame(&mut self) {
        if self.reservation == Reservation::Owed(ReserveStep::AfterFrame) {
            self.next_step(ReserveStep::Insert);
        }
    }

    fn next_step(&mut self, step: ReserveStep) {
        self.reservation = Reservation::Owed(step);
        let attempt = self.seq.next();
        self.timers.insert("reserve", Some((attempt, Instant::now() + BETWEEN)));
    }

    pub(super) fn reserve_step(&mut self) {
        let Reservation::Owed(step) = std::mem::replace(&mut self.reservation, Reservation::Unavailable) else { return };
        let Some(db) = self.conn.path().map(std::path::PathBuf::from) else { return self.no_journal("the database has no path".into()) };
        match step {
            ReserveStep::AfterFrame => self.reservation = Reservation::Owed(ReserveStep::AfterFrame),
            ReserveStep::Insert => match journal::reserve(&self.conn) {
                Ok(()) => {
                    self.wal_unsynced(false);
                    self.next_step(ReserveStep::Locate);
                }
                Err(e) => self.no_journal(e.to_string()),
            },
            ReserveStep::Locate => match self.rebuild_record().and_then(|()| journal::locate(&self.conn, &db, self.clock)) {
                Ok(loc) => {
                    self.wal_unsynced(false);
                    self.next_step(ReserveStep::Attach(loc));
                }
                Err(e) => self.no_journal(e.to_string()),
            },
            ReserveStep::Attach(loc) => {
                let now_us = u64::try_from((self.clock)()).unwrap_or(0).saturating_mul(1000);
                match journal::attach(&db, &loc, true, now_us) {
                    Ok(_) => {
                        rune::marks::mark("journal.attached");
                        self.wal_event(WalEvent::BootStale);
                        self.reservation = Reservation::Unsynced;
                        self.sync_reservation();
                    }
                    Err(e) => self.no_journal(e),
                }
            }
        }
    }

    pub(super) fn rebuild_record(&mut self) -> rusqlite::Result<()> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        boot_record::rebuild(&tx)?;
        tx.commit()?;
        self.stamp = super::Stamp::Carried;
        Ok(())
    }

    fn no_journal(&mut self, why: String) {
        eprintln!("opencode-storage: couldn't reserve the draft journal after the first frame ({why}); this run keeps drafts without it, and the next launch tries again");
        self.reservation = Reservation::Unavailable;
        journal::decided();
    }

    pub(super) fn reserve_stopped(&mut self) {
        if matches!(self.reservation, Reservation::Owed(_)) {
            self.timers.insert("reserve", None);
            self.reservation = Reservation::Unavailable;
            journal::decided();
        }
    }
}