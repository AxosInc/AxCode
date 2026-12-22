
use std::time::Instant;

use super::super::{StorageConfig, boot_record, journal};
use super::{BootReport, ns};
use crate::boot_packet::BootPacket;

#[derive(Default)]
pub(super) struct Owe {
    pub packet: Option<BootPacket>,
    pub sent: Option<BootPacket>,
    pub hint: Option<journal::Location>,
    pub recovered: Vec<journal::Recovered>,
    pub journal: super::super::writer::OpenJournal,
    pub want_journal: bool,
    pub seed: Option<super::super::seed::Collected>,
}

pub(super) fn attach_journal(config: &StorageConfig, report: &mut BootReport, owe: &mut Owe, loc: &journal::Location, fresh: bool) -> bool {
    let t = Instant::now();
    let now_us = u64::try_from((config.clock)()).unwrap_or(0).saturating_mul(1000);
    let ok = match journal::attach(&config.path, loc, fresh, now_us) {
        Ok(r) => {
            report.journal_recovered = r.len();
            if !fresh {
                report.journal_replayed = true;
            }
            owe.recovered = r;
            true
        }
        Err(e) => {
            report.journal_error = Some(e);
            false
        }
    };
    report.journal_ns += ns(t);
    rune::marks::mark("storage.journal");
    ok
}

pub(super) fn owned_journal(p: &BootPacket) -> Option<journal::Location> {
    p.journal_location().filter(|l| p.journal_owner() == Some(l.instance))
}

pub(super) fn record_owns_journal(conn: &rusqlite::Connection, instance: u64) -> bool {
    boot_record::from_sqlite(conn).ok().flatten().and_then(BootPacket::parse).is_some_and(|p| p.journal_owner() == Some(instance))
}