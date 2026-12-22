
#![forbid(unsafe_code)]

pub mod closing;
pub mod dock;
pub mod drag;
pub mod host;
pub mod keys;
pub mod menus;
pub mod persist;
pub mod resize;
pub mod state;
pub mod tabs;
pub mod view;
pub mod width;

use opencode_ui::keymap::Bind;
use rune::{El, Icon, Tx};
use opencode_ui::palette::Pal;

pub use host::{PanelChrome, PanelsHost};
pub use keys::{closing_side_entry, panels_ime, panels_key, poll_panels, select_adjacent_side_tab};
pub use opencode_runtime::DockPlacement;
pub use state::{
    BackgroundOpen, BackgroundOpenEvent, CloseTabGuard, CloseTabGuardEffect, CloseTabGuardEvent, EdgeFlight,
    EdgeFlightEffect, EdgeFlightEvent, EmptySpan, FocusMode, NewTabEntry, ResolvedEntry, ResolvedRegion,
    SavedKeyboardFocus, SessionSideState, SideFocus, SideFocusEvent, SideMenu, SideState, StripScroll, Visibility,
    adopt_child_strip, all_panels, bottom_open, bottom_stored_open, close_side_tab, dismiss_side_new_tab, find_panel,
    hide_side_tab,
    keeping_keyboard, live_new_tabs, move_side_tab, open_side_new_tab, open_side_tab, open_side_tab_for_session,
    pane_shown_tab, panes_shown, promote_preview_tab, release_strip_width_holds, reopen_closed_side_tab, resolve_side_region, select_side_tab,
    session_side, session_side_mut, show_pane_tab, show_side_tab, shown_new_tab, side_mounted, side_open,
    side_stored_open, side_tab_visible, tab_state, toggle_bottom_region, toggle_side_region,
};
pub use tabs::{ClosedSideTab, SessionTabState, SessionTabs, panel_key, split_panel_key};

pub const TERMINAL_PLUGIN: &str = "terminal";

pub static TERMINAL_ICON: Icon = Icon {
    name: "terminal-tab",
    view: 20.0,
    body: r#"<path d="M6.5 8L8.64286 10L6.5 12M10.9286 12H13.5M2 18H18V2H2V18Z" stroke="currentColor" stroke-linecap="square" fill="none"/>"#,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SessionPane {
    Side,
    Split,
    Bottom,
}

impl SessionPane {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Side => "side",
            Self::Split => "split",
            Self::Bottom => "bottom",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "side" => Some(Self::Side),
            "split" => Some(Self::Split),
            "bottom" => Some(Self::Bottom),
            _ => None,
        }
    }
}

pub const SESSION_PANES: [SessionPane; 3] = [
    SessionPane::Side,
    SessionPane::Split,
    SessionPane::Bottom,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseButtonMode {
    Standard,
    Hover,
    None,
}

#[derive(Clone, Debug)]
pub struct PanelTabDesc {
    pub id: String,
    pub title: String,
    pub icon: Option<&'static Icon>,
    pub badge: Option<String>,
    pub pinned: bool,
    pub first: bool,
    pub fallback: bool,
    pub transient: bool,
    pub missing: bool,
    pub hidden: bool,
    pub file: Option<String>,
    pub group: Option<&'static str>,
    pub closable: CloseButtonMode,
    pub draggable: bool,
}

impl PanelTabDesc {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
            badge: None,
            pinned: false,
            first: false,
            fallback: false,
            transient: false,
            missing: false,
            hidden: false,
            file: None,
            group: None,
            closable: CloseButtonMode::Standard,
            draggable: true,
        }
    }

    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn badge(mut self, badge: impl Into<String>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    pub fn group(mut self, group: &'static str) -> Self {
        self.group = Some(group);
        self
    }

    pub fn file(mut self, path: impl Into<String>) -> Self {
        self.file = Some(path.into());
        self
    }

    pub fn first(mut self) -> Self {
        self.first = true;
        self
    }

    pub fn fallback(mut self) -> Self {
        self.fallback = true;
        self
    }

    pub fn pinned(mut self) -> Self {
        self.pinned = true;
        self.closable = CloseButtonMode::None;
        self
    }

    pub fn undraggable(mut self) -> Self {
        self.draggable = false;
        self
    }

    pub fn transient(mut self) -> Self {
        self.transient = true;
        self
    }

    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    pub fn missing(mut self, missing: bool) -> Self {
        self.missing = missing;
        self
    }

    pub fn closable(mut self, mode: CloseButtonMode) -> Self {
        self.closable = mode;
        self
    }

    pub fn can_close(&self) -> bool {
        !self.pinned && self.closable != CloseButtonMode::None
    }
}

#[derive(Clone, Debug)]
pub struct PanelLauncherDesc {
    pub id: &'static str,
    pub title: String,
    pub description: Option<String>,
    pub icon: &'static Icon,
    pub shortcut: &'static [Bind],
    pub order: i32,
    pub opened: bool,
    pub command: Option<&'static str>,
}

impl PanelLauncherDesc {
    pub fn new(id: &'static str, title: impl Into<String>, icon: &'static Icon, order: i32) -> Self {
        Self { id, title: title.into(), description: None, icon, shortcut: &[], order, opened: false, command: None }
    }

    pub fn description(mut self, description: Option<String>) -> Self {
        self.description = description;
        self
    }

    pub fn shortcut(mut self, shortcut: &'static [Bind]) -> Self {
        self.shortcut = shortcut;
        self
    }

    pub fn command(mut self, command: Option<&'static str>) -> Self {
        self.command = command;
        self
    }

    pub fn opened(mut self, opened: bool) -> Self {
        self.opened = opened;
        self
    }

    pub fn keycaps(&self, host: &dyn PanelsHost) -> Vec<String> {
        if let Some(&bind) = self.shortcut.iter().find(|b| !b.keycaps().is_empty()) {
            return bind.keycaps();
        }
        self.command.map_or_else(Vec::new, |id| opencode_ui::keymap::sequence::caps(&host.command_strokes(id)))
    }
}

#[derive(Clone, Copy)]
pub struct Launch(pub &'static str);

impl Launch {
    pub fn run(self, host: &mut dyn PanelsHost, id: &str, pane: SessionPane, tx: &mut Tx) {
        host.open_panel_entry(self.0, id, pane, tx);
    }

    pub fn hover(self, host: &mut dyn PanelsHost, id: &str, tx: &mut Tx) {
        host.hover_panel_entry(self.0, id, tx);
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClosedPanelTab {
    pub title: Option<String>,
    pub icon_name: Option<String>,
    pub detail: Option<String>,
    pub data: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ClosedTabInfo {
    Default,
    Deny,
    Allow(ClosedPanelTab),
}

pub struct PanelSessionCtx<'a> {
    pub plugin: &'static str,
    pub session_id: &'a str,
    pub directory: &'a str,
    pub project_id: &'a str,
    pub open_ids: &'a [String],
}

pub struct PanelViewCtx<'a> {
    pub plugin: &'static str,
    pub session_id: &'a str,
    pub directory: &'a str,
    pub project_id: &'a str,
    pub pane: SessionPane,
    pub pane_size: (f32, f32),
    pub env_scale: f32,
    pub tab: &'a PanelTabDesc,
    pub visible: bool,
    pub focused: bool,
    pub mobile: bool,
}

#[derive(Clone, Copy)]
pub struct PanelRegistration {
    pub plugin: &'static str,
    pub order: i32,
    pub default_pane: SessionPane,
    pub transient: bool,
}

impl PanelRegistration {
    pub const fn new(plugin: &'static str, order: i32, default_pane: SessionPane, transient: bool) -> Self {
        Self { plugin, order, default_pane, transient }
    }

    pub fn list(&self, host: &dyn PanelsHost, ctx: &PanelSessionCtx<'_>) -> Vec<PanelTabDesc> {
        host.panel_list(ctx)
    }

    pub fn render(&self, host: &dyn PanelsHost, p: &Pal, ctx: &PanelViewCtx<'_>) -> El {
        host.panel_render(p, ctx)
    }

    pub fn is_wide(&self, host: &dyn PanelsHost) -> bool {
        host.panel_is_wide(self.plugin)
    }

    pub fn launcher_entries(&self, host: &dyn PanelsHost, ctx: &PanelSessionCtx<'_>) -> Vec<(PanelLauncherDesc, Launch)> {
        host.panel_launchers(ctx).into_iter().map(|d| (d, Launch(self.plugin))).collect()
    }

    pub fn focus(&self, host: &mut dyn PanelsHost, session: &str, tab: &str, restored: bool) {
        host.panel_focused(self.plugin, session, tab, restored);
    }

    pub fn enter(&self, host: &mut dyn PanelsHost, session: &str, tab: &str) {
        host.panel_focused(self.plugin, session, tab, false);
    }

    pub fn close(&self, host: &mut dyn PanelsHost, session: &str, tab: &str, tx: &mut Tx) {
        host.panel_closed(self.plugin, session, tab, tx);
    }

    pub fn closed_info(&self, host: &dyn PanelsHost, session: &str, tab: &PanelTabDesc) -> ClosedTabInfo {
        host.panel_closed_info(self.plugin, session, tab)
    }

    pub fn restore(&self, host: &mut dyn PanelsHost, session: &str, tab: &str, data: Option<&str>, tx: &mut Tx) -> bool {
        host.panel_restore(self.plugin, session, tab, data, tx)
    }

    pub fn lead(&self, host: &dyn PanelsHost, p: &Pal, tab: &PanelTabDesc, selected: bool) -> Option<El> {
        host.panel_tab_lead(p, self.plugin, tab, selected)
    }

    pub fn lead_stamp(&self, host: &dyn PanelsHost, p: &Pal, tab: &PanelTabDesc, selected: bool) -> Option<u64> {
        host.panel_tab_lead_stamp(p, self.plugin, tab, selected)
    }

    pub fn home_pane(&self, host: &dyn PanelsHost) -> SessionPane {
        host.panel_home_pane(self.plugin).unwrap_or(self.default_pane)
    }
}

pub fn icon_by_name(name: Option<&str>) -> &'static Icon {
    use rune_theme_opencode::icons as ic;
    match name {
        Some("globe") => &ic::GLOBE,
        Some("terminal") => &TERMINAL_ICON,
        Some("console") => &ic::CONSOLE,
        Some("review") => &ic::REVIEW,
        Some("code") => &ic::CODE_LINES,
        Some("file-tree") => &ic::FILE_TREE,
        _ => &ic::FOLDER,
    }
}