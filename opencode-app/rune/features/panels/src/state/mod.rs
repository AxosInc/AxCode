
mod actions;
pub mod flight;
mod resolve;
pub mod width_hold;

pub use width_hold::{MouseClose, StripScroll, StripWidthHold, WidthHoldEvent, release_pane_width_hold, release_strip_width_holds};

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use crate::closing;
use crate::drag::PaneDrag;
use crate::host::PanelsHost;
use crate::resize::Resize;
use crate::tabs::{ClosedSideTab, SessionTabState, SessionTabs, session_pane_tab, session_tab_pane};
use crate::{Launch, PanelLauncherDesc, PanelRegistration, PanelTabDesc, SessionPane};

pub use actions::{
    adopt_child_strip, begin_keeping_keyboard, close_side_tab, dismiss_side_new_tab, end_keeping_keyboard, finish_show_pane_tab,
    hide_side_tab, keeping_keyboard, move_side_tab, open_side_new_tab, open_side_tab, open_side_tab_for_session,
    promote_preview_tab, reopen_closed_side_tab, routed_unlisted, select_side_tab, show_pane_tab, show_side_tab, sync_empty_side,
    toggle_bottom_region, toggle_side_region,
};
pub use resolve::resolve_side_region;

pub const SPLIT_MIN_H: f32 = 120.0;
pub const SPLIT_DEFAULT_RATIO: f32 = 0.5;
pub const BOTTOM_DEFAULT_H: f32 = 280.0;
pub const BOTTOM_MIN_H: f32 = 120.0;

#[derive(Clone, Debug, PartialEq)]
pub struct SessionSideState {
    pub visibility: Visibility,
    pub bottom_open: bool,
    pub tab_state: SessionTabState,
    pub closed: Vec<ClosedSideTab>,
    pub session_width: Option<f32>,
    pub split_ratio: Option<f32>,
    pub bottom_height: Option<f32>,
}

impl Default for SessionSideState {
    fn default() -> Self {
        Self {
            visibility: Visibility::Unseen,
            bottom_open: true,
            tab_state: SessionTabState::default(),
            closed: Vec::new(),
            session_width: None,
            split_ratio: None,
            bottom_height: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Unseen,
    Shown,
    Shut,
}

impl Visibility {
    pub fn open(self) -> bool {
        self == Self::Shown
    }

    pub fn mounted(self) -> bool {
        self != Self::Unseen
    }

    pub fn step(&mut self, open: bool) {
        *self = match (*self, open) {
            (_, true) => Self::Shown,
            (Self::Unseen, false) => Self::Unseen,
            (_, false) => Self::Shut,
        };
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NewTabFocus {
    #[default]
    Idle,
    Requested { pane: SessionPane, token: u64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewTabEntry {
    pub id: String,
    pub pane: SessionPane,
    pub session_id: String,
    pub over: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum EmptySpan {
    #[default]
    Outside,
    Within { session: String },
}

impl EmptySpan {
    pub fn within(&self, session: &str) -> bool {
        matches!(self, Self::Within { session: s } if s == session)
    }

    pub fn moves(&self, session: &str, open_empty: bool) -> bool {
        if open_empty { !self.within(session) } else { !matches!(self, Self::Outside) }
    }

    pub fn step(&mut self, session: &str, open_empty: bool) -> bool {
        if !open_empty {
            *self = Self::Outside;
            return false;
        }
        if self.within(session) {
            return false;
        }
        *self = Self::Within { session: session.to_owned() };
        true
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum SideMenu {
    #[default]
    Closed,
    Tab { key: String, x: f32, y: f32 },
    Add { pane: SessionPane, x: f32, y: f32 },
}

impl SideMenu {
    pub fn is_open(&self) -> bool {
        !matches!(self, Self::Closed)
    }

    pub fn close(&mut self) {
        *self = Self::Closed;
    }

    pub fn close_tab_menu(&mut self) {
        if matches!(self, Self::Tab { .. }) {
            *self = Self::Closed;
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FocusMode {
    #[default]
    Unfocused,
    Active,
    Quiet,
}

impl FocusMode {
    pub fn is_focused(self) -> bool {
        match self {
            Self::Unfocused => false,
            Self::Active | Self::Quiet => true,
        }
    }

    pub fn is_quiet(self) -> bool {
        match self {
            Self::Quiet => true,
            Self::Unfocused | Self::Active => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum ComposerHandoff {
    #[default]
    Idle,
    Armed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideFocusEvent {
    Focus,
    Press,
    Blur,
    Wake,
    Restore(FocusMode),
    SyncComposer { composing: bool, in_terminal: bool },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SideFocus {
    mode: FocusMode,
    handoff: ComposerHandoff,
}

impl SideFocus {
    pub fn mode(self) -> FocusMode {
        self.mode
    }

    pub fn is_focused(self) -> bool {
        self.mode.is_focused()
    }

    pub fn is_quiet(self) -> bool {
        self.mode.is_quiet()
    }

    pub fn is_armed(self) -> bool {
        matches!(self.handoff, ComposerHandoff::Armed)
    }

    pub fn next(self, event: SideFocusEvent) -> Self {
        match event {
            SideFocusEvent::Focus => Self {
                mode: match self.mode {
                    FocusMode::Unfocused => FocusMode::Active,
                    FocusMode::Active => FocusMode::Active,
                    FocusMode::Quiet => FocusMode::Quiet,
                },
                handoff: self.handoff,
            },
            SideFocusEvent::Press => Self {
                mode: FocusMode::Active,
                handoff: ComposerHandoff::Idle,
            },
            SideFocusEvent::Blur => Self {
                mode: FocusMode::Unfocused,
                handoff: self.handoff,
            },
            SideFocusEvent::Wake => Self {
                mode: match self.mode {
                    FocusMode::Unfocused => FocusMode::Unfocused,
                    FocusMode::Active | FocusMode::Quiet => FocusMode::Active,
                },
                handoff: self.handoff,
            },
            SideFocusEvent::Restore(mode) => Self { mode, handoff: self.handoff },
            SideFocusEvent::SyncComposer { composing, in_terminal } => {
                let mode = match (self.handoff, composing, self.mode, in_terminal) {
                    (ComposerHandoff::Armed, false, FocusMode::Active, false) => FocusMode::Quiet,
                    _ => self.mode,
                };
                let handoff = if composing { ComposerHandoff::Armed } else { ComposerHandoff::Idle };
                Self { mode, handoff }
            }
        }
    }

    pub fn would_change(self, event: SideFocusEvent) -> bool {
        self.next(event) != self
    }

    pub fn step(&mut self, event: SideFocusEvent) -> bool {
        let next = self.next(event);
        if next == *self {
            return false;
        }
        *self = next;
        true
    }

    pub fn focus(&mut self) {
        self.step(SideFocusEvent::Focus);
    }

    pub fn press(&mut self) {
        self.step(SideFocusEvent::Press);
    }

    pub fn blur(&mut self) {
        self.step(SideFocusEvent::Blur);
    }

    pub fn wake(&mut self) {
        self.step(SideFocusEvent::Wake);
    }

    pub fn restore(&mut self, mode: FocusMode) {
        self.step(SideFocusEvent::Restore(mode));
    }

    pub fn sync_composer(&mut self, composing: bool, in_terminal: bool) -> bool {
        self.step(SideFocusEvent::SyncComposer { composing, in_terminal })
    }

    pub fn wake_on_key(&mut self) -> bool {
        self.step(SideFocusEvent::Wake)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum EdgeFlight {
    #[default]
    Idle,
    Flying { until: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EdgeFlightEvent {
    Started { now: f64 },
    Tick { now: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EdgeFlightEffect {
    WakeAfter(Duration),
    Redraw,
}

impl EdgeFlight {
    pub fn is_flying(self) -> bool {
        matches!(self, Self::Flying { .. })
    }

    pub fn due(self, now: f64) -> bool {
        matches!(self, Self::Flying { until } if now >= until)
    }

    pub fn step(&mut self, event: EdgeFlightEvent) -> Option<EdgeFlightEffect> {
        match event {
            EdgeFlightEvent::Started { now } => {
                *self = Self::Flying { until: now + crate::view::SIDE_FLIGHT };
                Some(EdgeFlightEffect::WakeAfter(Duration::from_secs_f64(crate::view::SIDE_FLIGHT + 0.01)))
            }
            EdgeFlightEvent::Tick { now } => match *self {
                Self::Flying { until } if now >= until => {
                    *self = Self::Idle;
                    Some(EdgeFlightEffect::Redraw)
                }
                Self::Idle | Self::Flying { .. } => None,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CloseTabGuard {
    #[default]
    Disarmed,
    Armed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseTabGuardEvent {
    Emptied,
    KeyDown { is_close: bool },
    RegionOpened,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseTabGuardEffect {
    Swallow,
    Pass,
}

impl CloseTabGuard {
    pub fn is_armed(self) -> bool {
        matches!(self, Self::Armed)
    }

    pub fn next(self, event: CloseTabGuardEvent) -> (Self, CloseTabGuardEffect) {
        match (self, event) {
            (_, CloseTabGuardEvent::Emptied) => (Self::Armed, CloseTabGuardEffect::Pass),
            (Self::Armed, CloseTabGuardEvent::KeyDown { is_close: true }) => (Self::Armed, CloseTabGuardEffect::Swallow),
            (Self::Armed, CloseTabGuardEvent::KeyDown { is_close: false } | CloseTabGuardEvent::RegionOpened) => {
                (Self::Disarmed, CloseTabGuardEffect::Pass)
            }
            (Self::Disarmed, CloseTabGuardEvent::KeyDown { .. } | CloseTabGuardEvent::RegionOpened) => {
                (Self::Disarmed, CloseTabGuardEffect::Pass)
            }
        }
    }

    pub fn step(&mut self, event: CloseTabGuardEvent) -> CloseTabGuardEffect {
        let (next, effect) = self.next(event);
        *self = next;
        effect
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedKeyboardFocus {
    pub composer_focused: bool,
    pub side_focus: FocusMode,
    pub active_pane_focus: SessionPane,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackgroundOpen {
    #[default]
    Idle,
    Active(SavedKeyboardFocus),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundOpenEvent {
    Begin(SavedKeyboardFocus),
    End,
}

impl BackgroundOpen {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Active(_))
    }

    pub fn step(&mut self, event: BackgroundOpenEvent) -> Option<SavedKeyboardFocus> {
        match event {
            BackgroundOpenEvent::Begin(saved) => {
                debug_assert!(matches!(*self, Self::Idle), "keeping_keyboard is not re-entrant");
                *self = Self::Active(saved);
                None
            }
            BackgroundOpenEvent::End => match std::mem::replace(self, Self::Idle) {
                Self::Active(saved) => Some(saved),
                Self::Idle => None,
            },
        }
    }
}

pub(crate) type ResolvedCache = (u64, rune::Reads, Option<Rc<ResolvedRegion>>);

pub struct SideState {
    pub chat_resize: Resize,
    pub split_resize: Resize,
    pub bottom_resize: Resize,
    pub empty_span: EmptySpan,
    pub laid_w: Cell<f32>,
    pub edge_flight: EdgeFlight,
    pub pane_flight: Cell<flight::PaneFlight>,
    pub pane_drag: PaneDrag,
    pub focus: SideFocus,
    pub active_pane_focus: SessionPane,
    pub background_open: BackgroundOpen,
    pub close_guard: CloseTabGuard,
    pub closing: closing::State,
    pub menu: SideMenu,
    pub strips: Rc<[StripScroll; 3]>,
    pub width_holds: [StripWidthHold; 3],
    pub shared_open: Option<bool>,
    pub shared_mounted: HashSet<String>,
    pub sessions: HashMap<String, SessionSideState>,
    pub adding: Vec<NewTabEntry>,
    pub chosen_new_tab: HashMap<SessionPane, String>,
    pub new_tab_focus: NewTabFocus,
    pub(crate) next_new_serial: u64,
    pub(crate) resolved: RefCell<Option<ResolvedCache>>,
    pub(crate) resolved_gen: Cell<u64>,
    pub(crate) tabs_stamp: Cell<Option<u64>>,
}

impl Default for SideState {
    fn default() -> Self {
        Self {
            chat_resize: Default::default(),
            split_resize: Default::default(),
            bottom_resize: Default::default(),
            empty_span: EmptySpan::Outside,
            laid_w: Cell::new(1280.0),
            edge_flight: EdgeFlight::Idle,
            pane_flight: Cell::new(flight::PaneFlight::Idle),
            pane_drag: Default::default(),
            focus: SideFocus::default(),
            active_pane_focus: SessionPane::Side,
            background_open: BackgroundOpen::Idle,
            close_guard: CloseTabGuard::Disarmed,
            closing: Default::default(),
            menu: SideMenu::Closed,
            strips: Rc::default(),
            width_holds: Default::default(),
            resolved: Default::default(),
            resolved_gen: Cell::new(0),
            tabs_stamp: Cell::new(None),
            shared_open: None,
            shared_mounted: HashSet::new(),
            sessions: HashMap::new(),
            adding: Vec::new(),
            chosen_new_tab: HashMap::new(),
            new_tab_focus: NewTabFocus::Idle,
            next_new_serial: 1,
        }
    }
}


#[derive(Clone)]
pub struct ResolvedEntry {
    pub key: String,
    pub plugin: &'static str,
    pub tab: PanelTabDesc,
    pub provider: PanelRegistration,
    pub pane: SessionPane,
}

pub struct ResolvedRegion {
    pub session_id: String,
    pub view_session: String,
    pub directory: String,
    pub project_id: String,
    pub entries: Vec<ResolvedEntry>,
    pub strip: Vec<ResolvedEntry>,
    pub active: Option<String>,
    pub active_pane: SessionPane,
    pub wide: bool,
    pub launchers: Vec<(&'static str, PanelLauncherDesc, Launch)>,
}

impl ResolvedRegion {
    pub fn pane_entries(&self, pane: SessionPane) -> Vec<&ResolvedEntry> {
        self.strip.iter().filter(|e| e.pane == pane && !e.tab.hidden).collect()
    }

    pub fn pane_active(&self, pane: SessionPane, stored: &SessionTabs) -> Option<String> {
        let members: Vec<&ResolvedEntry> = self.strip.iter().filter(|e| e.pane == pane).collect();
        if let Some(act) = self.active.as_deref()
            && members.iter().any(|e| e.key == act)
        {
            return Some(act.to_owned());
        }
        if let Some(shown) = stored.selected.get(&pane)
            && members.iter().any(|e| e.key == *shown)
        {
            return Some(shown.clone());
        }
        if pane != SessionPane::Side {
            return members.first().map(|e| e.key.clone());
        }
        let eligible: Vec<&&ResolvedEntry> = members.iter().filter(|e| e.tab.fallback).collect();
        eligible
            .iter()
            .find(|e| !e.tab.pinned && !e.tab.first)
            .or_else(|| eligible.iter().find(|e| !e.tab.pinned && e.tab.first))
            .or_else(|| eligible.iter().find(|e| e.tab.pinned))
            .map(|e| e.key.clone())
            .or_else(|| members.first().map(|e| e.key.clone()))
    }

    pub fn entry(&self, key: &str) -> Option<&ResolvedEntry> {
        self.entries.iter().find(|e| e.key == key)
    }
}

pub fn all_panels(host: &dyn PanelsHost) -> Vec<PanelRegistration> {
    let mut out = host.panel_providers();
    out.sort_by_key(|p| (p.order, p.plugin));
    out
}

pub fn find_panel(host: &dyn PanelsHost, plugin: &str) -> Option<PanelRegistration> {
    all_panels(host).into_iter().find(|p| p.plugin == plugin)
}

pub fn side_open(host: &dyn PanelsHost) -> bool {
    side_stored_open(host) && !host.narrow()
}

pub fn session_side_open(host: &dyn PanelsHost, session: &str) -> bool {
    if host.shared_side_panel() {
        return host.side().shared_open.unwrap_or(false);
    }
    host.side().sessions.get(host.panel_root(session)).is_some_and(|st| st.visibility.open())
}

pub fn side_stored_open(host: &dyn PanelsHost) -> bool {
    host.panel_session_id().is_some_and(|id| session_side_open(host, id))
}

pub fn side_mounted(host: &dyn PanelsHost) -> bool {
    host.panel_session_id().is_some_and(|id| {
        if host.shared_side_panel() {
            let side = host.side();
            side.shared_open.unwrap_or(false) || side.shared_mounted.contains(id)
        } else {
            host.side().sessions.get(id).is_some_and(|st| st.visibility.mounted())
        }
    })
}

pub fn bottom_open(host: &dyn PanelsHost) -> bool {
    bottom_stored_open(host) && !host.narrow()
}

pub fn bottom_stored_open(host: &dyn PanelsHost) -> bool {
    host.panel_session_id()
        .and_then(|id| host.side().sessions.get(id))
        .is_some_and(|st| st.bottom_open)
}

pub fn panes_shown(host: &dyn PanelsHost) -> (bool, bool) {
    let bottom = bottom_open(host)
        && resolve_side_region(host).is_some_and(|r| !r.pane_entries(SessionPane::Bottom).is_empty());
    (side_open(host), bottom)
}

pub fn session_side<'a>(host: &'a dyn PanelsHost, session_id: &str) -> Option<&'a SessionSideState> {
    host.side().sessions.get(host.panel_root(session_id))
}

pub fn session_side_mut<'a>(host: &'a mut dyn PanelsHost, session_id: &str) -> &'a mut SessionSideState {
    let session_id = host.panel_root(session_id).to_owned();
    host.side_mut().sessions.entry(session_id).or_default()
}

pub fn shown_new_tab<'a>(
    host: &'a dyn PanelsHost,
    session_id: &str,
    pane: SessionPane,
    pane_active: Option<&str>,
) -> Option<&'a NewTabEntry> {
    let side = host.side();
    let live: Vec<&NewTabEntry> = side
        .adding
        .iter()
        .filter(|n| n.session_id == session_id && n.pane == pane && n.over.as_deref() == pane_active)
        .collect();
    if let Some(chosen) = side.chosen_new_tab.get(&pane)
        && let Some(found) = live.iter().copied().find(|n| n.id == *chosen)
    {
        return Some(found);
    }
    live.last().copied()
}

pub fn live_new_tabs<'a>(
    host: &'a dyn PanelsHost,
    session_id: &str,
    pane: SessionPane,
    pane_active: Option<&str>,
) -> Vec<&'a NewTabEntry> {
    host.side()
        .adding
        .iter()
        .filter(|n| n.session_id == session_id && n.pane == pane && n.over.as_deref() == pane_active)
        .collect()
}

pub fn tab_state(host: &dyn PanelsHost, session: &str, key: &str) -> u64 {
    let Some(st) = host.side().sessions.get(host.panel_root(session)) else { return 0 };
    let tabs = &st.tab_state.tabs;
    if !tabs.all.iter().any(|k| k == key) {
        return 0;
    }
    let pane = session_tab_pane(tabs, key);
    if session_pane_tab(tabs, pane) != Some(key) {
        return 1;
    }
    let shown = match pane {
        SessionPane::Bottom => st.bottom_open,
        SessionPane::Side | SessionPane::Split => session_side_open(host, session),
    };
    if shown { 3 } else { 2 }
}

pub fn pane_shown_tab(host: &dyn PanelsHost, pane: SessionPane) -> Option<String> {
    let reg = resolve_side_region(host)?;
    let empty = SessionTabs::default();
    let stored = host.side().sessions.get(&reg.session_id).map_or(&empty, |s| &s.tab_state.tabs);
    reg.pane_active(pane, stored)
}

pub fn side_tab_visible(host: &dyn PanelsHost, key: &str) -> bool {
    let Some(sid) = host.panel_session_id() else { return false };
    let Some(st) = host.side().sessions.get(sid) else { return false };
    let pane = session_tab_pane(&st.tab_state.tabs, key);
    let open = if pane == SessionPane::Bottom { st.bottom_open } else { session_side_open(host, sid) };
    open && pane_shown_tab(host, pane).as_deref() == Some(key)
}