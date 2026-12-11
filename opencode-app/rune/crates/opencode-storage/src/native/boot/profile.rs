
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use super::{BootReport, Owe, ns};
use crate::cache::OutboxCache;
use crate::native::boot_record::{BootPacket, BootSource};
use crate::native::{Backend, StorageConfig, journal, lease};
use crate::Storage;

const WAIT: Duration = Duration::from_secs(30);
const SHOW: Duration = Duration::from_secs(5);
const SHOW_RELAUNCH: Duration = Duration::from_secs(2);
const SHOW_CLOSING: Duration = Duration::from_secs(1);

pub(super) fn relaunch() -> bool {
    std::env::var_os("RUNE_RELAUNCH_AFTER").is_some()
}

pub(super) enum Hold {
    Go,
    Memory(String),
}

#[allow(clippy::too_many_arguments)]
pub(super) fn hold(config: &StorageConfig, report: &mut BootReport, t0: Instant, send: &dyn Fn(BootPacket), owe: &mut Owe, packet: &mut Option<BootPacket>, held: &mut Option<BootPacket>) -> Hold {
    let mut waited: Option<Instant> = None;
    let until = Instant::now() + WAIT;
    let show = match (cfg!(target_os = "macos"), relaunch()) { (true, true) => SHOW_RELAUNCH, (true, false) => SHOW, (false, _) => SHOW_CLOSING };
    let claimed_at = claim_start();
    loop {
        match lease::try_take(&config.path) {
            lease::Outcome::Held => break,
            lease::Outcome::Unsupported(e) => {
                eprintln!("opencode-storage: this volume can't lock the profile ({e}); it opens without the lease");
                break;
            }
            lease::Outcome::Unavailable(e) => {
                lease::decide(true);
                return Hold::Memory(e.to_string());
            }
            lease::Outcome::Busy if Instant::now() >= until => {
                lease::decide(false);
                return Hold::Memory(crate::IN_USE.into());
            }
            lease::Outcome::Busy => {
                let since = *waited.get_or_insert_with(|| {
                    rune::marks::mark("storage.lease.busy");
                    hold_what_was_read(owe, packet, held);
                    Instant::now()
                });
                if packet.is_none() && claimed_at.unwrap_or(since).elapsed() >= show {
                    let p = held.take().unwrap_or_else(BootPacket::held_empty);
                    show_held(report, t0, owe, packet, send, p);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }
    lease::decide(true);
    if (relaunch() || waited.is_some()) && packet.is_none() {
        owe.packet = None;
        *held = None;
        report.raw_miss = Some("the record is read again once the copy holding the profile has let go");
    }
    if waited.is_some() {
        rune::marks::mark("storage.lease.held");
    } else if lease::sqlite_held_elsewhere(&config.path) {
        rune::marks::mark("storage.lease.sqlite_held");
        hold_what_was_read(owe, packet, held);
    }
    Hold::Go
}

fn claim_start() -> Option<Instant> {
    rune::marks::marks().into_iter().find(|(name, _)| *name == "instance.claim").map(|(_, at)| at)
}

fn hold_what_was_read(owe: &mut Owe, packet: &mut Option<BootPacket>, held: &mut Option<BootPacket>) {
    lease::note_held_by_copy();
    owe.hint = None;
    if let Some(p) = packet.as_mut() {
        p.source = BootSource::Checkpoint;
    }
    if let Some(mut p) = owe.packet.take() {
        p.source = BootSource::Checkpoint;
        *held = Some(p);
    } else if let Some(p) = held.as_mut() {
        p.source = BootSource::Checkpoint;
    }
}

fn show_held(report: &mut BootReport, t0: Instant, owe: &mut Owe, packet: &mut Option<BootPacket>, send: &dyn Fn(BootPacket), p: BootPacket) {
    report.boot_source = p.source;
    report.boot_bytes = p.len();
    report.stage_a_ns = ns(t0);
    *packet = Some(p.clone());
    send(p);
    owe.want_journal = false;
    journal::decided();
}

pub(super) fn in_memory(report: &mut BootReport, t0: Instant, send: &dyn Fn(BootPacket), owe: &mut Owe, packet: Option<BootPacket>, held: Option<BootPacket>, why: String) -> (Storage, BootReport) {
    report.error = Some(why);
    report.total_ns = ns(t0);
    journal::decided();
    let mut cache = crate::cache::Cache { complete: true, outbox: OutboxCache::Loaded(BTreeMap::new()), ..Default::default() };
    match packet {
        Some(p) => p.fill_cache(&mut cache),
        None => {
            let p = owe.packet.take().or(held).map(|mut p| {
                p.source = BootSource::Checkpoint;
                p
            });
            let p = p.unwrap_or_else(BootPacket::held_empty);
            p.fill_cache(&mut cache);
            send(p);
        }
    }
    eprintln!("opencode-storage: {}; this run keeps its changes in memory", report.error.as_deref().unwrap_or_default());
    (Storage::from_parts(crate::native::shared(cache), Backend::memory()), std::mem::take(report))
}