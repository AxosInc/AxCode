
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use browser_pane::cookies::database::SnapshotScratch;
use browser_pane::cookies::format::prepare_for_import;
use browser_pane::cookies::sources::{list_source_sites, read_source_cookies};
use browser_pane::cookies::{CookieRead, ImportFailure, ProfileEvent, SiteList, SiteListOrder, read_cookie_file};
use browser_pane::protocol::WireCookie;
use rune::time::Instant;
use rune::{FileDialogOptions, Tx};
use rune_psychoscript::{Completer, Data};

use crate::App;
use crate::plugin_host::services::map;

const ANSWER_TIMEOUT: Duration = Duration::from_secs(60);
const BATCH_COOKIES: usize = 1_000;
const BATCH_BYTES: usize = 2 * 1024 * 1024;
const MAX_TITLE: usize = 200;

type Read = Result<CookieRead, ImportFailure>;

pub(crate) fn sweep_left_copies() {
    let _ = std::thread::Builder::new().name("browser-import-sweep".into()).spawn(|| {
        browser_pane::cookies::database::sweep_snapshots(&SnapshotScratch::new(SnapshotScratch::default_dir()));
    });
}

enum Reading {
    Pending(Arc<Mutex<Option<Read>>>),
    Ready(CookieRead),
}

#[derive(Default)]
pub struct CookieJobs {
    pub(super) import: Option<CookieImport>,
    clear: Option<ClearJob>,
    count: CookieCount,
}

struct ClearJob {
    done: Completer,
    listed: Option<u64>,
    sites: Option<Vec<String>>,
    asked: Option<u64>,
    checking: Option<Arc<Mutex<Option<bool>>>>,
    deadline: Instant,
}

fn cookie_sites(cookies: &[browser_pane::protocol::WireCookie]) -> Vec<String> {
    let mut sites: Vec<String> = cookies
        .iter()
        .map(|c| c.host.trim_start_matches('.').to_ascii_lowercase())
        .filter(|h| !h.is_empty())
        .map(|h| if h.contains(':') && !h.starts_with('[') { format!("[{h}]") } else { h })
        .flat_map(|h| [format!("https://{h}"), format!("http://{h}")])
        .filter(|s| browser_policy::destination_origin(s).as_deref() == Some(s.as_str()))
        .collect();
    sites.sort();
    sites.dedup();
    sites
}

#[derive(Default)]
struct CookieCount {
    value: Option<usize>,
    asked: Option<u64>,
    read_at: Option<Instant>,
    stale: bool,
    disk: Arc<Mutex<DiskCount>>,
}

#[derive(Default)]
struct DiskCount {
    done: bool,
    value: Option<usize>,
    reading: bool,
    generation: u64,
}

const COUNT_FRESH: Duration = Duration::from_secs(5);

impl CookieJobs {
    pub fn counted(&self) -> (Option<usize>, Option<usize>) {
        (self.count.value, self.count.disk.lock().ok().and_then(|d| d.value))
    }
}

pub struct CookieImport {
    done: Completer,
    read: Reading,
    browser: bool,
    batches: Vec<Vec<WireCookie>>,
    waiting: HashSet<u64>,
    sent: bool,
    imported: u32,
    failed: u32,
    deadline: Instant,
}

fn engine_up(host: &browser_pane::BrowserHost) -> bool {
    host.engine_cookies() && host.has_live_sidecar() && host.status() == browser_pane::EngineStatus::Ready
}

fn failure(reason: &str) -> Data {
    map([("error", Data::String(reason.into()))])
}

fn browser_reason(f: ImportFailure) -> &'static str {
    match f {
        ImportFailure::Key => "key",
        ImportFailure::Access => "access",
        ImportFailure::Locked => "locked",
        ImportFailure::Storage => "storage",
        ImportFailure::Read | ImportFailure::Format => "read",
    }
}

fn reason(f: ImportFailure) -> &'static str {
    match f {
        ImportFailure::Read | ImportFailure::Key | ImportFailure::Access | ImportFailure::Locked => "read",
        ImportFailure::Format => "format",
        ImportFailure::Storage => "storage",
    }
}

fn batches(cookies: Vec<WireCookie>) -> Vec<Vec<WireCookie>> {
    let mut out: Vec<Vec<WireCookie>> = Vec::new();
    let mut current: Vec<WireCookie> = Vec::new();
    let mut bytes = 0usize;
    for c in cookies {
        let size = c.host.len() + c.name.len() + c.value.len() + c.path.len() + 128;
        if !current.is_empty() && (current.len() >= BATCH_COOKIES || bytes + size > BATCH_BYTES) {
            out.push(std::mem::take(&mut current));
            bytes = 0;
        }
        bytes += size;
        current.push(c);
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

impl App {
    pub(crate) fn start_cookie_file_import(&mut self, title: String, done: Completer, tx: &mut Tx) {
        if self.workspace_panes.browser.cookies.import.is_some() {
            return done.complete(failure("busy"));
        }
        let title: String = title.chars().filter(|c| !c.is_control()).take(MAX_TITLE).collect();
        let options = FileDialogOptions { title, ..Default::default() }.filter("Cookies", &["txt", "json"]);
        tx.open_file(options, move |s: &mut App, picked, _tx| {
            let path = match picked {
                Ok(Some(path)) => path,
                Ok(None) => return done.complete(map([("cancelled", Data::Bool(true))])),
                Err(_) => return done.complete(failure("read")),
            };
            if s.workspace_panes.browser.cookies.import.is_some() {
                return done.complete(failure("busy"));
            }
            let slot: Arc<Mutex<Option<Read>>> = Arc::new(Mutex::new(None));
            let filled = slot.clone();
            let waker = (*s.waker).clone();
            let spawned = std::thread::Builder::new().name("browser-cookie-file".into()).spawn(move || {
                let read = read_cookie_file(&path);
                if let Ok(mut s) = filled.lock() {
                    *s = Some(read);
                }
                if let Some(w) = &waker {
                    w();
                }
            });
            if spawned.is_err() {
                return done.complete(failure("read"));
            }
            let start = !s.use_mock_browser() && !s.browser_unsupported();
            let pane = &mut s.workspace_panes.browser;
            if !engine_up(&pane.host) && start {
                pane.host.prepare(ANSWER_TIMEOUT);
            }
            pane.cookies.import = Some(CookieImport {
                done,
                read: Reading::Pending(slot),
                browser: false,
                batches: Vec::new(),
                waiting: HashSet::new(),
                sent: false,
                imported: 0,
                failed: 0,
                deadline: Instant::now() + ANSWER_TIMEOUT,
            });
        });
    }

    pub(crate) fn start_browser_import(&mut self, source: String, profile: String, sites: Option<Vec<String>>, done: Completer) {
        if self.workspace_panes.browser.cookies.import.is_some() {
            return done.complete(failure("busy"));
        }
        let slot: Arc<Mutex<Option<Read>>> = Arc::new(Mutex::new(None));
        let filled = slot.clone();
        let waker = (*self.waker).clone();
        let spawned = std::thread::Builder::new().name("browser-signin-import".into()).spawn(move || {
            let scratch = SnapshotScratch::new(SnapshotScratch::default_dir());
            let read = read_source_cookies(&source, &profile, &scratch, sites.as_deref());
            if let Ok(mut s) = filled.lock() {
                *s = Some(read);
            }
            if let Some(w) = &waker {
                w();
            }
        });
        if spawned.is_err() {
            return done.complete(failure("failed"));
        }
        let start = !self.use_mock_browser() && !self.browser_unsupported();
        let pane = &mut self.workspace_panes.browser;
        if !engine_up(&pane.host) && start {
            pane.host.prepare(ANSWER_TIMEOUT);
        }
        pane.cookies.import = Some(CookieImport {
            done,
            read: Reading::Pending(slot),
            browser: true,
            batches: Vec::new(),
            waiting: HashSet::new(),
            sent: false,
            imported: 0,
            failed: 0,
            deadline: Instant::now() + ANSWER_TIMEOUT,
        });
    }

    pub(crate) fn start_source_sites(&mut self, source: String, profile: String, done: Completer) {
        let slot = Arc::new(Mutex::new(Some(done)));
        let filled = slot.clone();
        let spawned = std::thread::Builder::new().name("browser-source-sites".into()).spawn(move || {
            let scratch = SnapshotScratch::new(SnapshotScratch::default_dir());
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
            let data = match list_source_sites(&source, &profile, &scratch, now) {
                SiteList::Listed { sites, order } => map([
                    (
                        "sites",
                        Data::List(
                            sites
                                .into_iter()
                                .map(|s| map([("site", Data::String(s.site)), ("cookies", Data::Number(f64::from(s.cookies)))]))
                                .collect(),
                        ),
                    ),
                    ("order", Data::String(if order == SiteListOrder::Recent { "recent" } else { "name" }.into())),
                ]),
                SiteList::Failed { reason } => failure(browser_reason(reason)),
            };
            if let Some(done) = filled.lock().unwrap_or_else(|e| e.into_inner()).take() {
                done.complete(data);
            }
        });
        if spawned.is_err()
            && let Some(done) = slot.lock().unwrap_or_else(|e| e.into_inner()).take()
        {
            done.complete(failure("read"));
        }
    }

    pub(crate) fn browser_cookie_count(&self) -> Option<usize> {
        let jobs = &self.workspace_panes.browser.cookies;
        let host = &self.workspace_panes.browser.host;
        let old = jobs.count.stale || jobs.count.read_at.is_none_or(|at| at.elapsed() >= COUNT_FRESH);
        if old && jobs.count.asked.is_none() && engine_up(host) {
            self.later(Box::new(|s: &mut App, _: &mut Tx| {
                let pane = &mut s.workspace_panes.browser;
                if pane.cookies.count.asked.is_none() {
                    pane.cookies.count.asked = pane.host.request_profile_cookies(None);
                    pane.cookies.count.stale = false;
                }
            }));
        }
        if engine_up(host) {
            return jobs.count.value;
        }
        self.disk_cookie_count()
    }

    fn disk_cookie_count(&self) -> Option<usize> {
        let disk = self.workspace_panes.browser.cookies.count.disk.clone();
        let mut d = disk.lock().ok()?;
        if d.done || d.reading {
            return d.value;
        }
        let profile = self.workspace_panes.browser.host.engine_profile_dir()?;
        d.reading = true;
        let generation = d.generation;
        drop(d);
        let waker = (*self.waker).clone();
        let filled = disk.clone();
        let spawned = std::thread::Builder::new().name("browser-cookie-count".into()).spawn(move || {
            let count = read_disk_count(&profile);
            if let Ok(mut d) = filled.lock() {
                d.reading = false;
                if d.generation == generation {
                    d.done = true;
                    d.value = count;
                }
            }
            if let Some(w) = &waker {
                w();
            }
        });
        if spawned.is_err()
            && let Ok(mut d) = disk.lock()
        {
            d.reading = false;
        }
        None
    }

    pub(crate) fn start_profile_clear(&mut self, done: Completer) {
        if self.workspace_panes.browser.cookies.clear.is_some() {
            return done.complete(Data::Bool(false));
        }
        if self.use_mock_browser() || self.browser_unsupported() {
            return done.complete(Data::Bool(false));
        }
        let pane = &mut self.workspace_panes.browser;
        if !engine_up(&pane.host) {
            if let Some(cleared) = self.clear_without_engine() {
                return done.complete(Data::Bool(cleared));
            }
            self.workspace_panes.browser.host.prepare(ANSWER_TIMEOUT);
        }
        self.workspace_panes.browser.cookies.clear =
            Some(ClearJob { done, listed: None, sites: None, asked: None, checking: None, deadline: Instant::now() + ANSWER_TIMEOUT });
    }

    fn clear_without_engine(&self) -> Option<bool> {
        let host = &self.workspace_panes.browser.host;
        if !matches!(host.status(), browser_pane::EngineStatus::NotInstalled | browser_pane::EngineStatus::Failed(_)) {
            return None;
        }
        Some(host.engine_profile_dir().is_none_or(|p| !p.join("Default").exists()))
    }

    pub(crate) fn cookie_jobs_deadline(&self) -> Option<Instant> {
        let jobs = &self.workspace_panes.browser.cookies;
        [jobs.clear.as_ref().map(|j| j.deadline), jobs.import.as_ref().map(|j| j.deadline)].into_iter().flatten().min()
    }

    pub(crate) fn pump_cookie_import(&mut self) -> bool {
        let imported = self.pump_import();
        let cleared = self.pump_clear();
        let running = engine_up(&self.workspace_panes.browser.host);
        let count = &mut self.workspace_panes.browser.cookies.count;
        if imported || cleared {
            count.stale = true;
        }
        if (cleared || running)
            && let Ok(mut d) = count.disk.lock()
            && (d.done || d.reading)
        {
            d.generation += 1;
            d.done = false;
            d.value = None;
        }
        let counted = self.pump_count();
        imported || cleared || counted
    }

    fn pump_count(&mut self) -> bool {
        let pane = &mut self.workspace_panes.browser;
        let Some(asked) = pane.cookies.count.asked else { return false };
        let listed = pane.host.take_profile_events_matching(|ev| matches!(ev, ProfileEvent::CookiesListed { request_id, .. } if *request_id == asked));
        if let Some(ProfileEvent::CookiesListed { cookies, .. }) = listed.into_iter().next() {
            let count = &mut pane.cookies.count;
            count.value = Some(cookies.len());
            count.asked = None;
            count.read_at = Some(Instant::now());
            return true;
        }
        if !pane.host.has_live_sidecar() {
            pane.cookies.count.asked = None;
        }
        false
    }

    fn pump_clear(&mut self) -> bool {
        let pane = &mut self.workspace_panes.browser;
        let Some(mut job) = pane.cookies.clear.take() else { return false };
        let host = &mut pane.host;
        if job.sites.is_none() && job.listed.is_none() && engine_up(host) {
            job.listed = host.request_profile_cookies(None);
        }
        if let Some(listed) = job.listed {
            let answer = host.take_profile_events_matching(|ev| matches!(ev, ProfileEvent::CookiesListed { request_id, .. } if *request_id == listed));
            if let Some(ProfileEvent::CookiesListed { cookies, .. }) = answer.into_iter().next() {
                job.sites = Some(cookie_sites(&cookies));
                job.listed = None;
            }
        }
        if job.asked.is_none()
            && engine_up(host)
            && let Some(sites) = job.sites.clone()
        {
            job.asked = host.clear_profile_data(sites);
        }
        let done = job.asked.and_then(|asked| {
            host.take_profile_events_matching(|ev| matches!(ev, ProfileEvent::ActionDone { request_id, .. } if *request_id == asked))
                .into_iter()
                .find_map(|ev| if let ProfileEvent::ActionDone { ok, .. } = ev { Some(ok) } else { None })
        });
        if done == Some(true) {
            let slot = Arc::new(Mutex::new(None));
            match host.engine_profile_dir() {
                Some(profile) => {
                    let filled = slot.clone();
                    let waker = (*self.waker).clone();
                    let spawned = std::thread::Builder::new().name("browser-clear-check".into()).spawn(move || {
                        let clean = local_storage_cleared(&profile);
                        if let Ok(mut s) = filled.lock() {
                            *s = Some(clean);
                        }
                        if let Some(w) = &waker {
                            w();
                        }
                    });
                    if spawned.is_err() {
                        *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(false);
                    }
                }
                None => *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(false),
            }
            job.checking = Some(slot);
            job.deadline = Instant::now() + ANSWER_TIMEOUT;
        }
        let checked = job.checking.as_ref().and_then(|slot| slot.lock().ok().and_then(|s| *s));
        let result = match done {
            Some(false) => false,
            Some(true) => match checked {
                Some(clean) => clean,
                None => {
                    pane.cookies.clear = Some(job);
                    return false;
                }
            },
            None if job.checking.is_some() => match checked {
                Some(clean) => clean,
                None if Instant::now() >= job.deadline => false,
                None => {
                    pane.cookies.clear = Some(job);
                    return false;
                }
            },
            None if job.asked.is_none() && host.engine_caps_known() && !host.engine_cookies() => false,
            None if matches!(host.status(), browser_pane::EngineStatus::NotInstalled | browser_pane::EngineStatus::Failed(_)) => {
                host.engine_profile_dir().is_none_or(|p| !p.join("Default").exists())
            }
            None if ((job.asked.is_some() || job.listed.is_some()) && !host.has_live_sidecar()) || Instant::now() >= job.deadline => false,
            None => {
                pane.cookies.clear = Some(job);
                return false;
            }
        };
        job.done.complete(Data::Bool(result));
        true
    }

    fn pump_import(&mut self) -> bool {
        let pane = &mut self.workspace_panes.browser;
        let Some(mut job) = pane.cookies.import.take() else { return false };
        let host = &mut pane.host;
        if let Reading::Pending(slot) = &job.read {
            match slot.lock().ok().and_then(|mut s| s.take()) {
                Some(Ok(read)) => {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
                    let (valid, skipped) = prepare_for_import(&read.cookies, now);
                    job.batches = batches(valid);
                    job.batches.reverse();
                    job.read = Reading::Ready(CookieRead { cookies: Vec::new(), skipped: read.skipped + skipped, ..read });
                }
                Some(Err(f)) => {
                    job.done.complete(failure(if job.browser { browser_reason(f) } else { reason(f) }));
                    return true;
                }
                None if Instant::now() >= job.deadline => {
                    job.done.complete(failure("failed"));
                    return true;
                }
                None => {
                    pane.cookies.import = Some(job);
                    return false;
                }
            }
        }
        let Reading::Ready(read) = &job.read else { return false };
        if !job.sent && engine_up(host) {
            while let Some(batch) = job.batches.pop() {
                match host.import_profile_cookies(None, batch) {
                    Some(id) => {
                        job.waiting.insert(id);
                    }
                    None => break,
                }
            }
            job.sent = job.batches.is_empty();
        }
        let waiting = &job.waiting;
        for ev in host.take_profile_events_matching(|ev| matches!(ev, ProfileEvent::CookiesImported { request_id, .. } if waiting.contains(request_id))) {
            if let ProfileEvent::CookiesImported { request_id, imported, failed } = ev {
                job.waiting.remove(&request_id);
                job.imported += imported;
                job.failed += failed;
                job.deadline = Instant::now() + ANSWER_TIMEOUT;
            }
        }
        let result = if job.sent && job.waiting.is_empty() {
            map([
                ("imported", Data::Number(f64::from(job.imported))),
                ("failed", Data::Number(f64::from(job.failed + read.failed))),
                ("protected", Data::Number(f64::from(read.protected))),
                ("skipped", Data::Number(f64::from(read.skipped))),
            ])
        } else if !job.sent && host.engine_caps_known() && !host.engine_cookies() {
            failure("failed")
        } else if (job.sent && !host.has_live_sidecar()) || Instant::now() >= job.deadline {
            failure("failed")
        } else {
            pane.cookies.import = Some(job);
            return false;
        };
        job.done.complete(result);
        true
    }
}

fn read_disk_count(profile: &std::path::Path) -> Option<usize> {
    let default = profile.join("Default");
    let Some(file) = [default.join("Network").join("Cookies"), default.join("Cookies")].into_iter().find(|f| f.is_file()) else {
        return Some(0);
    };
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros() as i64);
    let now = unix + 11_644_473_600 * 1_000_000;
    let scratch = SnapshotScratch::new(SnapshotScratch::default_dir());
    browser_pane::cookies::database::snapshot_database(&file, &scratch, |conn| {
        conn.query_row(
            "SELECT COUNT(*) FROM cookies WHERE NOT (trim(host_key, '.') = ?1 AND name = ?2) AND (has_expires = 0 OR expires_utc > CAST(?3 AS INTEGER))",
            [PROBE_COOKIE_HOST, PROBE_COOKIE_NAME, now.to_string().as_str()],
            |r| r.get::<_, i64>(0),
        )
    })
    .ok()
    .and_then(|n| usize::try_from(n).ok())
}

const PROBE_COOKIE_HOST: &str = "cookie-check.opencode.invalid";
const PROBE_COOKIE_NAME: &str = "opencode_cookie_check";

fn local_storage_cleared(profile: &std::path::Path) -> bool {
    let scratch = SnapshotScratch::new(SnapshotScratch::default_dir());
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(1500));
        }
        let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            browser_pane::cookies::local_storage::sites_with_local_storage(profile, &scratch)
        }));
        match read.unwrap_or(Err(browser_pane::cookies::ImportFailure::Read)) {
            Ok(sites) if sites.is_empty() => return true,
            Ok(_) | Err(_) => {}
        }
    }
    false
}