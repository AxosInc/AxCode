
use std::cell::{Cell, RefCell};
use std::time::Duration;

use opencode_kernel::Slot;
use rune::Tx;

use crate::App;

pub static PEEK: Slot<SidebarPeekState> = Slot::new();

#[derive(Default)]
pub(crate) struct PeekInput {
    pointer: Cell<PeekPointer>,
    dwell: Cell<f64>,
    queued: RefCell<Vec<PeekEvent>>,
}

pub(crate) static PEEK_INPUT: Slot<PeekInput> = Slot::new();

pub use opencode_feature_settings::TabLayout;

pub const SWITCH_SECS: f64 = 0.32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LayoutMotionState {
    AtRest(TabLayout),
    Switching { from: TabLayout, to: TabLayout, started_at: f64 },
}

impl Default for LayoutMotionState {
    fn default() -> Self {
        Self::AtRest(TabLayout::default())
    }
}

impl LayoutMotionState {
    pub fn target(self) -> TabLayout {
        match self {
            Self::AtRest(l) | Self::Switching { to: l, .. } => l,
        }
    }

    fn switch(&mut self, to: TabLayout, now: f64) -> bool {
        let from = self.target();
        if from == to {
            return false;
        }
        *self = Self::Switching { from, to, started_at: now };
        true
    }

    fn due(self) -> Option<f64> {
        match self {
            Self::Switching { started_at, .. } => Some(started_at + SWITCH_SECS),
            Self::AtRest(_) => None,
        }
    }

    fn tick(&mut self, now: f64) -> bool {
        match self.due() {
            Some(at) if now + 1e-9 >= at => {
                *self = Self::AtRest(self.target());
                true
            }
            _ => false,
        }
    }
}

pub const PEEK_GRACE: f64 = 0.1;
pub const PEEK_LEAVE_TIMEOUT: f64 = 0.8;
pub const PEEK_HANDOFF_TIMEOUT: f64 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SidebarPeekState {
    #[default]
    Idle,
    Suppressed,
    Dwelling { due_at: f64 },
    Peeking,
    Grace { due_at: f64 },
    Leaving { restore_focus: bool, due_at: f64 },
    HandingOff { due_at: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeekEvent {
    Edge { inside: bool, can_peek: bool, held: bool },
    Corridor { inside: bool, held: bool },
    Pointer { can_start_edge: bool, keep_open: bool },
    Interrupt,
    Escape,
    Blur,
    FocusLeft,
    DockOpened,
    DockClosed,
    DockSettled,
    LeaveSettled,
    Disabled,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct PeekPointer {
    at_edge: bool,
    can_peek: bool,
    in_corridor: bool,
    held: bool,
}

impl PeekPointer {
    fn heard(&mut self, event: PeekEvent) -> PeekEvent {
        match event {
            PeekEvent::Edge { inside, can_peek, held } => (self.at_edge, self.can_peek, self.held) = (inside, can_peek, held),
            PeekEvent::Corridor { inside, held } => (self.in_corridor, self.held) = (inside, held),
            _ => return event,
        }
        PeekEvent::Pointer { can_start_edge: self.can_start_edge(), keep_open: self.keep_open() }
    }

    fn can_start_edge(self) -> bool {
        self.at_edge && self.can_peek
    }

    fn keep_open(self) -> bool {
        self.in_corridor || self.held
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PeekCx {
    pub dwell: f64,
    pub at_edge: bool,
}

impl SidebarPeekState {
    pub fn shown(self) -> bool {
        matches!(self, Self::Peeking | Self::Grace { .. } | Self::Leaving { .. } | Self::HandingOff { .. })
    }

    pub fn open(self) -> bool {
        matches!(self, Self::Peeking | Self::Grace { .. })
    }

    pub fn handed_off(self) -> bool {
        matches!(self, Self::HandingOff { .. })
    }

    pub fn due(self) -> Option<f64> {
        match self {
            Self::Dwelling { due_at } | Self::Grace { due_at } | Self::Leaving { due_at, .. } | Self::HandingOff { due_at } => Some(due_at),
            Self::Idle | Self::Suppressed | Self::Peeking => None,
        }
    }

    pub fn on(&mut self, event: PeekEvent, now: f64, cx: PeekCx) {
        use PeekEvent as E;
        let leaving = |restore_focus| Self::Leaving { restore_focus, due_at: now + PEEK_LEAVE_TIMEOUT };
        let handing_off = Self::HandingOff { due_at: now + PEEK_HANDOFF_TIMEOUT };
        let next = match (*self, event) {
            (_, E::Disabled) => Self::Idle,
            (Self::Idle | Self::Dwelling { .. }, E::DockClosed) if cx.at_edge => Self::Suppressed,
            (Self::Idle, E::Pointer { can_start_edge: true, .. }) => Self::Dwelling { due_at: now + cx.dwell },
            (Self::Suppressed, E::Pointer { .. }) if !cx.at_edge => Self::Idle,
            (Self::Suppressed, E::DockOpened) => Self::Idle,
            (Self::Dwelling { .. }, E::Pointer { can_start_edge: false, .. }) => Self::Idle,
            (Self::Dwelling { .. }, E::Interrupt | E::Escape | E::Blur | E::DockOpened | E::DockClosed) => Self::Idle,
            (Self::Peeking, E::Pointer { keep_open: false, .. }) => Self::Grace { due_at: now + PEEK_GRACE },
            (Self::Grace { .. }, E::Pointer { keep_open: true, .. }) => Self::Peeking,
            (Self::Peeking | Self::Grace { .. }, E::Escape) => leaving(true),
            (Self::Peeking | Self::Grace { .. }, E::Blur | E::FocusLeft | E::DockClosed) => leaving(false),
            (Self::Peeking | Self::Grace { .. }, E::DockOpened) => handing_off,
            (Self::Leaving { .. }, E::Pointer { can_start_edge: true, .. }) => Self::Peeking,
            (Self::Leaving { .. }, E::DockOpened) => handing_off,
            (Self::Leaving { .. }, E::LeaveSettled) => Self::Idle,
            (Self::HandingOff { .. }, E::DockClosed) => leaving(false),
            (Self::HandingOff { .. }, E::DockSettled) => Self::Idle,
            (state, _) => state,
        };
        *self = next;
    }

    fn tick(&mut self, now: f64, ready: bool, keep_open: bool) -> bool {
        if self.due().is_none_or(|at| now + 1e-9 < at) {
            return false;
        }
        *self = match *self {
            Self::Dwelling { .. } if ready => Self::Peeking,
            Self::Grace { .. } if keep_open => Self::Peeking,
            Self::Grace { .. } => Self::Leaving { restore_focus: false, due_at: now + PEEK_LEAVE_TIMEOUT },
            _ => Self::Idle,
        };
        true
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shell {
    pub motion: LayoutMotionState,
    pub narrow: crate::narrow::Narrow,
}

impl Shell {
    pub fn at_rest(layout: TabLayout) -> Shell {
        Shell { motion: LayoutMotionState::AtRest(layout), ..Shell::default() }
    }
}

impl App {
    pub fn tab_layout(&self) -> TabLayout {
        self.layout.motion.target()
    }

    pub fn peek_state(&self) -> SidebarPeekState {
        *self.kernel.slots.get(&PEEK)
    }

    pub fn set_peek_state(&mut self, next: SidebarPeekState) {
        if *self.kernel.slots.untracked(&PEEK) != next {
            *self.kernel.slots.get_mut(&PEEK) = next;
        }
    }

    pub fn peek_event(&mut self, event: PeekEvent, now: f64) {
        let input = self.kernel.slots.untracked(&PEEK_INPUT);
        let mut pointer = input.pointer.get();
        let event = pointer.heard(event);
        input.pointer.set(pointer);
        let cx = PeekCx { dwell: input.dwell.get(), at_edge: pointer.at_edge };
        let prev = *self.kernel.slots.untracked(&PEEK);
        let mut next = prev;
        next.on(event, now, cx);
        if next != prev {
            *self.kernel.slots.get_mut(&PEEK) = next;
        }
    }

    pub fn set_tab_layout(&mut self, layout: TabLayout, tx: &mut Tx) {
        if self.settings.tab_layout != layout {
            self.change_settings(|s| s.tab_layout = layout);
        }
        self.sync_tab_layout(tx);
    }

    pub fn sync_tab_layout(&mut self, tx: &mut Tx) {
        crate::tabs::navigation_switch::sync(self, tx);
        let prev = self.layout.motion.target();
        let layout = self.settings.effective_tab_layout();
        if !self.layout.motion.switch(layout, *self.clock) {
            return;
        }
        if prev == TabLayout::Inbox && layout != TabLayout::Inbox {
            self.ensure_routed_session_tab();
        }
        self.gestures.tab_drag.cancel();
        self.finish_rename(true);
        self.peek_event(PeekEvent::Disabled, *self.clock);
        if layout == TabLayout::Inbox {
            crate::inbox_model::settle_now(self, tx);
        }
        tx.animated();
        tx.unclipped_flights();
        tx.wake_after(Duration::from_secs_f64(SWITCH_SECS));
    }

    pub fn switching_layout(&self) -> bool {
        matches!(self.layout.motion, LayoutMotionState::Switching { .. })
    }

    pub fn switch_spring(&self) -> Option<rune::Spring> {
        let LayoutMotionState::Switching { from, to, .. } = self.layout.motion else { return None };
        let in_sidebar = from.has_sidebar() && to.has_sidebar();
        Some(if in_sidebar { rune::tok::motion::SETTLE } else { rune::tok::motion::GLIDE })
    }

    pub fn queue_peek(&mut self, event: PeekEvent, tx: &mut Tx) {
        if !self.shows_sidebar() {
            return;
        }
        self.kernel.slots.untracked(&PEEK_INPUT).queued.borrow_mut().push(event);
        tx.wake_after(Duration::ZERO);
    }
}

pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let dwell = f64::from(s.diag.knobs.get(&crate::view::PEEK_DELAY));
    let due = |at: Option<f64>| at.is_some_and(|at| now + 1e-9 >= at);
    let motion_changed = due(s.layout.motion.due()) && s.layout.motion.tick(now);

    let input = s.kernel.slots.untracked(&PEEK_INPUT);
    input.dwell.set(dwell);
    let queued = std::mem::take(&mut *input.queued.borrow_mut());
    let mut pointer = input.pointer.get();
    let prev_peek = *s.kernel.slots.untracked(&PEEK);
    let mut next_peek = prev_peek;
    for event in queued {
        let event = pointer.heard(event);
        let cx = PeekCx { dwell, at_edge: pointer.at_edge };
        next_peek.on(event, now, cx);
    }
    input.pointer.set(pointer);
    if due(next_peek.due()) {
        let _ = next_peek.tick(now, pointer.can_start_edge(), pointer.keep_open());
    }
    let peek_changed = next_peek != prev_peek;
    if peek_changed {
        *s.kernel.slots.get_mut(&PEEK) = next_peek;
    }

    if let Some(at) = [s.layout.motion.due(), next_peek.due()].into_iter().flatten().reduce(f64::min) {
        tx.wake_after(Duration::from_secs_f64((at - now).max(0.0)));
    }
    motion_changed || peek_changed
}