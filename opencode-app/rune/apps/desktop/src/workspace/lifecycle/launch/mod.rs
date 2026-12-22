
mod boot;
#[cfg(not(target_arch = "wasm32"))]
pub mod drive;
#[cfg(target_os = "windows")]
pub mod compat_layer;
#[cfg(target_os = "windows")]
pub mod image_pages;
#[cfg(target_os = "linux")]
#[path = "image_pages_linux.rs"]
pub mod image_pages;
#[cfg(target_os = "windows")]
pub mod io_trace;
pub mod last_exit;
mod network;
mod onboarding;
pub mod saved;
mod shifts;
pub mod trace;

#[cfg(target_arch = "wasm32")]
pub use boot::start_first_reads;
pub use saved::{catalog as saved_catalog, gutters as saved_gutters, list as saved_list};
#[cfg(windows)]
#[cfg(windows)]
pub use boot::leave_install_folder;
#[cfg(windows)]
pub use boot::warm_gpu_if_asked;
pub use boot::{
    Accepted, FIRST_PATIENCE, First, GRACE, Ready, defer, deferred, initial_server, window_title,
};
#[cfg(not(target_arch = "wasm32"))]
pub use boot::{
    apply_app_icon, attach_console, head_start, instance_id, print_version_if_asked, product, unwind_check_if_asked, write_profile,
};

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use opencode_kit::client::Server;
use rune::Tx;
use rune::machine::Effects;
use rune::time::Instant;

use crate::reconnect::ServerId;
use crate::{App, Route, Source};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Again {
    pub retries: u32,
    pub quiet: bool,
}

#[derive(Debug, Default)]
pub enum Phase {
    Waiting { beta_tabs: bool, fallback_fixture: bool },
    Probing { rx: Receiver<Ready>, again: Option<Again>, accepted: Accepted, defer_plugins: bool },
    Unlisted,
    Offline { retries: u32, retry_at: f64, health_version: u64 },
    #[default]
    Connected,
}

pub enum LaunchEvent {
    Start,
    DeferPlugins,
    Retry { quiet: bool },
    NetworkUp,
    Tick { now: f64 },
    Answering,
    Landed { reached: Option<bool>, now: f64, health_version: u64 },
}

#[derive(Debug, PartialEq)]
pub enum LaunchEffect {
    Probe { beta_tabs: bool, fallback_fixture: bool, again: Option<Again>, grace: Duration },
    Connect,
    Unreachable,
    Fixture,
    StartPlugins,
    WakeAt(f64),
    Repaint,
}

impl Phase {
    pub fn step(&mut self, event: LaunchEvent, grace: Duration) -> Effects<LaunchEffect> {
        use LaunchEffect::*;
        match (std::mem::take(self), event) {
            (Phase::Waiting { beta_tabs, fallback_fixture }, LaunchEvent::Start) => {
                Effects::one(Probe { beta_tabs, fallback_fixture, again: None, grace })
            }
            (Phase::Connected, LaunchEvent::Start) => Effects::one(Connect),
            (Phase::Probing { rx, again, accepted, .. }, LaunchEvent::DeferPlugins) => {
                *self = Phase::Probing { rx, again, accepted, defer_plugins: true };
                Effects::none()
            }
            (Phase::Offline { retries, .. }, LaunchEvent::Retry { quiet }) => {
                Effects::two(Repaint, Probe { beta_tabs: false, fallback_fixture: false, again: Some(Again { retries, quiet }), grace: if quiet { Duration::ZERO } else { grace } })
            }
            (Phase::Offline { .. }, LaunchEvent::NetworkUp) => Effects::one(Probe { beta_tabs: false, fallback_fixture: false, again: Some(Again { retries: 0, quiet: true }), grace: Duration::ZERO }),
            (Phase::Offline { retries, .. }, LaunchEvent::Answering) => {
                Effects::one(Probe { beta_tabs: false, fallback_fixture: false, again: Some(Again { retries, quiet: true }), grace: Duration::ZERO })
            }
            (Phase::Offline { retries, retry_at, .. }, LaunchEvent::Tick { now }) if now + 1e-3 >= retry_at => {
                Effects::one(Probe { beta_tabs: false, fallback_fixture: false, again: Some(Again { retries, quiet: true }), grace: Duration::ZERO })
            }
            (Phase::Offline { retries, retry_at, health_version }, LaunchEvent::Tick { .. }) => {
                *self = Phase::Offline { retries, retry_at, health_version };
                Effects::none()
            }
            (Phase::Probing { again, defer_plugins, .. }, LaunchEvent::Landed { reached: Some(true), .. }) => {
                *self = Phase::Connected;
                let _ = again;
                let mut effects = Effects::two(Repaint, Connect);
                effects.extend(defer_plugins.then_some(StartPlugins));
                effects
            }
            (Phase::Probing { defer_plugins, .. }, LaunchEvent::Landed { reached: None, .. }) => {
                *self = Phase::Connected;
                let mut effects = Effects::two(Repaint, Fixture);
                effects.extend(defer_plugins.then_some(StartPlugins));
                effects
            }
            (Phase::Probing { again, defer_plugins, .. }, LaunchEvent::Landed { reached: Some(false), now, health_version }) => {
                let retries = again.map_or(0, |a| a.retries);
                let retry_at = now + retry_delay(retries);
                *self = Phase::Offline { retries: retries.saturating_add(1), retry_at, health_version };
                let wake = Some(WakeAt(retry_at));
                let plugins = defer_plugins.then_some(StartPlugins);
                if again.is_some_and(|a| a.quiet) {
                    let mut effects = Effects::none();
                    effects.extend(wake);
                    effects.extend(plugins);
                    return effects;
                }
                let mut effects = Effects::two(Repaint, Unreachable);
                effects.extend(wake);
                effects.extend(plugins);
                effects
            }
            (phase, _) => {
                *self = phase;
                Effects::none()
            }
        }
    }

    pub fn offline(&self) -> bool {
        matches!(self, Phase::Unlisted | Phase::Offline { .. } | Phase::Probing { again: Some(_), .. })
    }

    pub fn checking(&self) -> bool {
        matches!(self, Phase::Probing { again: None | Some(Again { quiet: false, .. }), .. })
    }

    pub fn waiting(&self) -> bool {
        matches!(self, Phase::Waiting { .. } | Phase::Probing { again: None, .. })
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum EngineFetch {
    #[default]
    NotYet,
    Owed { since: f64 },
    Asked,
}

#[cfg(not(target_arch = "wasm32"))]
const ENGINE_FETCH_LATEST: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum SavedWrite {
    #[default]
    Idle,
    Owed { at: f64 },
}

const SAVED_WRITE_AFTER: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Launch {
    network_change: Option<std::sync::Arc<network::Change>>,
    saved_write: SavedWrite,
    #[cfg(not(target_arch = "wasm32"))]
    engine_fetch: EngineFetch,
    pub inbox_wake: Option<rune::Waker>,
    phases: std::collections::HashMap<ServerId, Phase>,
    pub cold_transcript: Option<crate::restore::ColdTranscript>,
    pub shown_read: Option<String>,
    pub grace: Option<Duration>,
    pub story_addr: Option<String>,
    pub early_page: Option<crate::session_pages::Early>,
    pub saved_list: Option<saved_list::SavedList>,
    pub page_tab: saved::page_tab::PageTab,
    #[cfg(not(target_arch = "wasm32"))]
    early: Option<Early>,
}

#[cfg(not(target_arch = "wasm32"))]
struct Early {
    server: ServerId,
    rx: Receiver<Ready>,
    accepted: Accepted,
    beta_tabs: bool,
    fallback_fixture: bool,
    grace: Duration,
    wake: std::sync::Arc<std::sync::OnceLock<rune::Waker>>,
}

impl Launch {
    pub fn phase(&self, server: &str) -> Option<&Phase> {
        self.phases.get(server)
    }

    pub fn set_phase(&mut self, server: &str, phase: Phase) {
        self.phases.insert(server.to_owned(), phase);
    }

    pub fn forget(&mut self, server: &str) {
        self.phases.remove(server);
    }

    pub(crate) fn connected_stamp(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut count = 0usize;
        let mut xor = 0u64;
        for (id, phase) in &self.phases {
            if matches!(phase, Phase::Connected) {
                count += 1;
                let mut eh = std::collections::hash_map::DefaultHasher::new();
                id.hash(&mut eh);
                xor ^= eh.finish();
            }
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (count, xor).hash(&mut h);
        h.finish()
    }
}

pub(crate) fn story_offline(s: &mut App, checking: bool) {
    let Some(server) = window_server(s) else { return };
    let phase = if checking {
        let (answer, rx) = std::sync::mpsc::channel();
        std::mem::forget(answer);
        Phase::Probing { rx, again: Some(Again { retries: 0, quiet: false }), accepted: Accepted::default(), defer_plugins: false }
    } else {
        Phase::Offline { retries: 0, retry_at: f64::INFINITY, health_version: 0 }
    };
    s.launch.set_phase(&server, phase);
}

fn retry_delay(attempt: u32) -> f64 {
    (1.0 * 2_f64.powi(attempt.min(4) as i32)).min(10.0)
}

pub(crate) fn network_available(s: &mut App, tx: &mut Tx) {
    if !s.live() {
        return;
    }
    Server::wake_reconnects();
    crate::servers::health::retry_quiet(s, tx);
    #[cfg(not(target_arch = "wasm32"))]
    s.workspace_panes.browser.host.network_changed();
    for key in s.checkout.keys() {
        crate::reconnect::step_link(s, key.as_str(), opencode_kit::servers::link::Event::NetworkChanged, tx);
        let _ = crate::servers::runtime::with_server(s, &key, |s| {
            step(s, LaunchEvent::NetworkUp, tx);
            s.pump_outbox();
        });
    }
}

pub fn setup(s: &mut App) {
    if !deferred() {
        s.checkout.boot = crate::servers::runtime::Boot::Ready;
    }
    if matches!(window_phase(s), None | Some(Phase::Connected)) {
        start(s, &mut Tx::default());
    }
    #[cfg(target_arch = "wasm32")]
    if matches!(window_phase(s), Some(Phase::Waiting { .. })) {
        start(s, &mut Tx::default());
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let (Some(&Phase::Waiting { beta_tabs, fallback_fixture }), Some(server)) = (window_phase(s), window_server(s)) {
        let grace = probe_grace(s, &server);
        let wake = std::sync::Arc::new(std::sync::OnceLock::<rune::Waker>::new());
        let late = wake.clone();
        let (rx, accepted) = boot::spawn_probe_waking(
            s,
            beta_tabs,
            fallback_fixture,
            grace,
            false,
            Some(std::sync::Arc::new(move || {
                if let Some(wake) = late.get() {
                    wake();
                }
            })),
        );
        s.launch.early = Some(Early { server, rx, accepted, beta_tabs, fallback_fixture, grace, wake });
    }
}

fn probe_grace(s: &App, server: &str) -> Duration {
    if server == opencode_kit::servers::ServerKey::SIDECAR || server == opencode_kit::client::DEFAULT_SERVER || s.launch.grace.is_some() {
        s.launch.grace.unwrap_or(GRACE)
    } else {
        Duration::ZERO
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn take_early(s: &mut App, server: &str, beta_tabs: bool, fallback_fixture: bool, grace: Duration, tx: &mut Tx) -> Option<(Receiver<Ready>, Accepted)> {
    if s.launch.early.as_ref().is_none_or(|e| e.server != server) {
        return None;
    }
    let early = s.launch.early.take()?;
    if (early.beta_tabs, early.fallback_fixture, early.grace) != (beta_tabs, fallback_fixture, grace) {
        return None;
    }
    if let Some(wake) = s.launch.inbox_wake.clone().or_else(|| (*s.waker).clone()) {
        early.wake.set(wake).ok();
    }
    tx.wake_after(Duration::ZERO);
    Some((early.rx, early.accepted))
}

pub(crate) fn window_server(s: &App) -> Option<ServerId> {
    Some(crate::servers::runtime::active(s).as_str().to_owned())
}

fn window_phase(s: &App) -> Option<&Phase> {
    s.launch.phase(crate::servers::runtime::active(s).as_str())
}

pub fn offline(s: &App) -> bool {
    window_phase(s).is_some_and(Phase::offline)
}

pub fn waiting(s: &App) -> bool {
    window_phase(s).is_some_and(Phase::waiting)
}

pub fn checking(s: &App) -> bool {
    window_phase(s).is_some_and(Phase::checking)
}

pub fn inbox_waker(handle: rune::AppHandle<App>) -> rune::Waker {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let pending = Arc::new(AtomicBool::new(false));
    Arc::new(move || {
        if pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let pending = pending.clone();
        handle.update_if(move |_, tx| {
            pending.store(false, Ordering::Release);
            tx.wake_after(Duration::ZERO);
            false
        });
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn browser_waker(handle: rune::AppHandle<App>) -> rune::Waker {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let pending = Arc::new(AtomicBool::new(false));
    Arc::new(move || {
        if pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let pending = pending.clone();
        handle.update_if(move |s, tx| {
            pending.store(false, Ordering::Release);
            crate::surfaces::browser::rpc::express::poll(s);
            let changed = s.poll_browser();
            let rpc_changed = crate::surfaces::browser::rpc::poll(s, tx);
            if !changed
                && !rpc_changed
                && let Some(at) = s.workspace_panes.browser.host.scroll_cursor_wake_at()
            {
                tx.wake_after(at.saturating_duration_since(rune::time::Instant::now()));
            }
            changed | rpc_changed
        });
    })
}

pub fn ready(s: &mut App, tx: &mut Tx) -> bool {
    if s.live() {
        s.launch.network_change = (*s.waker).clone().and_then(network::subscribe);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(wake) = s.launch.inbox_wake.clone().or_else(|| (*s.waker).clone()) {
            crate::servers::sidecar::register_wake(wake);
        }
    }
    crate::plugin_host::doze_owed(s);
    crate::menubar::refresh();
    crate::updater::start_if_packaged(s);
    #[cfg(not(target_arch = "wasm32"))]
    {
        s.launch.engine_fetch = EngineFetch::Owed { since: *s.clock };
        tx.wake_after(ENGINE_FETCH_LATEST);
    }
    crate::notifications::settle_identity();
    last_exit::presented();
    if s.persists() {
        crate::windows::reopen::expire(*s.now_ms);
        #[cfg(not(target_arch = "wasm32"))]
        crate::windows::reopen::sweep_lost(*s.now_ms);
    }
    s.checkout.boot = crate::servers::runtime::Boot::Ready;
    #[cfg(not(target_arch = "wasm32"))]
    start(s, tx);
    if cfg!(target_arch = "wasm32") && matches!(window_phase(s), Some(Phase::Probing { .. })) {
        step(s, LaunchEvent::DeferPlugins, tx);
        return false;
    }
    let started = crate::plugin_host::first_frame(s);
    if started {
        tx.instant();
    }
    started
}


pub fn retry(s: &mut App, tx: &mut Tx) {
    step(s, LaunchEvent::Retry { quiet: false }, tx);
}

pub(crate) fn start(s: &mut App, tx: &mut Tx) {
    let Some(server) = window_server(s) else { return boot::connect(s, tx) };
    if s.launch.phase(&server).is_none() {
        s.launch.set_phase(&server, Phase::Connected);
    }
    step(s, LaunchEvent::Start, tx);
}

fn step(s: &mut App, event: LaunchEvent, tx: &mut Tx) -> bool {
    let Some(server) = window_server(s) else { return false };
    let grace = probe_grace(s, &server);
    let Some(mut phase) = s.launch.phases.remove(&server) else { return false };
    let effects = phase.step(event, grace);
    s.launch.set_phase(&server, phase);
    let mut changed = false;
    for effect in effects {
        match effect {
            LaunchEffect::Probe { beta_tabs, fallback_fixture, again, grace } => {
                #[cfg(not(target_arch = "wasm32"))]
                let early = if again.is_none() { take_early(s, &server, beta_tabs, fallback_fixture, grace, tx) } else { None };
                #[cfg(target_arch = "wasm32")]
                let early = None;
                let (rx, accepted) = early.unwrap_or_else(|| boot::spawn_probe(s, beta_tabs, fallback_fixture, grace, again.is_some()));
                s.launch.set_phase(&server, Phase::Probing { rx, again, accepted, defer_plugins: false });
            }
            LaunchEffect::Connect => boot::connect(s, tx),
            LaunchEffect::Unreachable => {
                let now = *s.clock;
                changed |= crate::reconnect::step_link(s, &server, opencode_kit::servers::link::Event::Unreachable { now }, tx);
            }
            LaunchEffect::Fixture => {}
            LaunchEffect::StartPlugins => {
                if crate::plugin_host::first_frame(s) {
                    tx.instant();
                }
            }
            LaunchEffect::WakeAt(at) => tx.wake_after(Duration::from_secs_f64((at - *s.clock).max(0.0))),
            LaunchEffect::Repaint => {
                tx.instant();
                changed = true;
            }
        }
    }
    changed
}

fn harness_network_change(s: &App, tx: &mut Tx) {
    static AT: std::sync::OnceLock<Option<f64>> = std::sync::OnceLock::new();
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let Some(at) = *AT.get_or_init(|| crate::arg("--harness-network-change").and_then(|v| v.parse().ok())) else {
        return;
    };
    if DONE.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    if *s.clock + 1e-9 < at {
        tx.wake_at(at);
        return;
    }
    DONE.store(true, std::sync::atomic::Ordering::Relaxed);
    rune::marks::mark("harness.network_change");
    network::simulate();
}

fn first_reads_slow(s: &mut App, tx: &mut Tx) -> bool {
    let Some(Phase::Probing { again: None, accepted, .. }) = window_phase(s) else { return false };
    let Some(at) = accepted.get() else { return false };
    let left = (*at + FIRST_PATIENCE).saturating_duration_since(Instant::now());
    if !left.is_zero() {
        tx.wake_after(left);
        return false;
    }
    let Some(server) = window_server(s) else { return false };
    use opencode_kit::servers::link::{Event, Link};
    if !matches!(crate::reconnect::link_of(s, &server), Link::Online | Link::Connecting) {
        return false;
    }
    let now = *s.clock;
    rune::marks::mark("link.slow");
    crate::reconnect::step_link(s, &server, Event::FirstReadsSlow { now }, tx)
}

#[cfg(not(target_arch = "wasm32"))]
fn engine_fetch(s: &mut App) {
    let EngineFetch::Owed { since } = s.launch.engine_fetch else { return };
    let late = *s.clock - since + 0.05 >= ENGINE_FETCH_LATEST.as_secs_f64();
    let input_ready = crate::headless() || rune::marks::marks().iter().any(|(name, _)| *name == "input.ready");
    if (waiting(s) && !late) || !input_ready {
        return;
    }
    s.launch.engine_fetch = EngineFetch::Asked;
    crate::surfaces::browser::cookie_import::sweep_left_copies();
    if !s.use_mock_browser() && s.plugins.plugin_available(crate::surfaces::browser::PLUGIN) {
        s.workspace_panes.browser.host.fetch_in_background();
    }
}

pub fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let changed = first_reads(s, tx);
    #[cfg(not(target_arch = "wasm32"))]
    engine_fetch(s);
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(after) = crate::windows::open_rest(s) {
        tx.wake_after(after);
    }
    saved_write(s);
    changed
}

fn saved_write(s: &mut App) {
    let SavedWrite::Owed { at } = s.launch.saved_write else { return };
    if *s.clock + 0.05 < at {
        return;
    }
    s.launch.saved_write = SavedWrite::Idle;
    saved_list::save(s);
    saved_catalog::save(s);
    saved_gutters::save(s);
}

fn first_reads(s: &mut App, tx: &mut Tx) -> bool {
    if s.launch.network_change.as_ref().is_some_and(|n| n.take()) {
        network_available(s, tx);
    }
    harness_network_change(s, tx);
    last_exit::poll_debug_drill();
    let now = *s.clock;
    if s.live() && crate::attended() {
        if window_phase(s).is_some_and(|p| matches!(p, Phase::Offline { retry_at, .. } if now + 1e-3 >= *retry_at)) {
            step(s, LaunchEvent::Tick { now }, tx);
        }
        let health_v = crate::servers::health::version();
        if window_phase(s).is_some_and(|p| matches!(p, Phase::Offline { health_version, .. } if *health_version != health_v))
            && matches!(
                crate::servers::health::get(crate::servers::runtime::active(s)),
                Some(opencode_servers::health::Health::Probe(opencode_servers::health::ProbeResult::Healthy { .. }))
            )
        {
            step(s, LaunchEvent::Answering, tx);
        }
    }
    let slow = first_reads_slow(s, tx);
    let stood_in = matches!(window_phase(s), Some(Phase::Probing { .. })) && saved_list::restore(s);
    if stood_in {
        tx.instant();
    }
    let slow = slow || stood_in;
    let Some(Phase::Probing { rx, .. }) = window_phase(s) else { return slow };
    let ready = match rx.try_recv() {
        Ok(r) => r,
        Err(TryRecvError::Empty) => return slow,
        Err(TryRecvError::Disconnected) => Ready {
            server: None,
            beta_tabs: None,
            first: Some(Err("The first server reads stopped".into())),
            page: None,
        },
    };
    let reached = ready.first.as_ref().map(Result::is_ok);
    s.launch.early_page = ready.page;
    rune::marks::mark(if reached == Some(true) { "server.answered" } else { "server.failed" });
    tx.instant();
    let Some(result) = ready.first else {
        step(s, LaunchEvent::Landed { reached, now, health_version: crate::servers::health::version() }, tx);
        s.launch.cold_transcript = None;
        crate::windows::peer::leave_server(s);
        s.transcripts.clear();
        s.tabs.clear();
        *s.route = Route::Home;
        s.load_fixture(crate::FIXTURE);
        return true;
    };
    if crate::servers::runtime::active(s).is_sidecar()
        && let (Some(actual), Source::Live { server, .. }) = (ready.server, &mut *s.source)
    {
        *server = actual.clone();
        crate::servers::runtime::moved(s, &actual);
    }
    if let Some(tabs) = ready.beta_tabs {
        let drafts: Vec<_> = s.tabs.drain(..).filter(crate::tabs::Tab::is_draft).collect();
        *s.tabs = tabs;
        s.tabs.extend(drafts);
    }
    match result {
        Ok(first) => {
            s.apply_first(first);
            rune::marks::mark("server.first_reads");
            step(s, LaunchEvent::Landed { reached, now, health_version: crate::servers::health::version() }, tx);
            s.show_outbox();
            s.pump_outbox();
            true
        }
        Err(e) => {
            let shown = step(s, LaunchEvent::Landed { reached, now, health_version: crate::servers::health::version() }, tx);
            if shown {
                s.diag.status = e.into();
            }
            shown
        }
    }
}