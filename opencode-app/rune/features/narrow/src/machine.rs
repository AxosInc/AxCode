
pub const BREAKPOINT: f32 = 768.0;

pub const PENDING_TTL: f64 = 5.0;

pub const TABS_CLOSE_TIMEOUT: f64 = 0.5;

pub const SLIDE_OUT: f64 = opencode_ui::sheet::SLIDE_OUT as f64;


#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Wide,
    Narrow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ModeEvent {
    Measured { width: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeEffect {
    Crossed { narrow: bool },
}

impl Mode {
    pub fn step(self, event: ModeEvent) -> (Mode, Option<ModeEffect>) {
        let ModeEvent::Measured { width } = event;
        let next = if width < BREAKPOINT { Mode::Narrow } else { Mode::Wide };
        if next == self {
            return (self, None);
        }
        (next, Some(ModeEffect::Crossed { narrow: next == Mode::Narrow }))
    }
}


#[derive(Clone, Debug, Default, PartialEq)]
pub enum View {
    #[default]
    Conversation,
    Active { session: String, view: String },
    Pending { session: String, view: String, due_at: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum ViewEvent {
    Select { session: String, view: String, routed: Option<String>, now: f64 },
    RouteChanged { routed: Option<String> },
    Tick { now: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ViewEffect {
    WakeAt(f64),
}

pub const CONVERSATION: &str = "session";

impl View {
    pub fn step(self, event: ViewEvent) -> (View, Option<ViewEffect>) {
        match event {
            ViewEvent::Select { view, .. } if view == CONVERSATION => (View::Conversation, None),
            ViewEvent::Select { session, view, routed, .. } if routed.as_deref() == Some(session.as_str()) => (View::Active { session, view }, None),
            ViewEvent::Select { session, view, now, .. } => {
                let due_at = now + PENDING_TTL;
                (View::Pending { session, view, due_at }, Some(ViewEffect::WakeAt(due_at)))
            }
            ViewEvent::Tick { now } => match self {
                View::Pending { due_at, .. } if now + 1e-9 >= due_at => (View::Conversation, None),
                other => (other, None),
            },
            ViewEvent::RouteChanged { routed } => match self {
                View::Active { ref session, .. } if routed.as_deref() == Some(session.as_str()) => (self, None),
                View::Pending { session, view, .. } if routed.as_deref() == Some(session.as_str()) => (View::Active { session, view }, None),
                _ => (View::Conversation, None),
            },
        }
    }

    pub fn shown(&self, routed: Option<&str>) -> &str {
        match self {
            View::Active { session, view } if Some(session.as_str()) == routed => view,
            _ => CONVERSATION,
        }
    }
}


#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum TabsDrawer {
    #[default]
    Closed,
    Open,
    ClosingToSettings { attempt: u32, due_at: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TabsEvent {
    Changed { open: bool },
    Close,
    SettingsRequested { now: f64 },
    ContentPresent { present: bool },
    CloseTimedOut { attempt: u32 },
    RouteChanged,
    ViewportChanged { narrow: bool },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TabsEffect {
    WakeAt(f64),
    OpenSettings,
}

impl TabsDrawer {
    pub fn is_open(self) -> bool {
        self == TabsDrawer::Open
    }

    pub fn step(self, event: TabsEvent, attempts: &mut u32) -> (TabsDrawer, Option<TabsEffect>) {
        use TabsDrawer as S;
        use TabsEvent as E;
        let closing = matches!(self, S::ClosingToSettings { .. });
        match event {
            E::Changed { open } if open == self.is_open() || (closing && !open) => (self, None),
            E::Changed { open } => (if open { S::Open } else { S::Closed }, None),
            E::Close | E::RouteChanged if self == S::Closed => (self, None),
            E::Close | E::RouteChanged => (S::Closed, None),
            E::SettingsRequested { .. } if self != S::Open => (self, None),
            E::SettingsRequested { now } => {
                *attempts += 1;
                let due_at = now + TABS_CLOSE_TIMEOUT;
                (S::ClosingToSettings { attempt: *attempts, due_at }, Some(TabsEffect::WakeAt(due_at)))
            }
            E::ContentPresent { present } if !closing || present => (self, None),
            E::ContentPresent { .. } => (S::Closed, Some(TabsEffect::OpenSettings)),
            E::CloseTimedOut { attempt } => match self {
                S::ClosingToSettings { attempt: a, .. } if a == attempt => (S::Closed, Some(TabsEffect::OpenSettings)),
                _ => (self, None),
            },
            E::ViewportChanged { narrow } if narrow || self == S::Closed => (self, None),
            E::ViewportChanged { .. } => (S::Closed, closing.then_some(TabsEffect::OpenSettings)),
        }
    }
}


#[derive(Clone, Debug, Default, PartialEq)]
pub enum MoreDrawer {
    #[default]
    Closed,
    ClosedFrom { view: String, nested: Option<Nested> },
    Menu,
    Panel { view: String, nested: Option<Nested> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Nested {
    pub title: String,
    pub data: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MoreEvent {
    Open,
    Drill { view: String },
    Nest { view: String, nested: Nested },
    Back,
    Close,
}

impl MoreDrawer {
    pub fn is_open(&self) -> bool {
        matches!(self, MoreDrawer::Menu | MoreDrawer::Panel { .. })
    }

    pub fn drawn_view(&self) -> Option<&str> {
        match self {
            MoreDrawer::Panel { view, .. } | MoreDrawer::ClosedFrom { view, .. } => Some(view),
            MoreDrawer::Closed | MoreDrawer::Menu => None,
        }
    }

    pub fn nested(&self) -> Option<&Nested> {
        match self {
            MoreDrawer::Panel { nested, .. } | MoreDrawer::ClosedFrom { nested, .. } => nested.as_ref(),
            MoreDrawer::Closed | MoreDrawer::Menu => None,
        }
    }

    pub fn step(self, event: MoreEvent) -> MoreDrawer {
        match (self, event) {
            (_, MoreEvent::Open) => MoreDrawer::Menu,
            (MoreDrawer::Menu, MoreEvent::Drill { view }) => MoreDrawer::Panel { view, nested: None },
            (state, MoreEvent::Drill { .. }) => state,
            (MoreDrawer::Panel { view, .. }, MoreEvent::Nest { view: from, nested }) if view == from => {
                MoreDrawer::Panel { view, nested: Some(nested) }
            }
            (state, MoreEvent::Nest { .. }) => state,
            (MoreDrawer::Panel { view, .. }, MoreEvent::Back) => MoreDrawer::Panel { view, nested: None },
            (state, MoreEvent::Back) => state,
            (MoreDrawer::Panel { view, nested } | MoreDrawer::ClosedFrom { view, nested }, MoreEvent::Close) => {
                MoreDrawer::ClosedFrom { view, nested }
            }
            (_, MoreEvent::Close) => MoreDrawer::Closed,
        }
    }
}


#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Presence {
    #[default]
    Gone,
    Shown,
    Leaving { due_at: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PresenceEvent {
    Open { open: bool, now: f64 },
    Tick { now: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PresenceEffect {
    WakeAt(f64),
    Gone,
}

impl Presence {
    pub fn step(self, event: PresenceEvent) -> (Presence, Option<PresenceEffect>) {
        use Presence as P;
        match (self, event) {
            (_, PresenceEvent::Open { open: true, .. }) => (P::Shown, None),
            (P::Shown, PresenceEvent::Open { open: false, now }) => {
                let due_at = now + SLIDE_OUT;
                (P::Leaving { due_at }, Some(PresenceEffect::WakeAt(due_at)))
            }
            (P::Leaving { due_at }, PresenceEvent::Tick { now }) if now + 1e-9 >= due_at => (P::Gone, Some(PresenceEffect::Gone)),
            (state, _) => (state, None),
        }
    }

    pub fn mounted(self) -> bool {
        self != Presence::Gone
    }
}