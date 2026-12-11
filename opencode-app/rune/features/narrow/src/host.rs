
use rune::{El, PointerPress, Tx};
use opencode_ui::palette::Pal;

use crate::Narrow;
use crate::session::NarrowView;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NarrowChrome {
    pub hairline: f32,
    pub bottom: bool,
}

impl Default for NarrowChrome {
    fn default() -> Self {
        Self { hairline: 1.0, bottom: false }
    }
}

pub use opencode_runtime::TabStatus;

pub type NarrowTabStatus = opencode_runtime::TabStatus;

#[derive(Clone, Debug)]
pub struct NarrowTab {
    pub uid: String,
    pub title: String,
    pub is_draft: bool,
    pub status: Option<NarrowTabStatus>,
}

pub trait NarrowHost: opencode_kernel::AppEnv {
    fn narrow_state(&self) -> &Narrow;
    fn narrow_state_mut(&mut self) -> &mut Narrow;

    fn stage_active(&self) -> bool {
        false
    }
    fn layout_has_sidebar(&self) -> bool {
        false
    }
    fn settings_open(&self) -> bool {
        false
    }
    fn is_home_route(&self) -> bool {
        false
    }

    fn chrome(&self) -> NarrowChrome {
        NarrowChrome::default()
    }

    fn current_tab_uid(&self) -> Option<String> {
        None
    }
    fn tab_count(&self) -> usize {
        0
    }
    fn narrow_tab(&self, uid: &str) -> Option<NarrowTab> {
        self.narrow_tabs().into_iter().find(|t| t.uid == uid)
    }
    fn narrow_tabs(&self) -> Vec<NarrowTab> {
        Vec::new()
    }
    fn tab_avatar(&self, p: &Pal, uid: &str) -> El {
        let _ = (p, uid);
        rune::el()
    }

    fn narrow_views(&self) -> Vec<NarrowView> {
        Vec::new()
    }
    fn location_trigger(&self, p: &Pal, session_id: &str) -> Option<El> {
        let _ = (p, session_id);
        None
    }
    fn render_narrow_panel(&self, p: &Pal, session_id: &str, view: &str, view_title: Option<&str>, width: f32) -> El {
        let _ = (p, session_id, view, view_title, width);
        rune::el()
    }

    fn on_enter_narrow_view(&mut self, session_id: &str, view: &str, tx: &mut Tx) {
        let _ = (session_id, view, tx);
    }
    fn sync_narrow_review_wrap(&mut self) {}

    fn open_settings(&mut self) {}
    fn new_session(&mut self, tx: &mut Tx) {
        let _ = tx;
    }
    fn toggle_home(&mut self, tx: &mut Tx) {
        let _ = tx;
    }
    fn select_tab(&mut self, uid: &str, tx: &mut Tx) {
        let _ = (uid, tx);
    }
    fn close_tab(&mut self, uid: &str, tx: &mut Tx) {
        let _ = (uid, tx);
    }
    fn open_tab_menu(&mut self, uid: &str, press: PointerPress, tx: &mut Tx) {
        let _ = (uid, press, tx);
    }
}