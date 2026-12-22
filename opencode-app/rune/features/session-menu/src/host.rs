
use std::path::PathBuf;

use opencode_kit::client::{Server, Write};
use opencode_kit::model::{SessionInfo, Transcript};
use opencode_kit::servers::ServerKey;
use opencode_kit::wire_error::WireError;
use opencode_ui::popup::{Menu, PopupAnchor};
use rune::{El, FileDialogOptions, Tx};
use serde_json::Value;
use opencode_ui::palette::Pal;

use crate::Menus;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offered {
    Sent,
    NoWriter,
    ReadOnly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionMarks {
    pub attention: bool,
    pub busy: bool,
    pub unread: bool,
}

pub use opencode_runtime::TabSummary;

pub type MenuPick = Box<dyn FnOnce(&mut dyn SessionMenuHost, Option<&str>, &mut Tx)>;

pub type HostAction = Box<dyn FnOnce(&mut dyn SessionMenuHost, &mut Tx) + Send>;

pub type HostDeliverer = Box<dyn Fn(HostAction) + Send + 'static>;

pub type SaveFileDone = Box<dyn FnOnce(&mut dyn SessionMenuHost, Result<Option<PathBuf>, String>, &mut Tx) + Send>;

pub trait SessionMenuHost: opencode_kernel::AppEnv + opencode_kernel::AppOverlays {
    fn menus(&self) -> &Menus;
    fn menus_mut(&mut self) -> &mut Menus;

    fn sessions(&self) -> &[SessionInfo] {
        &[]
    }
    fn sessions_mut(&mut self) -> Option<&mut Vec<SessionInfo>> {
        None
    }
    fn session(&self, id: &str) -> Option<&SessionInfo> {
        self.sessions().iter().find(|s| s.id == id)
    }
    fn transcript(&self, id: &str) -> Option<&Transcript> {
        let _ = id;
        None
    }
    fn root_of<'a>(&'a self, id: &'a str) -> &'a str {
        id
    }
    fn session_marks(&self, root_id: &str) -> SessionMarks {
        let _ = root_id;
        SessionMarks::default()
    }

    fn tabs(&self) -> Vec<TabSummary> {
        Vec::new()
    }
    fn strip_tabs(&self) -> Vec<TabSummary> {
        self.tabs()
    }
    fn layout_has_sidebar(&self) -> bool {
        false
    }
    fn project_navigation(&self) -> bool {
        false
    }
    fn navigation_prototype(&self) -> bool {
        false
    }
    fn side_focused(&self) -> bool {
        false
    }
    fn stage_active(&self) -> bool {
        false
    }

    fn active_server(&self) -> ServerKey {
        ServerKey::sidecar()
    }
    fn storage_boot_readable(&self) -> bool {
        self.storage_ready()
    }
    fn live_server(&self) -> Option<&Server> {
        None
    }
    fn checkout_known(&self, server: &ServerKey, id: &str) -> bool {
        let _ = (server, id);
        false
    }
    fn checkout_read_menu(&self, server: &ServerKey, id: &str) -> Option<bool> {
        let _ = (server, id);
        None
    }
    fn session_copy_info(&self, server: &ServerKey, id: &str) -> Option<(String, String)> {
        if *server == self.active_server() {
            return self.session(id).map(|i| (i.title.clone(), i.project.clone()));
        }
        None
    }
    fn with_server(&mut self, server: &ServerKey, f: &mut dyn FnMut(&mut dyn SessionMenuHost)) -> bool {
        let _ = (server, f);
        false
    }
    fn write_server_quiet(&mut self, write: Write) -> Offered {
        if self.write_server(write) { Offered::Sent } else { Offered::NoWriter }
    }
    fn write_server(&mut self, write: Write) -> bool {
        let _ = write;
        false
    }

    fn mark_viewed(&mut self, root: &str) {
        let Some(idle) = self.session(root).filter(|info| info.unread()).and_then(|info| info.idle) else { return };
        if let Some(info) = self.sessions_mut().and_then(|sessions| sessions.iter_mut().find(|i| i.id == root)) {
            info.viewed = Some(idle);
        }
        self.write_server(Write::View { session: root.to_owned(), idle });
    }

    fn server_label(&self, server: &ServerKey) -> String {
        server.as_str().to_owned()
    }
    fn format_wire_error(&self, what: &str, error: &WireError) -> String {
        let _ = what;
        error.to_string()
    }

    fn open_popup(&mut self, menu: Menu, anchor: PopupAnchor, tx: &mut Tx, on_pick: MenuPick) {
        drop((menu, anchor, tx, on_pick));
    }
    fn popup_surface(&self, p: &Pal, menu: &Menu, active: Option<usize>) -> El {
        let _ = (p, menu, active);
        rune::el()
    }

    fn toast_fail(&mut self, title: &str, description: &str) {
        let _ = (title, description);
    }
    fn toast_say(&mut self, title: &str, description: &str) {
        let _ = (title, description);
    }
    fn toast_succeed(&mut self, title: &str, description: &str) {
        let _ = (title, description);
    }
    fn toast_wire_error(&mut self, error: WireError) {
        let _ = error;
    }
    fn toast_wire_error_titled(&mut self, title: &str, error: WireError) {
        let _ = (title, error);
    }
    fn offer_delete_undo(&mut self, title: &str, server: ServerKey, session: String, hidden: Vec<SessionInfo>) {
        let _ = (title, server, session, hidden);
    }

    fn storage_ready(&self) -> bool {
        false
    }
    fn storage_read_json(&self, namespace: &str, key: &str) -> Option<Value> {
        let _ = (namespace, key);
        None
    }
    fn storage_write_json(&mut self, namespace: &str, key: &str, value: &Value) {
        let _ = (namespace, key, value);
    }
    fn touch_peers(&mut self) {}

    fn on_rename_focus_taken(&mut self) {}
    fn save_tabs(&mut self) {}
    fn refresh_session(&mut self, id: &str) {
        let _ = id;
    }
    fn open_session(&mut self, server: &ServerKey, id: &str, tx: &mut Tx) {
        let _ = (server, id, tx);
    }
    fn pin_menu_extra(&self, _server: &ServerKey, _id: &str) -> Vec<crate::Line> {
        Vec::new()
    }
    fn run_pin_menu_extra(&mut self, _server: &ServerKey, _id: &str, _menu_id: &str, _tx: &mut Tx) -> bool {
        false
    }
    fn tab_menu_extra(&self, _uid: &str) -> Vec<crate::Line> {
        Vec::new()
    }
    fn run_tab_menu_extra(&mut self, _uid: &str, _menu_id: &str, _tx: &mut Tx) -> bool {
        false
    }
    fn close_tab(&mut self, uid: &str, tx: &mut Tx) {
        let _ = (uid, tx);
    }
    fn shown_tab(&self) -> Option<String> {
        None
    }
    fn show_tab(&mut self, uid: &str, tx: &mut Tx) {
        let _ = (uid, tx);
    }
    fn is_session_pinned(&self, server: &ServerKey, id: &str) -> bool {
        let _ = (server, id);
        false
    }
    fn toggle_session_pin(&mut self, server: &ServerKey, id: &str) {
        let _ = (server, id);
    }
    fn open_session_in_background(&mut self, server: &ServerKey, id: &str) {
        let _ = (server, id);
    }
    fn archive_session(&mut self, server: &ServerKey, id: &str, tx: &mut Tx) {
        let _ = (server, id, tx);
    }
    fn unarchive_session(&mut self, server: &ServerKey, id: &str) {
        let _ = (server, id);
    }
    fn duplicate_session(&mut self, server: &ServerKey, id: &str, tx: &mut Tx) {
        let _ = (server, id, tx);
    }
    fn record_inbox_shown(&mut self) {}
    fn on_sessions_hidden(&mut self, server: &ServerKey, ids: &[String]) {
        let _ = (server, ids);
    }
    fn on_sessions_unhidden(&mut self, server: &ServerKey) {
        let _ = server;
    }
    fn on_session_renamed(&mut self, server: &ServerKey, id: &str, title: &str) {
        let _ = (server, id, title);
    }
    fn on_sessions_removed(&mut self, server: &ServerKey, gone: &[String], tx: &mut Tx) {
        let _ = (server, gone, tx);
    }
    fn on_archive_replied(&mut self, session: String, ok: bool, tx: &mut Tx) {
        let _ = (session, ok, tx);
    }
    fn on_unarchive_replied(&mut self, session: String, ok: bool, why: &str, tx: &mut Tx) {
        let _ = (session, ok, why, tx);
    }
    fn deliverer(&self) -> Option<HostDeliverer> {
        None
    }
    fn save_file(&mut self, options: FileDialogOptions, tx: &mut Tx, on_done: SaveFileDone) {
        drop((options, tx, on_done));
    }
}

pub(crate) fn on_server<R>(
    host: &mut dyn SessionMenuHost,
    server: &ServerKey,
    f: impl FnOnce(&mut dyn SessionMenuHost) -> R,
) -> Option<R> {
    if *server == host.active_server() {
        return Some(f(host));
    }
    let mut slot = Some(f);
    let mut out = None;
    let ran = host.with_server(server, &mut |h| {
        if let Some(cb) = slot.take() {
            out = Some(cb(h));
        }
    });
    ran.then_some(out).flatten()
}