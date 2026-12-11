
#![forbid(unsafe_code)]

pub mod host;
pub mod machine;
pub mod session;
pub mod sheet;
pub mod tabs;

use std::cell::{Cell, RefCell};
use std::time::Duration;

use rune::{Key, KeyEvent, Tx};

pub use host::{NarrowChrome, NarrowHost, NarrowTab, NarrowTabStatus, TabStatus};
pub use machine::{
    BREAKPOINT, CONVERSATION, Mode, ModeEffect, ModeEvent, MoreDrawer, MoreEvent, Nested, PENDING_TTL, Presence,
    PresenceEffect, PresenceEvent, SLIDE_OUT, TABS_CLOSE_TIMEOUT, TabsDrawer, TabsEffect, TabsEvent, View, ViewEffect,
    ViewEvent,
};
pub use session::{Kind, MORE_SHEET, NarrowView};
pub use tabs::SHEET as TABS_SHEET;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Narrow {
    mode: Cell<Mode>,
    width: Cell<f32>,
    crossed: RefCell<Vec<ModeEffect>>,
    pub reading: RefCell<Option<(String, String, f32)>>,
    pub view: View,
    routed: RefCell<Option<String>>,
    pub tabs: TabsDrawer,
    tab_attempts: u32,
    pub tabs_presence: Presence,
    pub more: MoreDrawer,
    pub more_presence: Presence,
    pub(crate) pull: sheet::Pull,
}

impl Narrow {
    pub fn measure(&self, width: f32) -> bool {
        self.width.set(width);
        let (mode, effect) = self.mode.get().step(ModeEvent::Measured { width });
        self.mode.set(mode);
        self.crossed.borrow_mut().extend(effect);
        mode == Mode::Narrow
    }

    pub fn is_narrow(&self) -> bool {
        self.mode.get() == Mode::Narrow
    }

    pub fn width(&self) -> f32 {
        self.width.get()
    }

    pub fn sm(&self) -> bool {
        let w = self.width.get();
        w <= 0.0 || w >= 640.0
    }
}

pub fn narrow(host: &dyn NarrowHost) -> bool {
    host.narrow_state().is_narrow() && !host.stage_active()
}

pub fn shows_sidebar(host: &dyn NarrowHost) -> bool {
    host.layout_has_sidebar() && !narrow(host)
}

pub fn narrow_view(host: &dyn NarrowHost) -> &str {
    let routed = if host.settings_open() { None } else { host.active_session_id() };
    host.narrow_state().view.shown(routed)
}

pub fn select_narrow_view(host: &mut dyn NarrowHost, session: &str, view: &str, tx: &mut Tx) {
    tx.instant();
    let routed = host.active_session_id().map(str::to_owned);
    let now = host.clock();
    let event = ViewEvent::Select { session: session.to_owned(), view: view.to_owned(), routed, now };
    let narrow = host.narrow_state_mut();
    let (next, effect) = std::mem::take(&mut narrow.view).step(event);
    narrow.view = next;
    if let Some(ViewEffect::WakeAt(at)) = effect {
        tx.wake_after(Duration::from_secs_f64((at - now).max(0.0)));
    }
}

pub fn place_narrow(host: &mut dyn NarrowHost, session: &str, key: &str) -> bool {
    if !narrow(host) {
        return false;
    }
    if let Some(view) = session::view_for_tab(host, key) {
        let routed = host.active_session_id().map(str::to_owned);
        let now = host.clock();
        let event = ViewEvent::Select { session: session.to_owned(), view, routed, now };
        host.narrow_state_mut().view = std::mem::take(&mut host.narrow_state_mut().view).step(event).0;
    }
    true
}

pub fn tabs_drawer(host: &mut dyn NarrowHost, event: TabsEvent, tx: &mut Tx) {
    let effect = {
        let narrow = host.narrow_state_mut();
        let (next, effect) = narrow.tabs.step(event, &mut narrow.tab_attempts);
        narrow.tabs = next;
        effect
    };
    let now = host.clock();
    match effect {
        Some(TabsEffect::WakeAt(at)) => tx.wake_after(Duration::from_secs_f64((at - now).max(0.0))),
        Some(TabsEffect::OpenSettings) => host.open_settings(),
        None => {}
    }
    let narrow = host.narrow_state_mut();
    let open = narrow.tabs.is_open();
    if !open {
        narrow.pull.clear(tabs::SHEET);
    }
    present(&mut narrow.tabs_presence, open, now, tx);
}

pub fn more_drawer(host: &mut dyn NarrowHost, event: MoreEvent, tx: &mut Tx) {
    let now = host.clock();
    let narrow = host.narrow_state_mut();
    narrow.more = std::mem::take(&mut narrow.more).step(event);
    let open = narrow.more.is_open();
    if !open {
        narrow.pull.clear(session::MORE_SHEET);
    }
    present(&mut narrow.more_presence, open, now, tx);
}

fn present(presence: &mut Presence, open: bool, now: f64, tx: &mut Tx) {
    let (next, effect) = presence.step(PresenceEvent::Open { open, now });
    if next != *presence {
        tx.animated();
    }
    *presence = next;
    if let Some(PresenceEffect::WakeAt(at)) = effect {
        tx.wake_after(Duration::from_secs_f64((at - now).max(0.0)));
    }
}

pub fn settle(host: &mut dyn NarrowHost, tx: &mut Tx) -> bool {
    let crossed: Vec<ModeEffect> = host.narrow_state().crossed.borrow_mut().drain(..).collect();
    for ModeEffect::Crossed { narrow } in &crossed {
        tabs_drawer(host, TabsEvent::ViewportChanged { narrow: *narrow }, tx);
        if !narrow {
            more_drawer(host, MoreEvent::Close, tx);
        }
    }
    !crossed.is_empty()
}

pub fn follow_route(host: &mut dyn NarrowHost, tx: &mut Tx) -> bool {
    let routed = host.active_session_id().map(str::to_owned);
    if routed.as_deref() == host.narrow_state().routed.borrow().as_deref() {
        return false;
    }
    host.narrow_state().routed.replace(routed.clone());
    let view = !matches!(host.narrow_state().view, View::Conversation);
    let tabs = host.narrow_state().tabs != TabsDrawer::Closed;
    let more = host.narrow_state().more.is_open();
    if view {
        let narrow = host.narrow_state_mut();
        narrow.view = std::mem::take(&mut narrow.view).step(ViewEvent::RouteChanged { routed }).0;
    }
    if tabs {
        tabs_drawer(host, TabsEvent::RouteChanged, tx);
    }
    if more {
        more_drawer(host, MoreEvent::Close, tx);
    }
    narrow(host) && (view || tabs || more)
}

pub fn poll(host: &mut dyn NarrowHost, now: f64, tx: &mut Tx) -> bool {
    let mut changed = settle(host, tx);
    host.sync_narrow_review_wrap();
    changed |= follow_route(host, tx);
    let pending_due = matches!(host.narrow_state().view, View::Pending { due_at, .. } if now + 1e-9 >= due_at);
    if pending_due {
        let narrow = host.narrow_state_mut();
        let view = std::mem::take(&mut narrow.view);
        let (view, _) = view.step(ViewEvent::Tick { now });
        narrow.view = view;
    }
    let cur_tabs_drawer = host.narrow_state().tabs;
    if let TabsDrawer::ClosingToSettings { attempt, due_at } = cur_tabs_drawer
        && now + 1e-9 >= due_at
    {
        tabs_drawer(host, TabsEvent::CloseTimedOut { attempt }, tx);
        changed = true;
    }
    let cur_more = host.narrow_state().more_presence;
    if matches!(cur_more, Presence::Leaving { .. }) {
        let (more, _) = cur_more.step(PresenceEvent::Tick { now });
        if more != cur_more {
            host.narrow_state_mut().more_presence = more;
            changed = true;
        }
    }
    let cur_tabs = host.narrow_state().tabs_presence;
    if matches!(cur_tabs, Presence::Leaving { .. }) {
        let (tabs, effect) = cur_tabs.step(PresenceEvent::Tick { now });
        if tabs != cur_tabs {
            host.narrow_state_mut().tabs_presence = tabs;
            changed = true;
        }
        if effect == Some(PresenceEffect::Gone) {
            tabs_drawer(host, TabsEvent::ContentPresent { present: false }, tx);
        }
    }
    changed
}

pub fn key(host: &mut dyn NarrowHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key != Key::Escape || !narrow(host) {
        return false;
    }
    if host.narrow_state().tabs.is_open() {
        tabs_drawer(host, TabsEvent::Changed { open: false }, tx);
        return true;
    }
    if host.narrow_state().more.is_open() {
        more_drawer(host, MoreEvent::Close, tx);
        return true;
    }
    false
}

pub fn content_width(host: &dyn NarrowHost) -> Option<f32> {
    narrow(host).then(|| (host.narrow_state().width() - 2.0 - 32.0).max(0.0))
}