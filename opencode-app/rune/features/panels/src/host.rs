
use opencode_ui::keymap::Chord;
use rune::{El, Ime, KeyEvent, Tx};
use rune_knobs::Knobs;
use opencode_ui::palette::Pal;

use crate::state::{SideState, Visibility};
use crate::{ClosedTabInfo, DockPlacement, PanelLauncherDesc, PanelRegistration, PanelSessionCtx, PanelTabDesc, PanelViewCtx, SessionPane};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PanelChrome {
    pub top: f32,
    pub foot: f32,
    pub stamp: u64,
}

pub trait PanelsHost: opencode_kernel::AppEnv {
    fn side(&self) -> &SideState;
    fn side_mut(&mut self) -> &mut SideState;

    fn session_directory(&self, sid: &str) -> Option<&str>;
    fn session_project_id(&self, sid: &str) -> String {
        let _ = sid;
        String::new()
    }
    fn session_has_header(&self, sid: &str) -> bool {
        let _ = sid;
        true
    }

    fn settings_open(&self) -> bool {
        false
    }
    fn narrow(&self) -> bool {
        false
    }
    fn stage_active(&self) -> bool {
        false
    }
    fn sidebar_shown_w(&self) -> f32 {
        0.0
    }
    fn dock_placement(&self) -> DockPlacement {
        DockPlacement::Side
    }
    fn shared_side_panel(&self) -> bool {
        false
    }
    fn panel_chrome(&self) -> PanelChrome {
        PanelChrome { top: 8.0, foot: 0.0, stamp: 0 }
    }
    fn knobs(&self) -> &Knobs;

    fn composer_focused(&self) -> bool {
        false
    }
    fn composer_focused_untracked(&self) -> bool {
        self.composer_focused()
    }
    fn set_composer_focused(&mut self, focused: bool) {
        let _ = focused;
    }
    fn popup_holds_focus(&self) -> bool {
        false
    }
    fn plugin_field_focused(&self, plugin: &str) -> bool {
        let _ = plugin;
        false
    }
    fn blur_panel_fields(&mut self) {}

    fn command_chord(&self, id: &str) -> Option<Chord> {
        let _ = id;
        None
    }

    fn command_strokes(&self, id: &str) -> Vec<Chord> {
        self.command_chord(id).into_iter().collect()
    }

    fn resolve_closed_icon(&self, key: &str, name: Option<&str>) -> &'static rune::Icon {
        let _ = key;
        crate::icon_by_name(name)
    }

    fn plugin_surfaces_version(&self) -> u64 {
        0
    }
    fn plugin_tooltip_version(&self) -> u64 {
        0
    }
    fn panel_tabs_stamp(&self) -> u64 {
        self.plugin_surfaces_version()
    }
    fn panel_providers(&self) -> Vec<PanelRegistration> {
        Vec::new()
    }
    fn panel_list(&self, ctx: &PanelSessionCtx<'_>) -> Vec<PanelTabDesc> {
        let _ = ctx;
        Vec::new()
    }
    fn panel_render(&self, p: &Pal, ctx: &PanelViewCtx<'_>) -> El {
        let _ = (p, ctx);
        rune::el()
    }
    fn panel_is_wide(&self, plugin: &str) -> bool {
        let _ = plugin;
        false
    }
    fn panel_launchers(&self, ctx: &PanelSessionCtx<'_>) -> Vec<PanelLauncherDesc> {
        let _ = ctx;
        Vec::new()
    }
    fn panel_new_tab_slots(
        &self,
        p: &Pal,
        slot: &str,
        session_id: &str,
        pane: SessionPane,
        width: f32,
        focus_token: Option<u64>,
    ) -> Vec<El> {
        let _ = (p, slot, session_id, pane, width, focus_token);
        Vec::new()
    }
    fn open_panel_entry(&mut self, plugin: &str, id: &str, pane: SessionPane, tx: &mut Tx) {
        let _ = (plugin, id, pane, tx);
    }
    fn ensure_panel_plugin(&mut self, plugin: &str) {
        let _ = plugin;
    }
    fn hover_panel_entry(&mut self, plugin: &str, id: &str, tx: &mut Tx) {
        let _ = (plugin, id, tx);
    }
    fn panel_focused(&mut self, plugin: &str, session: &str, tab: &str, restored: bool) {
        let _ = (plugin, session, tab, restored);
    }
    fn panel_closed(&mut self, plugin: &str, session: &str, tab: &str, tx: &mut Tx) {
        let _ = (plugin, session, tab, tx);
    }
    fn panel_closed_info(&self, plugin: &str, session: &str, tab: &PanelTabDesc) -> ClosedTabInfo {
        let _ = (plugin, session, tab);
        ClosedTabInfo::Default
    }
    fn panel_restore(&mut self, plugin: &str, session: &str, tab: &str, data: Option<&str>, tx: &mut Tx) -> bool {
        let _ = (plugin, session, tab, data, tx);
        false
    }
    fn panel_tab_lead(&self, p: &Pal, plugin: &str, tab: &PanelTabDesc, selected: bool) -> Option<El> {
        let _ = (p, plugin, tab, selected);
        None
    }
    fn panel_tab_lead_stamp(&self, p: &Pal, plugin: &str, tab: &PanelTabDesc, selected: bool) -> Option<u64> {
        let _ = (p, plugin, tab, selected);
        None
    }
    fn panel_tab_extra_w(&self, plugin: &str, tab: &PanelTabDesc) -> f32 {
        let _ = (plugin, tab);
        0.0
    }
    fn panel_home_pane(&self, plugin: &str) -> Option<SessionPane> {
        let _ = plugin;
        None
    }
    fn wake_panel_launchers(&mut self) -> bool {
        false
    }

    fn handle_panel_ime(&mut self, ime: &Ime) -> bool {
        let _ = ime;
        false
    }
    fn handle_panel_command_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let _ = (ev, tx);
        false
    }
    fn handle_panel_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let _ = (ev, tx);
        false
    }

    fn place_narrow(&mut self, session_id: &str, key: &str, was: (Visibility, bool)) -> bool {
        let _ = (session_id, key, was);
        false
    }
    fn on_side_tab_selected(&mut self, key: &str) {
        let _ = key;
    }
    fn on_side_tab_closing(&mut self, session_id: &str, key: &str) {
        let _ = (session_id, key);
    }
    fn browser_tab_external_url(&self, id: u64) -> Option<String> {
        let _ = id;
        None
    }
    fn open_browser_tab_externally(&mut self, id: u64, tx: &mut Tx) {
        let _ = (id, tx);
    }
}