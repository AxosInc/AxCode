
use opencode_kernel::{Phase, Stage};
use opencode_kit::model::Delivery;
use rune::{Tx, Waker};

use crate::{
    App, Route, demo, headless, incoming, launch, plugin_host, stop, storage, submit, telemetry,
    wall_ms, windows,
};

pub(crate) mod stage {
    use super::{Phase, Stage};

    pub const INGEST_HYDRATE: Stage = Stage::new(Phase::Ingest, "ingest.hydrate");
    pub const INGEST_SERVERS: Stage = Stage::new(Phase::Ingest, "ingest.servers");
    pub const INGEST_LOCAL: Stage = Stage::new(Phase::Ingest, "ingest.local");
    pub const INGEST_DISPATCH: Stage = Stage::new(Phase::Ingest, "ingest.dispatch");
    pub const INGEST_SESSION_PRE: Stage = Stage::new(Phase::Ingest, "ingest.session_pre");
    pub const INGEST_PAGES: Stage = Stage::new(Phase::Ingest, "ingest.pages");
    pub const INGEST_STREAM: Stage = Stage::new(Phase::Ingest, "ingest.stream");

    pub const DERIVE_TIMELINE: Stage = Stage::new(Phase::Derive, "derive.timeline");
    pub const DERIVE_SEARCH: Stage = Stage::new(Phase::Derive, "derive.search");
    pub const DERIVE_COMPOSER: Stage = Stage::new(Phase::Derive, "derive.composer");

    pub const REACT_PANELS: Stage = Stage::new(Phase::React, "react.panels");
    pub const REACT_STATUS: Stage = Stage::new(Phase::React, "react.status");
    pub const REACT_SHELL: Stage = Stage::new(Phase::React, "react.shell");

    pub const PERSIST_FLUSH: Stage = Stage::new(Phase::Persist, "persist.flush");

    pub const ALL: &[Stage] = &[
        INGEST_HYDRATE,
        INGEST_SERVERS,
        INGEST_LOCAL,
        INGEST_DISPATCH,
        INGEST_SESSION_PRE,
        INGEST_PAGES,
        INGEST_STREAM,
        DERIVE_TIMELINE,
        DERIVE_SEARCH,
        DERIVE_COMPOSER,
        REACT_PANELS,
        REACT_STATUS,
        REACT_SHELL,
        PERSIST_FLUSH,
    ];
}

#[derive(Default)]
struct TickFrame {
    asked_dock_face: Option<String>,
}

static TICK_FRAME: opencode_kernel::Slot<TickFrame> = opencode_kernel::Slot::new();

impl App {
    pub(crate) fn take_asked_dock_face(&mut self) -> Option<String> {
        self.kernel.slots.get_or_default(&TICK_FRAME).asked_dock_face.take()
    }
}

pub(crate) fn poll_stream(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let asked = s.dock_face();
    s.kernel.slots.get_or_default(&TICK_FRAME).asked_dock_face = asked;
    let mut changed = incoming::poll(s, tx);
    while s.fixture_run.playback.front().is_some_and(|e| e.0 <= now + 1e-9) {
        let Some((at, ty, mut data)) = s.fixture_run.playback.pop_front() else { break };
        if ty.starts_with("session.execution.") || ty == "session.archived" {
            data["eventCreated"] = (*s.fixture_run.base_ms + (at * 1000.0) as i64).into();
        }
        if let Some(kind) = Delivery::parse(&data["next"])
            && let Some(item) = s
                .inboxes
                .get(data["sessionID"].as_str().unwrap_or(""))
                .and_then(|i| i.items.iter().find(|i| i.delivery == kind))
        {
            data["inboxID"] = item.id.clone().into();
        }
        if ty.starts_with("demo.") {
            demo::apply(s, &ty, &data, tx);
            changed = true;
            continue;
        }
        if ty == "fixture.page" {
            s.show_fixture_page(data["sessionID"].as_str().unwrap_or(""), tx);
            changed = true;
            continue;
        }
        if let Some(sid) = data["sessionID"]
            .as_str()
            .filter(|sid| ty == "session.step.started" && s.route == Route::here(sid.to_string()))
        {
            s.refresh_fixture_page(sid);
        }
        s.live_event(ty, data, tx);
        changed = true;
    }
    if let Some(&(at, _, _)) = s.fixture_run.playback.front() {
        tx.wake_at(at);
    }
    changed |= stop::poll(s, now, tx);
    changed
}

pub(crate) fn poll_submit(s: &mut App, tx: &mut Tx) -> bool {
    let changed = s.queue_timers(tx);
    s.start_timers(tx);
    changed | submit::poll(s, tx)
}

pub(crate) fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    session_view::scroller::set_device_scale(windows::view_scale(s));
    *s.clock = now;
    s.sync_history();
    *s.now_ms = if s.live() { wall_ms() } else { *s.fixture_run.base_ms + (now * 1000.0) as i64 };
    demo::poll(s);
    if s.fixture_run.stage.is_some_and(|st| st.watch()) {
        s.composer.focused = false;
    }
    let scheduler = s.kernel.scheduler.clone();
    crate::panels::state::flight::begin_poll(s);
    let changed = scheduler.run_all(s, now, tx);
    crate::shell::memory_reclaim::poll(s, tx, changed);
    s.finish_tail_change(tx);
    crate::panels::state::flight::end_poll(s, tx);
    changed
}

pub(crate) fn setup(s: &mut App, waker: Waker) {
    *s.waker = Some(waker.clone());
    storage::on_ready(waker.clone());
    s.listen_outbox();
    windows::peer::set_waker(s, waker.clone());
    s.appearance_state.icons.set_waker(waker.clone());
    s.turn_diffs.set_waker(waker.clone());
    s.kernel.slots.get(&crate::app::MATH).set_waker(waker.clone());
    s.appearance_state.icons.set_sync(headless());
    s.setup_browser(waker.clone());
    rune::marks::mark("browser.setup");
    telemetry::startup("launch.plugins", || plugin_host::setup(s, waker.clone()));
    rune::marks::mark("plugins.started");
    let scheduler = s.kernel.scheduler.clone();
    scheduler.run_setup(s, waker);
    if !s.fixture_run.playback.is_empty() {
        s.wake_at_playback();
    }
    launch::setup(s);
}

pub(crate) fn visibility(s: &mut App, shown: bool, tx: &mut Tx) {
    let scheduler = s.kernel.scheduler.clone();
    scheduler.run_visibility(s, shown, tx);
    if !shown && s.persists() {
        s.poll_restore();
        s.poll_preview(true);
        launch::saved_list::save(s);
        launch::saved_catalog::save(s);
        launch::saved_gutters::save(s);
        storage::flush(opencode_storage::FlushReason::Hide, false);
    }
}