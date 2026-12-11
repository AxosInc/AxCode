
use opencode_kit::client::Server;
use opencode_kit::servers::ServerKey;
use rune::Tx;
use serde_json::Value;

use crate::{Kinds, Notifier};

#[derive(Clone, Debug, PartialEq)]
pub enum NotificationReply<'a> {
    Permission(&'a str),
    Question(Value),
}

pub trait NotificationsHost: opencode_kernel::AppEnv {
    fn notifier(&self) -> &Notifier;
    fn notifier_mut(&mut self) -> &mut Notifier;

    fn notification_prefs(&self) -> Kinds {
        Kinds::default()
    }
    fn live_server(&self) -> Option<&Server> {
        None
    }

    fn is_window_focused(&self) -> bool {
        rune_notify::app_focused()
    }
    fn window_id(&self) -> &str {
        ""
    }
    fn window_exists(&self, window_id: &str) -> bool {
        let _ = window_id;
        false
    }

    fn active_server_key(&self) -> ServerKey {
        ServerKey::sidecar()
    }
    fn own_server_base(&self) -> Option<String> {
        None
    }

    fn session_title(&self, session_id: &str) -> Option<String> {
        let _ = session_id;
        None
    }
    fn root_session_id<'a>(&'a self, session_id: &'a str) -> &'a str {
        session_id
    }
    fn is_root_session(&self, session_id: &str) -> bool {
        self.root_session_id(session_id) == session_id
    }
    fn is_session_silenced(&self, session_id: &str) -> bool {
        let _ = session_id;
        false
    }
    fn auto_accepts_permission(&self, session_id: &str) -> bool {
        let _ = session_id;
        false
    }

    fn is_tab_open(&self, session_id: &str) -> bool {
        let _ = session_id;
        false
    }
    fn tab_title(&self, session_id: &str) -> Option<String> {
        self.is_tab_open(session_id)
            .then(|| self.session_title(session_id).unwrap_or_default())
    }
    fn has_tab_for_root(&self, root_session_id: &str) -> bool {
        self.is_tab_open(root_session_id)
    }

    fn has_pending_request(&self, request_id: &str) -> bool {
        let _ = request_id;
        false
    }
    fn read_requests(&mut self, session_id: &str) {
        let _ = session_id;
    }

    fn activate_window(&mut self, token: Option<&str>) {
        let _ = token;
        rune_notify::bring_to_front();
    }
    fn open_session_from_notification(&mut self, server: &ServerKey, session_id: &str, tx: &mut Tx) {
        let _ = (server, session_id, tx);
    }
    fn reply_permission_or_question(&mut self, request_id: &str, reply: NotificationReply<'_>) {
        let _ = (request_id, reply);
    }
    fn mark_read(&mut self, session_id: &str) {
        let _ = session_id;
    }
    fn on_extension_notification_clicked(&mut self, ext_id: &str, notif_id: &str) {
        let _ = (ext_id, notif_id);
    }
    fn on_plugin_notification_clicked(&mut self, plugin_id: &str, callback_id: &str, tx: &mut Tx) {
        let _ = (plugin_id, callback_id, tx);
    }
    fn takes_extension_clicks(&self) -> bool {
        false
    }
}