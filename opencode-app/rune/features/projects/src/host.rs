
use std::path::PathBuf;

use opencode_kit::client::{Server, Write};
use opencode_kit::model::{ModelRef, Project, SessionInfo};
use opencode_kit::servers::{Route, ServerKey};
use opencode_servers::ServerConn;
use opencode_servers::health::Health;
use opencode_kit::wire_error::WireError;
use rune::{El, FileDialogOptions, Tx};
use serde_json::{Map, Value};
use opencode_ui::palette::Pal;

pub use opencode_runtime::TabSummary;

use crate::ProjectsState;
use crate::home::Home;
use crate::jobs::ProjectsJob;
use crate::remote_picker::Picker;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedServer {
    pub conn: ServerConn,
    pub name: String,
}

impl ListedServer {
    pub fn key(&self) -> ServerKey {
        self.conn.key()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DefaultSelection {
    pub model: ModelRef,
    pub agent: String,
}

pub type FolderDialogDone = Box<dyn FnOnce(&mut dyn ProjectsHost, Result<Option<PathBuf>, String>, &mut Tx)>;

pub type FileDialogDone = Box<dyn FnOnce(&mut dyn ProjectsHost, Result<Option<PathBuf>, String>, &mut Tx)>;

pub trait ProjectsHost: opencode_kernel::AppEnv + opencode_kernel::AppOverlays {

    fn project_state(&self) -> &ProjectsState;
    fn project_state_mut(&mut self) -> &mut ProjectsState;

    fn home_state(&self) -> &Home;
    fn home_state_mut(&mut self) -> &mut Home;

    fn remote_picker(&self) -> &Picker;
    fn remote_picker_mut(&mut self) -> &mut Picker;


    fn projects(&self) -> &[Project];
    fn projects_mut(&mut self) -> &mut Vec<Project>;
    fn project(&self, id: &str) -> Option<&Project> {
        self.projects().iter().find(|p| p.id == id)
    }
    fn has_worktree_at(&self, project: &Project, dir: &str) -> bool {
        let _ = (project, dir);
        false
    }
    fn list_worktrees(&mut self, project_id: &str) {
        let _ = project_id;
    }
    fn sort_projects(&mut self) {}

    fn sessions(&self) -> &[SessionInfo] {
        &[]
    }
    fn sessions_mut(&mut self) -> Option<&mut Vec<SessionInfo>> {
        None
    }
    fn session(&self, id: &str) -> Option<&SessionInfo> {
        self.sessions().iter().find(|s| s.id == id)
    }
    fn session_active_ms(&self, session: &SessionInfo) -> i64 {
        session.updated
    }
    fn ensure_transcript(&mut self, session_id: &str) {
        let _ = session_id;
    }
    fn default_selection(&self) -> DefaultSelection {
        DefaultSelection::default()
    }

    fn tabs(&self) -> Vec<TabSummary> {
        Vec::new()
    }
    fn current_tab(&self) -> Option<TabSummary> {
        None
    }
    fn restore_project_tab_uid(&self) -> Option<String> {
        None
    }
    fn select_tab(&mut self, uid: &str, tx: &mut Tx) {
        let _ = (uid, tx);
    }


    fn home_dir(&self) -> &str {
        ""
    }
    fn default_dir(&self) -> &str {
        ""
    }
    fn set_default_dir(&mut self, dir: String) {
        let _ = dir;
    }
    fn set_draft_dir(&mut self, dir: String) {
        self.set_default_dir(dir);
    }
    fn current_route(&self) -> Route {
        Route::Home
    }
    fn is_home_route(&self) -> bool {
        self.current_route() == Route::Home
    }
    fn settings_open(&self) -> bool {
        false
    }
    fn close_settings(&mut self) {}
    fn project_navigation(&self) -> bool {
        false
    }


    fn active_server(&self) -> ServerKey {
        ServerKey::sidecar()
    }
    fn live_server(&self) -> Option<&Server> {
        None
    }
    fn own_server_base(&self) -> Option<String> {
        None
    }
    fn listed_servers(&self) -> Vec<ListedServer> {
        Vec::new()
    }
    fn server_is_listed_in_runtime(&self, key: &ServerKey) -> bool {
        self.listed_servers().iter().any(|e| e.key() == *key)
    }
    fn server_health(&self, key: &ServerKey) -> Option<Health> {
        let _ = key;
        None
    }
    fn server_label(&self, conn: &ServerConn) -> String {
        opencode_servers::registry::server_label(conn, conn.builtin(), None, opencode_i18n::t!("server.thisComputer"))
    }
    fn server_label_of(&self, key: &ServerKey) -> String {
        self.listed_servers()
            .into_iter()
            .find(|e| e.key() == *key)
            .map_or_else(|| key.as_str().to_owned(), |e| self.server_label(&e.conn))
    }
    fn server_client(&self, conn: &ServerConn) -> Option<Server> {
        let http = conn.http()?;
        let server = Server::new(&http.url);
        Some(match &http.password {
            Some(p) => server.with_password(p),
            None => server,
        })
    }
    fn is_server_connected(&self, key: &ServerKey) -> bool {
        let _ = key;
        true
    }
    fn lists_saved_sessions(&self, key: &ServerKey) -> bool {
        let _ = key;
        false
    }
    fn server_sources_hydrated(&self) -> bool {
        true
    }
    fn home_sync_stamp(&self) -> u64 {
        0
    }
    fn can_write(&self) -> bool {
        self.is_live() && !self.is_stage()
    }
    fn is_offline(&self) -> bool {
        false
    }
    fn is_stage(&self) -> bool {
        false
    }
    fn switch_server(&mut self, key: &ServerKey) {
        let _ = key;
    }
    fn with_server(&mut self, server: &ServerKey, f: &mut dyn FnMut(&mut dyn ProjectsHost)) -> bool {
        let _ = (server, f);
        false
    }
    fn write_server(&mut self, write: Write) -> bool {
        let _ = write;
        false
    }
    fn request_projects(&self) {}
    fn retry_servers(&mut self, tx: &mut Tx) {
        let _ = tx;
    }


    fn attended(&self) -> bool {
        !rune::is_headless()
    }


    fn storage_read_json(&self, namespace: &str, key: &str) -> Option<Value> {
        let _ = (namespace, key);
        None
    }
    fn storage_write_json(&mut self, namespace: &str, key: &str, value: &Value) {
        let _ = (namespace, key, value);
    }


    fn set_status(&mut self, status: String) {
        let _ = status;
    }
    fn toast_fail(&mut self, title: &str, description: &str) {
        let _ = (title, description);
    }
    fn toast_say(&mut self, title: &str, description: &str) {
        let _ = (title, description);
    }
    fn toast_waiting(&mut self, message: &str) -> u64 {
        let _ = message;
        0
    }
    fn toast_dismiss(&mut self, id: u64) {
        let _ = id;
    }
    fn format_wire_error(&self, what: &str, error: &WireError) -> String {
        let _ = what;
        error.to_string()
    }


    fn before_open_project_dialog(&mut self) -> bool {
        false
    }
    fn restore_composer_focus(&mut self) {}
    fn open_folder_dialog(&mut self, options: FileDialogOptions, tx: &mut Tx, on_done: FolderDialogDone) {
        drop((options, tx, on_done));
    }
    fn open_file_dialog(&mut self, options: FileDialogOptions, tx: &mut Tx, on_done: FileDialogDone) {
        drop((options, tx, on_done));
    }
    fn open_project_dialog(&mut self, tx: &mut Tx) {
        let _ = tx;
    }
    fn open_draft_in(&mut self, server: &ServerKey, directory: &str, tx: &mut Tx) {
        let _ = (server, directory, tx);
    }
    fn session_location_picked(&mut self, attempt: rune::machine::Attempt, directory: Option<String>, tx: &mut Tx) {
        let _ = (attempt, directory, tx);
    }
    fn open_session(&mut self, server: &ServerKey, id: &str, tx: &mut Tx) {
        let _ = (server, id, tx);
    }
    fn open_session_now(&mut self, id: &str, tx: &mut Tx) {
        let server = self.active_server();
        self.open_session(&server, id, tx);
    }
    fn project_badge(&self, p: &Pal, project: Option<&Project>, name: &str) -> El {
        let _ = (p, project, name);
        rune::el()
    }


    fn spawn_job(&mut self, job: ProjectsJob) {
        let _ = job;
    }
}

pub fn on_server<R>(
    host: &mut dyn ProjectsHost,
    server: &ServerKey,
    f: impl FnOnce(&mut dyn ProjectsHost) -> R,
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

pub(crate) fn storage_update_host(
    host: &mut dyn ProjectsHost,
    namespace: &str,
    key: &str,
    f: impl FnOnce(&mut Map<String, Value>),
) {
    let before = host
        .storage_read_json(namespace, key)
        .filter(Value::is_object)
        .unwrap_or_else(|| Value::Object(Map::new()));
    let mut after = before.clone();
    if let Some(map) = after.as_object_mut() {
        f(map);
    }
    if after != before {
        host.storage_write_json(namespace, key, &after);
    }
}