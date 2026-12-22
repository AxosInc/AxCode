
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::Duration;
use rune::time::Instant;

use rune::Waker;

use crate::background;
use crate::cef_runtime;
use crate::download::{Body, Cut, Pace};
use crate::installer::{self, ENGINE_BUNDLE_NAME, EngineStatus, Failure, Fault, Version, err_write};
use crate::machine::{EngineEffect, EngineEvent, SharedEngine};
use crate::source::{self, Artifact, Payload, Release};
use crate::trust::Verifier;
use crate::unpack;

const BACKGROUND_RATE: u64 = 2_000_000;
const PAUSE_CHECK: Duration = Duration::from_secs(5);
const PAUSED_RECHECK: Duration = Duration::from_secs(60);
const MAX_ATTEMPTS: u32 = 6;
const LAUNCH_HEADROOM: u64 = 1 << 30;
const PROBE_RECHECK: Duration = Duration::from_secs(60 * 60);
const FOLLOW_EVERY: Duration = Duration::from_millis(500);
const WARM_QUIET: Duration = Duration::from_secs(2);
const WARM_PATIENCE: Duration = Duration::from_secs(60);
const WARM_LIMIT: Duration = Duration::from_secs(60);
const BUSY_RECHECK: Duration = Duration::from_secs(5);
const FOLLOW_STALLED: Duration = Duration::from_secs(90);

static STAGING_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Urgent,
    Launch,
    Update,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Idle,
    Running(Mode),
}

#[derive(Clone, Copy, Debug)]
enum Event {
    Start(Mode),
    Unlisted,
    Finished,
    Quit,
}

#[derive(Debug, PartialEq)]
enum Effect {
    Spawn(Mode),
    Nudge,
}

fn step(state: State, event: Event) -> (State, Option<Effect>) {
    match (state, event) {
        (State::Idle, Event::Start(mode)) => (State::Running(mode), Some(Effect::Spawn(mode))),
        (State::Idle, _) => (State::Idle, None),
        (State::Running(_), Event::Start(Mode::Urgent)) => (State::Running(Mode::Urgent), Some(Effect::Nudge)),
        (State::Running(_), Event::Unlisted) => (State::Running(Mode::Launch), None),
        (_, Event::Finished) => (State::Idle, None),
        (State::Running(_), Event::Quit) => (State::Idle, Some(Effect::Nudge)),
        (other, _) => (other, None),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Files {
    Closed,
    Open,
}

const QUIT_WAIT: Duration = Duration::from_millis(500);

struct Watcher {
    shared: Arc<Mutex<SharedEngine>>,
    waker: Option<Waker>,
}

struct Ctl {
    run: State,
    watchers: Vec<Watcher>,
    hosts: Vec<(Weak<Mutex<SharedEngine>>, Option<Waker>)>,
    shown: EngineStatus,
    kicks: u64,
    launched: bool,
    files: Files,
}

impl Ctl {
    fn each_host(&mut self, event: impl Fn() -> EngineEvent) -> Vec<Waker> {
        self.hosts.retain(|(host, _)| host.strong_count() > 0);
        self.hosts
            .iter()
            .filter_map(|(host, waker)| {
                let host = host.upgrade()?;
                tell(&host, waker.as_ref(), event())
            })
            .collect()
    }

    fn release_watchers(&mut self, status: &EngineStatus) -> Vec<Waker> {
        std::mem::take(&mut self.watchers)
            .iter()
            .filter_map(|w| tell(&w.shared, w.waker.as_ref(), EngineEvent::InstallStatus(status.clone())))
            .collect()
    }
}

pub(crate) struct Prefetch {
    ctl: Mutex<Ctl>,
    nudge: Condvar,
    closed: Condvar,
}

impl Default for Prefetch {
    fn default() -> Self {
        let ctl = Ctl { run: State::Idle, watchers: Vec::new(), hosts: Vec::new(), shown: EngineStatus::NotInstalled, kicks: 0, launched: false, files: Files::Closed };
        Self { ctl: Mutex::new(ctl), nudge: Condvar::new(), closed: Condvar::new() }
    }
}

impl Prefetch {
    pub(crate) fn global() -> Arc<Self> {
        static JOB: OnceLock<Arc<Prefetch>> = OnceLock::new();
        JOB.get_or_init(Arc::default).clone()
    }

    fn lock(&self) -> MutexGuard<'_, Ctl> {
        self.ctl.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn start(self: &Arc<Self>, mode: Mode, shared: &Arc<Mutex<SharedEngine>>, waker: Option<Waker>) {
        if !source::configured() {
            if mode == Mode::Urgent {
                set(shared, waker.as_ref(), EngineStatus::Failed(Fault::NotPublished.into()));
            }
            return;
        }
        let Some(root) = installer::try_engines_root() else {
            if mode == Mode::Urgent {
                set(shared, waker.as_ref(), EngineStatus::Failed(Fault::Dirs(installer::NO_DIRS).into()));
            }
            return;
        };
        let mut ctl = self.lock();
        ctl.hosts.retain(|(host, _)| host.strong_count() > 0);
        if !ctl.hosts.iter().any(|(host, _)| std::ptr::eq(host.as_ptr(), Arc::as_ptr(shared))) {
            ctl.hosts.push((Arc::downgrade(shared), waker.clone()));
        }
        ctl.launched |= mode == Mode::Launch;
        let (next, effect) = step(ctl.run, Event::Start(mode));
        ctl.run = next;
        let mut wake = None;
        if mode == Mode::Urgent {
            if !ctl.watchers.iter().any(|w| Arc::ptr_eq(&w.shared, shared)) {
                ctl.watchers.push(Watcher { shared: shared.clone(), waker: waker.clone() });
            }
            if effect == Some(Effect::Nudge) && matches!(ctl.shown, EngineStatus::Downloading { .. } | EngineStatus::Verifying) {
                wake = tell(shared, waker.as_ref(), EngineEvent::InstallStatus(ctl.shown.clone()));
            }
        } else if mode == Mode::Launch
            && effect.is_none()
            && let EngineStatus::Failed(ref failure) = ctl.shown
            && matches!(failure.fault, Fault::NotPublished | Fault::Incompatible { .. })
        {
            wake = tell(shared, waker.as_ref(), EngineEvent::ProbeUnavailable(failure.fault.clone()));
        }
        drop(ctl);
        match effect {
            Some(Effect::Spawn(_)) => {
                let job = Job { ctl: self.clone() };
                if std::thread::Builder::new().name("opencode-browser-install".into()).spawn(move || job.run(&root)).is_err() {
                    self.end(EngineStatus::Failed(Fault::Launch("no thread to download it on".to_owned()).into()));
                }
            }
            Some(Effect::Nudge) => self.nudge.notify_all(),
            None => {}
        }
        if let Some(wake) = wake {
            wake();
        }
    }

    pub(crate) fn quit(&self) {
        let mut ctl = self.lock();
        let (next, effect) = step(ctl.run, Event::Quit);
        ctl.run = next;
        drop(ctl);
        if effect == Some(Effect::Nudge) {
            self.nudge.notify_all();
            background::lift_for_quit();
        }
    }

    fn files(&self, files: Files) {
        self.lock().files = files;
        self.closed.notify_all();
    }

    pub(crate) fn wait_closed(&self) -> bool {
        let ctl = self.lock();
        let (ctl, _) = self.closed.wait_timeout_while(ctl, QUIT_WAIT, |c| c.files == Files::Open).unwrap_or_else(PoisonError::into_inner);
        ctl.files == Files::Closed
    }

    pub(crate) fn network_changed(&self) {
        let mut ctl = self.lock();
        if ctl.run == State::Idle {
            return;
        }
        ctl.kicks = ctl.kicks.wrapping_add(1);
        drop(ctl);
        self.nudge.notify_all();
    }

    fn mode(&self) -> Option<Mode> {
        match self.lock().run {
            State::Running(mode) => Some(mode),
            State::Idle => None,
        }
    }

    fn engine_starts(&self) -> bool {
        self.lock().hosts.iter().filter_map(|(host, _)| host.upgrade()).any(|host| {
            let host = host.lock().unwrap_or_else(PoisonError::into_inner);
            host.is_connected() || host.status() == EngineStatus::Connecting
        })
    }

    fn watches_source(&self) -> bool {
        self.lock().launched
    }

    fn report(&self, next: EngineStatus) {
        let mut ctl = self.lock();
        if ctl.run != State::Running(Mode::Urgent) {
            ctl.shown = next;
            return;
        }
        let wakes: Vec<Waker> = ctl.watchers.iter().filter_map(|w| tell(&w.shared, w.waker.as_ref(), EngineEvent::InstallStatus(next.clone()))).collect();
        ctl.shown = next;
        drop(ctl);
        wake_all(wakes);
    }

    fn note(&self, next: EngineStatus) {
        self.lock().shown = next;
    }

    fn wait(&self, for_: Duration, network: bool) {
        let ctl = self.lock();
        let kicks = ctl.kicks;
        self.nudge
            .wait_timeout_while(ctl, for_, |c| matches!(c.run, State::Running(Mode::Launch | Mode::Update)) && !(network && c.kicks != kicks))
            .ok();
    }

    fn unlisted(&self, fault: Fault) {
        let mut ctl = self.lock();
        let failed = EngineStatus::Failed(fault.clone().into());
        let mut wakes = ctl.release_watchers(&failed);
        wakes.extend(ctl.each_host(|| EngineEvent::ProbeUnavailable(fault.clone())));
        ctl.shown = failed;
        ctl.run = step(ctl.run, Event::Unlisted).0;
        drop(ctl);
        wake_all(wakes);
    }

    fn listed(&self) {
        let wakes = self.lock().each_host(|| EngineEvent::ProbePublished);
        wake_all(wakes);
    }

    fn end(&self, last: EngineStatus) {
        let mut ctl = self.lock();
        let mut wakes = ctl.release_watchers(&last);
        if last == EngineStatus::Installed {
            wakes.extend(ctl.each_host(|| EngineEvent::Fetched));
        }
        ctl.shown = last;
        ctl.run = step(ctl.run, Event::Finished).0;
        drop(ctl);
        wake_all(wakes);
    }

    fn give_up(&self) -> bool {
        let mut ctl = self.lock();
        if !ctl.watchers.is_empty() {
            return false;
        }
        ctl.run = step(ctl.run, Event::Finished).0;
        true
    }
}

struct Job {
    ctl: Arc<Prefetch>,
}

impl Job {
    fn run(self, root: &Path) {
        let mut attempts = 0;
        let low = Arc::new(AtomicBool::new(false));
        let mut unlisted = false;
        let mut reached_partial: Option<PathBuf> = None;
        let mut reached = 0;
        let mut stalls = 0;
        loop {
            let Some(mode) = self.ctl.mode() else { break };
            self.pace_thread(mode, false, &low);
            let installed = installer::installed();
            if mode == Mode::Launch && installed.is_some() {
                rune::marks::mark("browser.engine.probe.installed");
                self.ctl.end(EngineStatus::Installed);
                break;
            }
            if mode != Mode::Urgent
                && let Some(reason) = background::pause_reason(mode == Mode::Update)
            {
                log(&format!("browser engine: background download waits ({})", reason.describe()));
                self.ctl.note(EngineStatus::Paused(reason));
                self.ctl.wait(PAUSED_RECHECK, true);
                continue;
            }
            rune::marks::mark("browser.engine.probe.index");
            let release = match source::latest() {
                Err(_) if installed.is_some() && mode != Mode::Update => {
                    self.ctl.end(EngineStatus::Installed);
                    break;
                }
                Err(err @ (Fault::NotPublished | Fault::Incompatible { .. })) if self.ctl.watches_source() => {
                    rune::marks::mark("browser.engine.probe.not_published");
                    if !std::mem::replace(&mut unlisted, true) {
                        log(&format!("browser engine: {err}"));
                    }
                    self.ctl.unlisted(err);
                    self.ctl.wait(PROBE_RECHECK, false);
                    continue;
                }
                Err(err) => {
                    if self.failed(err, &mut attempts) {
                        break;
                    }
                    continue;
                }
                Ok(release) => release,
            };
            rune::marks::mark("browser.engine.index");
            if std::mem::take(&mut unlisted) {
                self.ctl.listed();
            }
            if installed.as_ref().is_some_and(|i| i.version.is_none_or(|v| v >= release.version)) {
                if mode == Mode::Update {
                    log(&format!("browser engine: {} is current", release.version));
                }
                self.ctl.end(EngineStatus::Installed);
                break;
            }
            match mode {
                Mode::Update => log(&format!("browser engine: downloading {} for the next start", release.version)),
                Mode::Launch => log(&format!("browser engine: downloading {} in the background", release.version)),
                Mode::Urgent => {}
            }
            let started = Instant::now();
            let mut active: Option<(PathBuf, u64)> = None;
            let err = match self.install_release(root, &release, &mut active, &low) {
                Ok(()) => {
                    rune::marks::mark("browser.engine.installed");
                    log(&format!("browser engine {} installed in {} µs", release.version, started.elapsed().as_micros()));
                    if mode != Mode::Update {
                        installer::remove_old(root, release.version);
                    }
                    installer::sweep_partials(root);
                    let quiet = self.ctl.mode().filter(|&now| now != Mode::Urgent);
                    self.ctl.end(EngineStatus::Installed);
                    if let Some(quiet) = quiet
                        && let Some(engine) = installer::installed()
                    {
                        self.warm(&engine.bin, quiet);
                    }
                    break;
                }
                Err(Cut::Stopped) => continue,
                Err(cut) => {
                    if let Some((ref partial, _)) = active
                        && reached_partial.as_ref() != Some(partial)
                    {
                        reached_partial = Some(partial.clone());
                        reached = 0;
                        attempts = 0;
                        stalls = 0;
                    }
                    let (have, total) = active.as_ref().map_or((0, 0), |(partial, size)| {
                        (std::fs::metadata(partial).map_or(0, |m| m.len()).min(*size), *size)
                    });
                    if have > std::mem::replace(&mut reached, have) {
                        attempts = 0;
                        stalls = 0;
                    }
                    let joined = mode != Mode::Urgent && self.ctl.mode() == Some(Mode::Urgent);
                    match cut {
                        Cut::Stalled => {
                            log(&format!("browser engine: the download went silent at {} of {} MB; connecting again", have / 1_000_000, total.div_ceil(1_000_000)));
                            stalls += 1;
                            if joined || stalls == 1 {
                                continue;
                            }
                            Fault::Interrupted { have, total }
                        }
                        Cut::Failed(err) if joined && network_fault(&err) => {
                            log(&format!("browser engine: {err}"));
                            continue;
                        }
                        Cut::Failed(err) | Cut::Rejected(err) => err,
                        Cut::Stopped => continue,
                    }
                }
            };
            if installer::installed().is_some_and(|i| i.version.is_some_and(|v| v >= release.version)) {
                self.ctl.end(EngineStatus::Installed);
                break;
            }
            if self.failed(err, &mut attempts) {
                break;
            }
        }
    }

    fn warm(&self, bin: &Path, mode: Mode) {
        let asked = Instant::now();
        loop {
            if mode == Mode::Launch && self.ctl.engine_starts() {
                return log("browser engine: not warmed (a page starts it)");
            }
            if background::input_idle().is_none_or(|idle| idle >= WARM_QUIET) {
                break;
            }
            if asked.elapsed() >= WARM_PATIENCE {
                return log("browser engine: not warmed (the keyboard and mouse stayed busy)");
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        let started = Instant::now();
        let mut command = std::process::Command::new(bin);
        command.arg("--print-cef-dir").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        background::idle_priority(&mut command);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(err) => return log(&format!("browser engine: not warmed ({err})")),
        };
        let ran = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.to_string(),
                Ok(None) if started.elapsed() < WARM_LIMIT => std::thread::sleep(Duration::from_millis(50)),
                Ok(None) => {
                    child.kill().ok();
                    child.wait().ok();
                    break "ended: it didn't exit".to_owned();
                }
                Err(err) => break err.to_string(),
            }
        };
        let peak = background::peak_memory(&child).map_or_else(String::new, |bytes| format!(", peak {} MB", bytes.div_ceil(1_000_000)));
        log(&format!("browser engine: warmed in {} µs ({ran}{peak})", started.elapsed().as_micros()));
    }

    fn failed(&self, err: Fault, attempts: &mut u32) -> bool {
        log(&format!("browser engine: {err}"));
        *attempts += 1;
        let Some(mode) = self.ctl.mode() else { return true };
        if mode == Mode::Urgent {
            self.ctl.end(EngineStatus::Failed(err.into()));
            return true;
        }
        let Some(backoff) = retry_after(&err, *attempts, mode) else {
            log("browser engine: the background download stops for this run");
            return self.ctl.give_up();
        };
        let network = network_fault(&err);
        self.ctl.note(EngineStatus::Failed(Failure::retrying(err, Instant::now() + backoff)));
        self.ctl.wait(backoff, network);
        false
    }

    fn follow(&self, partial: &Path, size: u64, progress_base: u64, progress_total: u64) -> bool {
        log("browser engine: another app is downloading it; following that download");
        let mut grew = (Instant::now(), 0);
        loop {
            let Some(mode) = self.ctl.mode() else { return true };
            let have = std::fs::metadata(partial).map_or(0, |m| m.len()).min(size);
            self.ctl.report(EngineStatus::Downloading {
                downloaded_bytes: progress_base.saturating_add(have),
                total_bytes: Some(progress_total),
            });
            if unlocked(partial) {
                return true;
            }
            if have != grew.1 {
                grew = (Instant::now(), have);
            } else if grew.0.elapsed() >= FOLLOW_STALLED {
                return false;
            }
            if mode == Mode::Urgent {
                std::thread::sleep(FOLLOW_EVERY);
            } else {
                self.ctl.wait(BUSY_RECHECK, false);
            }
        }
    }

    fn install_release(
        &self,
        root: &Path,
        release: &Release,
        active: &mut Option<(PathBuf, u64)>,
        low: &Arc<AtomicBool>,
    ) -> Result<(), Cut> {
        match &release.payload {
            Payload::Combined(artifact) => {
                self.install_engine(root, release.version, artifact, false, (0, artifact.size), active, low)
            }
            Payload::Split { cef, wrapper, fallback } => {
                #[cfg(target_os = "macos")]
                {
                    self.install_macos_split(root, release.version, cef, wrapper, fallback.as_ref(), active, low)
                }
                #[cfg(not(target_os = "macos"))]
                {
                    let _ = fallback;
                    let mut progress_base = 0u64;
                    let mut progress_total = wrapper.size;
                    if !cef_runtime::is_installed(root, release.version.cef) {
                        progress_total = cef.size.saturating_add(wrapper.size);
                        self.install_cef(root, release.version.cef, cef, (0, progress_total), active, low)?;
                        progress_base = cef.size;
                    } else {
                        log(&format!(
                            "browser engine: reusing installed CEF {} (downloading {} KB wrapper)",
                            cef_runtime::format_cef(release.version.cef),
                            wrapper.size.div_ceil(1_000),
                        ));
                    }
                    self.install_engine(root, release.version, wrapper, true, (progress_base, progress_total), active, low)
                }
            }
        }
    }

    fn install_cef(
        &self,
        root: &Path,
        cef_build: [u32; 3],
        artifact: &Artifact,
        progress: (u64, u64),
        active: &mut Option<(PathBuf, u64)>,
        low: &Arc<AtomicBool>,
    ) -> Result<(), Cut> {
        let cef_root = cef_runtime::cef_root(root);
        std::fs::create_dir_all(&cef_root).map_err(|e| Cut::Failed(err_write(&e)))?;
        cef_runtime::sweep_unpacking(&cef_root);
        let dest = cef_runtime::cef_dir(root, cef_build);
        if cef_runtime::is_complete(&dest) && source::accepts_cef_install(&dest) {
            return Ok(());
        }
        let name = cef_runtime::format_cef(cef_build);
        let partial = cef_root.join(format!(".{name}-{}.part", &artifact.sha256[..16]));
        *active = Some((partial.clone(), artifact.size));
        let staging = cef_root.join(format!(".{name}.staging-{}-{}", std::process::id(), STAGING_SEQ.fetch_add(1, Ordering::Relaxed)));
        self.install_stage(
            &cef_root,
            &dest,
            &partial,
            &staging,
            cef_runtime::CEF_BUNDLE_NAME,
            artifact,
            progress,
            low,
            || cef_runtime::is_complete(&dest) && source::accepts_cef_install(&dest),
            || cef_runtime::discard(root, cef_build),
            |stage| {
                if !cef_runtime::is_complete(stage) {
                    return Err(Cut::Rejected(Fault::Corrupt));
                }
                #[cfg(windows)]
                unpack::grant_sandbox_rx(&stage.join(cef_runtime::CEF_BUNDLE_NAME))
                    .map_err(|e| Cut::Failed(Fault::Write(format!("sandbox permissions: {e}"))))?;
                Ok(())
            },
        )
    }

    #[cfg(target_os = "macos")]
    #[allow(clippy::too_many_arguments)]
    fn install_macos_split(
        &self,
        root: &Path,
        version: Version,
        cef: &Artifact,
        wrapper: &Artifact,
        fallback: Option<&Artifact>,
        active: &mut Option<(PathBuf, u64)>,
        low: &Arc<AtomicBool>,
    ) -> Result<(), Cut> {
        std::fs::create_dir_all(root).map_err(|e| Cut::Failed(err_write(&e)))?;
        installer::sweep_unpacking(root);
        let dest = root.join(version.to_string());
        let already_installed = || installer::is_complete(&dest) && source::accepts_install(&dest);
        if already_installed() {
            return Ok(());
        }
        let cef_ready = cef_runtime::is_installed(root, version.cef);
        let progress_total = if cef_ready {
            log(&format!(
                "browser engine: reusing installed CEF {} (downloading {} KB wrapper)",
                cef_runtime::format_cef(version.cef),
                wrapper.size.div_ceil(1_000),
            ));
            wrapper.size
        } else {
            wrapper.size.saturating_add(cef.size)
        };
        let partial = root.join(format!(".{version}-{}.part", &wrapper.sha256[..16]));
        *active = Some((partial.clone(), wrapper.size));
        let staging = root.join(format!(".{version}.staging-{}-{}", std::process::id(), STAGING_SEQ.fetch_add(1, Ordering::Relaxed)));
        let have = std::fs::metadata(&partial).map_or(0, |m| m.len()).min(wrapper.size);
        let need = (wrapper.size - have).saturating_add(wrapper.size.saturating_mul(3));
        let headroom = if self.ctl.mode() == Some(Mode::Launch) { LAUNCH_HEADROOM } else { 0 };
        if let Some(free) = background::free_space(root).filter(|&free| free < need.saturating_add(headroom)) {
            return Err(Cut::Failed(Fault::NoSpace { need, free }));
        }
        std::fs::remove_dir_all(&staging).ok();
        std::fs::create_dir_all(&staging).map_err(|e| Cut::Failed(err_write(&e)))?;
        self.ctl.files(Files::Open);
        let fetched = self.fetch_macos_wrapper(wrapper, &partial, &staging, (0, progress_total), low);
        self.ctl.files(Files::Closed);
        if matches!(fetched, Err(Cut::Failed(Fault::Busy))) && self.follow(&partial, wrapper.size, 0, progress_total) {
            std::fs::remove_dir_all(&staging).ok();
            return Err(Cut::Stopped);
        }
        if matches!(fetched, Err(Cut::Rejected(_))) {
            std::fs::remove_file(&partial).ok();
        }
        if let Err(cut) = fetched {
            if !(matches!(cut, Cut::Stopped) && self.ctl.mode().is_none()) {
                std::fs::remove_dir_all(&staging).ok();
            }
            return Err(cut);
        }

        let app_bundle = staging.join(ENGINE_BUNDLE_NAME);
        if matches!(wrapper.trust, source::Trust::Publisher(_)) && !cef_runtime::seals_framework(&app_bundle) {
            std::fs::remove_dir_all(&staging).ok();
            std::fs::remove_file(&partial).ok();
            if let Some(combined) = fallback {
                log("browser engine: macOS split wrapper does not seal Chromium Embedded Framework.framework; falling back to combined archive");
                return self.install_engine(root, version, combined, false, (0, combined.size), active, low);
            }
            return Err(Cut::Rejected(Fault::Untrusted(installer::Distrust::Unsigned {
                file: ENGINE_BUNDLE_NAME.to_owned(),
            })));
        }

        if !cef_ready
            && let Err(cut) = self.install_cef(root, version.cef, cef, (wrapper.size, progress_total), active, low)
        {
            std::fs::remove_dir_all(&staging).ok();
            return Err(cut);
        }

        let cef_dir = cef_runtime::cef_dir(root, version.cef);
        if let Err(err) = cef_runtime::clone_into_bundle(&cef_dir, &app_bundle) {
            std::fs::remove_dir_all(&staging).ok();
            if matches!(err, Fault::Corrupt) {
                cef_runtime::discard(root, version.cef);
            }
            return Err(Cut::Failed(err));
        }

        self.ctl.report(EngineStatus::Verifying);
        self.keep_pace(low);
        if let Err(err) = crate::trust::verify_bundle(&wrapper.trust, &app_bundle) {
            std::fs::remove_dir_all(&staging).ok();
            std::fs::remove_file(&partial).ok();
            cef_runtime::discard(root, version.cef);
            if let Some(combined) = fallback {
                log(&format!(
                    "browser engine: joined macOS split bundle failed signature verification ({err}); falling back to combined archive"
                ));
                return self.install_engine(root, version, combined, false, (0, combined.size), active, low);
            }
            return Err(Cut::Rejected(err));
        }
        rune::marks::mark("browser.engine.verified");

        if !installer::is_complete(&staging) {
            std::fs::remove_dir_all(&staging).ok();
            std::fs::remove_file(&partial).ok();
            return Err(Cut::Rejected(Fault::Corrupt));
        }
        if let Err(e) = std::fs::write(staging.join(installer::TRUST_MARKER), source::marker(&wrapper.trust, &wrapper.sha256)) {
            std::fs::remove_dir_all(&staging).ok();
            return Err(Cut::Failed(err_write(&e)));
        }
        if std::fs::symlink_metadata(&dest).is_ok() && !already_installed() {
            if installer::is_reparse_or_symlink(&dest) {
                std::fs::remove_dir_all(&staging).ok();
                return Err(Cut::Failed(Fault::Write("refusing to replace a link at the engine install path".into())));
            }
            installer::discard(root, version);
        }
        let done = match std::fs::rename(&staging, &dest) {
            Ok(()) => Ok(()),
            Err(_) if already_installed() => Ok(()),
            Err(e) => Err(Cut::Failed(err_write(&e))),
        };
        if done.is_ok() {
            std::fs::remove_file(&partial).ok();
        }
        std::fs::remove_dir_all(&staging).ok();
        done
    }

    #[cfg(target_os = "macos")]
    fn fetch_macos_wrapper(
        &self,
        artifact: &Artifact,
        partial: &Path,
        staging: &Path,
        (progress_base, progress_total): (u64, u64),
        low: &Arc<AtomicBool>,
    ) -> Result<(), Cut> {
        let mut progress = |downloaded_bytes: u64, _total: u64| {
            self.ctl.report(EngineStatus::Downloading {
                downloaded_bytes: progress_base.saturating_add(downloaded_bytes),
                total_bytes: Some(progress_total),
            });
        };
        let mut checked = Instant::now();
        let mut pace = || {
            let Some(mode) = self.ctl.mode() else { return Pace::Stop };
            self.pace_thread(mode, true, low);
            if mode == Mode::Urgent {
                return Pace::Full;
            }
            if checked.elapsed() >= PAUSE_CHECK {
                checked = Instant::now();
                if background::pause_reason(mode == Mode::Update).is_some() {
                    return Pace::Stop;
                }
            }
            if mode == Mode::Update { Pace::Limit(BACKGROUND_RATE) } else { Pace::Quiet }
        };
        let tar_zst = artifact.url.split('?').next().is_some_and(|u| u.ends_with(".tar.zst"));
        let mut body = Body::open(&artifact.url, partial, artifact.size, &mut progress, &mut pace, low).map_err(Cut::Failed)?;
        if body.resumed_at() > 0 {
            log(&format!(
                "browser engine: the download goes on from {} of {} MB",
                body.resumed_at() / 1_000_000,
                artifact.size.div_ceil(1_000_000),
            ));
        }
        if std::io::copy(&mut body, &mut std::io::sink()).is_err() {
            return Err(body.cut().cloned().unwrap_or(Cut::Failed(Fault::Interrupted { have: 0, total: artifact.size })));
        }
        let sha256 = body.finish()?;
        rune::marks::mark("browser.engine.downloaded");
        self.ctl.report(EngineStatus::Verifying);
        if sha256 != artifact.sha256 {
            return Err(Cut::Rejected(Fault::Corrupt));
        }
        self.keep_pace(low);
        if tar_zst {
            let mut archive = std::io::BufReader::new(std::fs::File::open(partial).map_err(|e| Cut::Failed(err_write(&e)))?);
            let mut unpacked = |_file: &Path| {
                self.keep_pace(low);
            };
            unpack::tar_zst(&mut archive, staging, &mut unpacked).map_err(unpack::UnpackError::cut)?;
        } else {
            unzip(partial, staging)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn install_engine(
        &self,
        root: &Path,
        version: Version,
        artifact: &Artifact,
        split_cef: bool,
        progress: (u64, u64),
        active: &mut Option<(PathBuf, u64)>,
        low: &Arc<AtomicBool>,
    ) -> Result<(), Cut> {
        std::fs::create_dir_all(root).map_err(|e| Cut::Failed(err_write(&e)))?;
        installer::sweep_unpacking(root);
        let dest = root.join(version.to_string());
        if installer::is_complete(&dest) && source::accepts_install(&dest) {
            return Ok(());
        }
        let partial = root.join(format!(".{version}-{}.part", &artifact.sha256[..16]));
        *active = Some((partial.clone(), artifact.size));
        let staging = root.join(format!(".{version}.staging-{}-{}", std::process::id(), STAGING_SEQ.fetch_add(1, Ordering::Relaxed)));
        self.install_stage(
            root,
            &dest,
            &partial,
            &staging,
            ENGINE_BUNDLE_NAME,
            artifact,
            progress,
            low,
            || installer::is_complete(&dest) && source::accepts_install(&dest),
            || installer::discard(root, version),
            |stage| {
                #[cfg(not(target_os = "macos"))]
                if split_cef {
                    let cef_dir = cef_runtime::cef_dir(root, version.cef);
                    cef_runtime::link_into_bundle(&cef_dir, &stage.join(ENGINE_BUNDLE_NAME))
                        .map_err(|err| {
                            if matches!(err, Fault::Corrupt) {
                                cef_runtime::discard(root, version.cef);
                            }
                            Cut::Failed(err)
                        })?;
                }
                #[cfg(target_os = "macos")]
                let _ = split_cef;
                if !installer::is_complete(stage) {
                    return Err(Cut::Rejected(Fault::Corrupt));
                }
                #[cfg(windows)]
                unpack::grant_sandbox_rx(&stage.join(ENGINE_BUNDLE_NAME))
                    .map_err(|e| Cut::Failed(Fault::Write(format!("sandbox permissions: {e}"))))?;
                #[cfg(target_os = "linux")]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let bin = installer::bin_in(stage);
                    for program in [bin.with_file_name("opencode-browser-engine-helper"), bin] {
                        let executable = program.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o100 != 0);
                        if !executable {
                            return Err(Cut::Rejected(Fault::Corrupt));
                        }
                    }
                }
                Ok(())
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn install_stage(
        &self,
        parent: &Path,
        dest: &Path,
        partial: &Path,
        staging: &Path,
        bundle_name: &str,
        artifact: &Artifact,
        progress: (u64, u64),
        low: &Arc<AtomicBool>,
        already_installed: impl Fn() -> bool,
        discard_existing: impl FnOnce(),
        finalize: impl FnOnce(&Path) -> Result<(), Cut>,
    ) -> Result<(), Cut> {
        let have = std::fs::metadata(partial).map_or(0, |m| m.len()).min(artifact.size);
        let need = (artifact.size - have).saturating_add(artifact.size.saturating_mul(3));
        let headroom = if self.ctl.mode() == Some(Mode::Launch) { LAUNCH_HEADROOM } else { 0 };
        if let Some(free) = background::free_space(parent).filter(|&free| free < need.saturating_add(headroom)) {
            return Err(Cut::Failed(Fault::NoSpace { need, free }));
        }
        std::fs::remove_dir_all(staging).ok();
        std::fs::create_dir_all(staging).map_err(|e| Cut::Failed(err_write(&e)))?;
        self.ctl.files(Files::Open);
        let result = self.fetch_artifact(artifact, partial, staging, bundle_name, progress, low, finalize);
        self.ctl.files(Files::Closed);
        if matches!(result, Err(Cut::Failed(Fault::Busy))) && self.follow(partial, artifact.size, progress.0, progress.1) {
            std::fs::remove_dir_all(staging).ok();
            return Err(Cut::Stopped);
        }
        if matches!(result, Err(Cut::Rejected(_))) {
            std::fs::remove_file(partial).ok();
        }
        let done = result.and_then(|()| {
            if std::fs::symlink_metadata(dest).is_ok() && !already_installed() {
                if installer::is_reparse_or_symlink(dest) {
                    return Err(Cut::Failed(Fault::Write("refusing to replace a link at the engine install path".into())));
                }
                discard_existing();
            }
            match std::fs::rename(staging, dest) {
                Ok(()) => Ok(()),
                Err(_) if already_installed() => Ok(()),
                Err(e) => Err(Cut::Failed(err_write(&e))),
            }
        });
        if done.is_ok() {
            std::fs::remove_file(partial).ok();
        }
        if !(matches!(done, Err(Cut::Stopped)) && self.ctl.mode().is_none()) {
            std::fs::remove_dir_all(staging).ok();
        }
        done
    }

    #[allow(clippy::too_many_arguments)]
    fn fetch_artifact(
        &self,
        artifact: &Artifact,
        partial: &Path,
        staging: &Path,
        bundle_name: &str,
        (progress_base, progress_total): (u64, u64),
        low: &Arc<AtomicBool>,
        finalize: impl FnOnce(&Path) -> Result<(), Cut>,
    ) -> Result<(), Cut> {
        let mut progress = |downloaded_bytes: u64, _total: u64| {
            self.ctl.report(EngineStatus::Downloading {
                downloaded_bytes: progress_base.saturating_add(downloaded_bytes),
                total_bytes: Some(progress_total),
            });
        };
        let mut checked = Instant::now();
        let mut pace = || {
            let Some(mode) = self.ctl.mode() else { return Pace::Stop };
            self.pace_thread(mode, true, low);
            if mode == Mode::Urgent {
                return Pace::Full;
            }
            if checked.elapsed() >= PAUSE_CHECK {
                checked = Instant::now();
                if background::pause_reason(mode == Mode::Update).is_some() {
                    return Pace::Stop;
                }
            }
            if mode == Mode::Update { Pace::Limit(BACKGROUND_RATE) } else { Pace::Quiet }
        };
        let verifier = Verifier::new(&artifact.trust);
        let mut unpacked = |file: &Path| {
            self.keep_pace(low);
            verifier.file(file);
        };
        let tar_zst = artifact.url.split('?').next().is_some_and(|u| u.ends_with(".tar.zst"));
        #[cfg(not(target_os = "macos"))]
        if !tar_zst {
            return Err(Cut::Rejected(Fault::Corrupt));
        }
        let mut body = Body::open(&artifact.url, partial, artifact.size, &mut progress, &mut pace, low).map_err(Cut::Failed)?;
        let stream_unpack = tar_zst && body.resumed_at() == 0;
        if body.resumed_at() > 0 {
            log(&format!(
                "browser engine: the download goes on from {} of {} MB",
                body.resumed_at() / 1_000_000,
                artifact.size.div_ceil(1_000_000),
            ));
        }
        let streamed = if stream_unpack {
            unpack::tar_zst(&mut body, staging, &mut unpacked).map_err(unpack::UnpackError::cut)
        } else {
            std::io::copy(&mut body, &mut std::io::sink())
                .map(|_| ())
                .map_err(|_| Cut::Failed(Fault::Interrupted { have: 0, total: artifact.size }))
        };
        if let Err(cut) = streamed {
            return Err(body.cut().cloned().unwrap_or(cut));
        }
        let sha256 = body.finish()?;

        rune::marks::mark("browser.engine.downloaded");
        self.ctl.report(EngineStatus::Verifying);
        if sha256 != artifact.sha256 {
            return Err(Cut::Rejected(Fault::Corrupt));
        }
        self.keep_pace(low);
        if tar_zst && !stream_unpack {
            let mut archive = std::io::BufReader::new(std::fs::File::open(partial).map_err(|e| Cut::Failed(err_write(&e)))?);
            unpack::tar_zst(&mut archive, staging, &mut unpacked).map_err(unpack::UnpackError::cut)?;
        }
        #[cfg(target_os = "macos")]
        if !tar_zst {
            unzip(partial, staging)?;
        }
        self.keep_pace(low);
        verifier.finish(&staging.join(bundle_name)).map_err(Cut::Rejected)?;
        rune::marks::mark("browser.engine.verified");
        finalize(staging)?;
        std::fs::write(staging.join(installer::TRUST_MARKER), source::marker(&artifact.trust, &artifact.sha256))
            .map_err(|e| Cut::Failed(err_write(&e)))?;
        Ok(())
    }

    fn pace_thread(&self, mode: Mode, working: bool, low: &AtomicBool) {
        let want = match mode {
            Mode::Urgent => false,
            Mode::Launch => true,
            Mode::Update => working,
        };
        if low.swap(want, Ordering::Relaxed) != want {
            background::set_background_priority(want);
        }
    }

    fn keep_pace(&self, low: &AtomicBool) {
        if let Some(mode) = self.ctl.mode() {
            self.pace_thread(mode, true, low);
        }
    }
}

fn retry_after(fault: &Fault, attempts: u32, mode: Mode) -> Option<Duration> {
    let backoff = Duration::from_secs(15 << attempts.min(6)).min(Duration::from_secs(15 * 60));
    let more = attempts < MAX_ATTEMPTS;
    match fault {
        Fault::Unreachable { .. } | Fault::Interrupted { .. } => (more || (mode == Mode::Launch && !source::local())).then_some(backoff),
        Fault::Server { .. } | Fault::Blocked { .. } | Fault::Unexpected { .. } => more.then_some(backoff),
        Fault::Corrupt | Fault::Untrusted(_) => (attempts < 2).then_some(backoff),
        _ => None,
    }
}

fn network_fault(fault: &Fault) -> bool {
    matches!(fault, Fault::Unreachable { .. } | Fault::Interrupted { .. } | Fault::Server { .. } | Fault::Blocked { .. } | Fault::Unexpected { .. })
}

fn unlocked(partial: &Path) -> bool {
    match std::fs::OpenOptions::new().read(true).write(true).open(partial) {
        Ok(file) => file.try_lock().is_ok(),
        Err(err) => err.kind() == std::io::ErrorKind::NotFound,
    }
}

#[cfg(target_os = "macos")]
fn unzip(archive: &Path, staging: &Path) -> Result<(), Cut> {
    let ok = std::process::Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(archive).arg(staging).status().is_ok_and(|s| s.success());
    if ok { Ok(()) } else { Err(Cut::Rejected(Fault::Corrupt)) }
}

fn tell(shared: &Mutex<SharedEngine>, waker: Option<&Waker>, event: EngineEvent) -> Option<Waker> {
    matches!(shared.lock().unwrap_or_else(PoisonError::into_inner).step(event), EngineEffect::Wake).then(|| waker.cloned()).flatten()
}

fn wake_all(wakes: Vec<Waker>) {
    for wake in wakes {
        wake();
    }
}

fn set(shared: &Mutex<SharedEngine>, waker: Option<&Waker>, next: EngineStatus) {
    if let Some(wake) = tell(shared, waker, EngineEvent::InstallStatus(next)) {
        wake();
    }
}

fn log(line: &str) {
    eprintln!("{line}");
}