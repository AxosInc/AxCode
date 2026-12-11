
use std::collections::VecDeque;

use serde_json::Value;

use crate::{
    appearance, attachments, background, browser, copied, deep_links, demo, diagnostics, diagram,
    disclosure, glitch, jump, language, line_reveal, motion_log, new_session, open_story, pickers,
    pinch, plugin_host, reconnect, served, session_state, stories, submit, tabs, text_rendering,
    tool_open, undo, view, working,
};

#[derive(Default)]
pub struct FixtureRun {
    pub(crate) fixture: rune::Tracked<Value>,
    pub(crate) playback: rune::Tracked<VecDeque<(f64, String, Value)>>,
    pub(crate) served: rune::Tracked<served::Served>,
    pub(crate) base_ms: rune::Tracked<i64>,
    pub(crate) open_demo: rune::Tracked<Option<open_story::Demo>>,
    pub demo: rune::Tracked<demo::Demo>,
    pub stage: rune::Tracked<Option<stories::Stage>>,
    pub variant: rune::Tracked<usize>,
}

#[derive(Default)]
pub struct DiagState {
    pub debug: rune::Tracked<bool>,
    pub status: rune::Tracked<String>,
    pub knobs: rune::Tracked<Box<rune_knobs::Knobs>>,
    pub glitch: rune::Tracked<glitch::Glitch>,
    pub(crate) motion_events: rune::Tracked<motion_log::Events>,
    pub diagnostics: rune::Tracked<diagnostics::Diagnostics>,
}

#[derive(Default)]
pub struct WorkspacePanes {
    pub browser: rune::Tracked<Box<browser::BrowserPane>>,
    pub panel_sidebar: rune::Tracked<plugin_host::native::sidebar::PanelSidebar>,
    pub tool_open: rune::Tracked<Option<tool_open::Opened>>,
}

#[derive(Default)]
pub struct ShellGestures {
    pub tab_drag: rune::Tracked<rune_kit::shell::TabDragState>,
    pub tab_preview: rune::Tracked<view::tab_preview::Preview>,
    pub closed: rune::Tracked<tabs::Closed>,
    pub tab_closed_ms: rune::Tracked<Option<i64>>,
    pub zoom_pinch: rune::Tracked<pinch::Pinch>,
    pub sidebar_drag: rune::Tracked<view::sidebar::Resize>,
    pub(crate) home_return_tab: rune::Tracked<Option<String>>,
}

#[derive(Default)]
pub struct TimelineFx {
    pub expanded: rune::Tracked<disclosure::Disclosures>,
    pub line_hold: rune::Tracked<line_reveal::Hold>,
    pub copied: rune::Tracked<copied::Copied>,
    pub diagram: rune::Tracked<diagram::Diagrams>,
    pub ends: rune::Tracked<jump::Ends>,
    pub agent_hover: rune::Tracked<Option<String>>,
    pub working: rune::Tracked<working::Working>,
}

#[derive(Default)]
pub struct AppearanceState {
    pub reduced_motion: rune::Tracked<bool>,
    pub motion: rune::Tracked<appearance::Motion>,
    pub text_rendering: rune::Tracked<text_rendering::Rendering>,
    pub(crate) background: rune::Tracked<background::Background>,
    pub language: rune::Tracked<language::Applied>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) framed: rune::Tracked<bool>,
    pub icons: rune::Tracked<project_icon::Icons>,
}

#[derive(Default)]
pub struct ComposerExt {
    pub attach: rune::Tracked<Box<attachments::Attach>>,
    pub pickers: rune::Tracked<Box<pickers::Pickers>>,
    pub undos: rune::Tracked<undo::Undos>,
}

#[derive(Default)]
pub struct QueueState {
    pub submit: rune::Tracked<submit::Submit>,
    pub(crate) sends: rune::Tracked<u32>,
    pub starts: rune::Tracked<new_session::Starts>,
}

#[derive(Default)]
pub struct PlatformServices {
    pub deep_links: rune::Tracked<deep_links::DeepLinks>,
    pub server_links: rune::Tracked<reconnect::Links>,
    pub session_states: rune::Tracked<session_state::States>,
}