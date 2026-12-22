
use opencode_code_view::KeyMatch;
use opencode_kit::client::Server;
use opencode_kit::wire_error::WireError;
use opencode_ui::keymap::Bind;
use opencode_ui::popup::Menu;
use rune::{DragItem, El, KeyEvent, PopupAnchor, Tx};
use rune_kit::diff::FileStatus;
use serde_json::Value;
use opencode_ui::palette::Pal;

use crate::FilesPane;

#[derive(Clone, Copy, Debug, Default)]
pub struct FilesKeyMatch;

impl KeyMatch for FilesKeyMatch {
    fn is_find(&self, ev: &KeyEvent, tx: &Tx) -> bool {
        Bind::Find.matches_tx(ev, tx)
    }

    fn is_copy_selection(&self, ev: &KeyEvent, tx: &Tx) -> bool {
        Bind::CopySelection.matches_tx(ev, tx)
    }
}

pub type MenuPick = Box<dyn FnOnce(&mut dyn FilesHost, Option<&str>, &mut Tx)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenInMenuOption {
    pub item_id: String,
    pub label: &'static str,
    pub icon: &'static str,
    pub checked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenInCurrent {
    pub label: &'static str,
    pub icon: &'static str,
    pub busy: bool,
}

#[derive(Clone, Debug)]
pub enum FilesJob {
    CheckCodePath {
        session_id: String,
        doc_path: String,
        code: String,
        directory: String,
        target: String,
    },
    ResolveCodeLink {
        session_id: String,
        directory: String,
        path: String,
        code: String,
        lines: Option<(u32, u32)>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolvedCodeLink {
    File(String),
    Picker(String),
}

#[derive(Clone, Debug)]
pub enum FilesReply {
    CodePathChecked {
        session_id: String,
        doc_path: String,
        code: String,
        exists: bool,
    },
    CodeLinkResolved {
        session_id: String,
        code: String,
        lines: Option<(u32, u32)>,
        target: Option<ResolvedCodeLink>,
    },
}

pub trait FilesHost: opencode_kernel::AppEnv + opencode_kernel::AppFeedback {
    fn files(&self) -> &FilesPane;
    fn files_untracked(&self) -> &FilesPane {
        self.files()
    }
    fn files_mut(&mut self) -> &mut FilesPane;
    fn touch_files(&self) {}

    fn session_directory(&self, sid: &str) -> Option<&str>;
    fn session_physical_directory(&self, sid: &str) -> Option<String> {
        self.session_directory(sid).map(str::to_owned)
    }
    fn session_project_root(&self, sid: &str) -> Option<&str> {
        self.session_directory(sid)
    }
    fn project_title(&self, project_id: &str) -> Option<String> {
        let _ = project_id;
        None
    }
    fn draft_directory(&self) -> &str {
        ""
    }
    fn draft_physical_directory(&self) -> Option<String> {
        let dir = self.draft_directory();
        (!dir.is_empty()).then(|| dir.to_owned())
    }
    fn home_directory(&self) -> std::borrow::Cow<'_, str> {
        "".into()
    }

    fn live_server(&self) -> Option<&Server>;
    fn fixture_root(&self) -> Option<&Value> {
        None
    }

    fn server_label(&self) -> String {
        String::new()
    }
    fn format_wire_error(&self, what: &str, error: &WireError) -> String {
        let server = self.server_label();
        if server.is_empty() {
            format!("{what}: {}", error.kind)
        } else {
            format!("{what} ({server}): {}", error.kind)
        }
    }

    fn read_json(&self, ns: &str, key: &str) -> Option<Value> {
        let _ = (ns, key);
        None
    }
    fn write_json(&self, ns: &str, key: &str, value: &Value) {
        let _ = (ns, key, value);
    }

    fn open_external(&mut self, url: &str, tx: &mut Tx) {
        harness_log::open_url(tx, url);
    }
    fn route_web_link(&mut self, sid: Option<&str>, url: &str, from_file: bool, tx: &mut Tx) {
        let _ = (sid, from_file);
        self.open_external(url, tx);
    }

    fn can_open_in(&self) -> bool {
        false
    }
    fn can_reveal_outside(&self) -> bool {
        self.can_open_in()
    }
    fn open_in_current(&self) -> Option<OpenInCurrent> {
        None
    }
    fn open_in_finder_label(&self) -> &'static str {
        ""
    }
    fn open_in_path(&self, rel: &str) -> Option<String> {
        let _ = rel;
        None
    }
    fn open_in_drag_item(&self, rel: &str) -> Option<DragItem> {
        let _ = rel;
        None
    }
    fn open_in_menu_options(&self, with_current: bool) -> Vec<OpenInMenuOption> {
        let _ = with_current;
        Vec::new()
    }
    fn open_in_pick(&mut self, rel: &str, id: &str, reveal: bool, tx: &mut Tx) {
        let _ = (rel, id, reveal, tx);
    }
    fn open_in_launch_current(&mut self, rel: &str, remember: bool, reveal: bool) {
        let _ = (rel, remember, reveal);
    }
    fn open_in_reveal(&mut self, rel: &str) {
        let _ = rel;
    }
    fn open_in_reveal_abs(&mut self, abs_path: &str) {
        let _ = abs_path;
    }

    fn side_open(&self) -> bool {
        false
    }
    fn is_composer_focused(&self) -> bool {
        false
    }
    fn is_side_focused(&self) -> bool {
        false
    }
    fn active_file_tab(&self) -> Option<(String, Option<String>)> {
        None
    }
    fn files_tree_shown_session(&self) -> Option<String> {
        None
    }
    fn session_open_file_tabs(&self, sid: &str) -> (Vec<String>, Option<String>) {
        let _ = sid;
        (Vec::new(), None)
    }
    fn all_open_file_tabs(&self) -> Vec<(String, String)> {
        Vec::new()
    }
    fn open_side_tab(
        &mut self,
        sid: &str,
        tab_key: &str,
        preview: bool,
        steal_focus: bool,
        remove_open_tab: bool,
        tx: &mut Tx,
    ) {
        let _ = (sid, tab_key, preview, steal_focus, remove_open_tab, tx);
    }
    fn close_side_tab(&mut self, tab_key: &str, tx: &mut Tx) {
        let _ = (tab_key, tx);
    }
    fn set_file_filter(&mut self, query: &str, focus: bool) {
        let _ = (query, focus);
    }
    fn side_quiet_clear(&mut self) {}
    fn handle_panels_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let _ = (ev, tx);
        false
    }

    fn open_context_menu(
        &mut self,
        menu: Menu,
        anchor: PopupAnchor,
        tx: &mut Tx,
        on_pick: MenuPick,
    ) {
        drop((menu, anchor, tx, on_pick));
    }

    fn plugin_open_link(&mut self, href: &str, tx: &mut Tx) -> bool {
        let _ = (href, tx);
        false
    }
    fn plugin_file_viewer(&self, p: &Pal, sid: &str, directory: &str, path: &str) -> Option<El> {
        let _ = (p, sid, directory, path);
        None
    }

    fn opens_as_page(&self, path: &str) -> bool {
        let _ = path;
        false
    }
    fn can_preview_in_browser(&self, sid: &str) -> bool {
        let _ = sid;
        false
    }
    fn open_workspace_preview(&mut self, sid: &str, rel_path: &str, tx: &mut Tx) {
        let _ = (sid, rel_path, tx);
    }
    fn try_open_artifact_link(&mut self, sid: &str, href: &str) -> bool {
        let _ = (sid, href);
        false
    }
    fn open_page_tab(&mut self, sid: &str, url: &str) {
        let _ = (sid, url);
    }

    fn ensure_session_review(&mut self, sid: &str) {
        let _ = sid;
    }
    fn review_file_status(&self, sid: &str, path: &str) -> Option<FileStatus> {
        let _ = (sid, path);
        None
    }

    fn spawn_job(&mut self, job: FilesJob) {
        let _ = job;
    }
}