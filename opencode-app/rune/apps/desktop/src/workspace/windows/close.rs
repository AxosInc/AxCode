
use rune::Tx;

use super::OPEN;
use crate::App;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloseKey {
    Tab(String),
    Window,
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseWindow {
    Close,
    Hide,
}

pub fn close_key(current_tab: Option<String>, has_tabs: bool, other_windows: bool) -> CloseKey {
    match current_tab {
        Some(id) => CloseKey::Tab(id),
        None if !has_tabs && other_windows => CloseKey::Window,
        None => CloseKey::Nothing,
    }
}

pub fn close_window(other_windows: bool, mac: bool) -> CloseWindow {
    if mac && !other_windows && !rune::quitting() { CloseWindow::Hide } else { CloseWindow::Close }
}

impl App {
    pub(crate) fn other_windows(&self) -> bool {
        let id = &rune::Tracked::untracked(&self.window).id;
        OPEN.with(|o| o.borrow().iter().any(|w| w.id != *id && w.life.saved()))
    }

    pub(crate) fn close_tab_key(&mut self, tx: &mut Tx) {
        if self.window.is_settings() {
            tx.close_window();
            return;
        }
        if self.tab_layout() == crate::layout_state::TabLayout::Inbox {
            return;
        }
        match close_key(self.current_tab(), !self.tabs.is_empty(), self.other_windows()) {
            CloseKey::Tab(id) => self.close_tab(&id, tx),
            CloseKey::Window => self.close_window(tx),
            CloseKey::Nothing => {}
        }
    }

    pub(crate) fn close_window(&mut self, tx: &mut Tx) {
        if self.window.is_settings() {
            tx.close_window();
            return;
        }
        let others = self.other_windows();
        match close_window(others, cfg!(target_os = "macos")) {
            CloseWindow::Close => {
                #[cfg(not(target_arch = "wasm32"))]
                if !cfg!(target_os = "macos") && !others && crate::background_notice::holds_quit(self, tx) {
                    return;
                }
                tx.close_window();
            }
            CloseWindow::Hide => match self.app_handle() {
                Some(app) => {
                    self.window.hidden = true;
                    self.window.focused = false;
                    if crate::plugin_host::services::app_meta::step_visibility(
                        self,
                        crate::plugin_host::services::app_meta::VisibilityEvent::Hidden(true),
                    ) {
                        crate::plugin_host::bump();
                    }
                    super::set_focused(&self.window.id, false);
                    crate::plugin_host::aux_windows::hide_all(self);
                    self.sync_visible_browser_tabs();
                    app.hide();
                }
                None => tx.close_window(),
            },
        }
    }

    pub(crate) fn close_all_windows(&mut self, tx: &mut Tx) {
        let id = self.window.id.clone();
        let others: Vec<_> = OPEN.with(|o| o.borrow().iter().filter(|w| w.id != id && (w.life.saved() || w.life.is_settings())).map(|w| w.app.clone()).collect());
        for app in others {
            app.close();
        }
        match self.app_handle() {
            Some(app) if cfg!(target_os = "macos") && !rune::quitting() => {
                self.window.hidden = true;
                self.window.focused = false;
                if crate::plugin_host::services::app_meta::step_visibility(
                    self,
                    crate::plugin_host::services::app_meta::VisibilityEvent::Hidden(true),
                ) {
                    crate::plugin_host::bump();
                }
                super::set_focused(&self.window.id, false);
                crate::plugin_host::aux_windows::hide_all(self);
                self.sync_visible_browser_tabs();
                app.hide();
            }
            _ => tx.close_window(),
        }
    }
    pub(crate) fn reveal(&mut self) -> bool {
        if !std::mem::take(&mut self.window.hidden) {
            return false;
        }
        if crate::plugin_host::services::app_meta::step_visibility(
            self,
            crate::plugin_host::services::app_meta::VisibilityEvent::Hidden(false),
        ) {
            crate::plugin_host::bump();
        }
        if let Some(app) = self.app_handle() {
            app.open();
        }
        crate::plugin_host::aux_windows::show_all(self);
        true
    }

    pub(crate) fn app_handle(&self) -> Option<rune::AppHandle<App>> {
        let id = &self.window.id;
        OPEN.with(|o| o.borrow().iter().find(|w| &w.id == id).map(|w| w.app.clone()))
    }
}