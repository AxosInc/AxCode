
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use opencode_kit::client::PathAttachment;
use opencode_kit::model::{Attachment, PromptComment, Transcript};
use opencode_servers::tabs::ClosedTab;
use opencode_kit::servers::{ServerKey, TabKey};
use opencode_storage::{FlushReason, Lookup, Storage};
use rune::{TextEdit, Tx};
use serde_json::{Map, Value};
use opencode_runtime::composer_mode::Mode;
use opencode_ui::scroller::Place;

use crate::{ContextFile, OrganizeState, Restore, RestoreRoute, RestoreTab, StorageNotice, places};

pub trait RestoreHost: opencode_kernel::AppEnv {

    fn restore(&self) -> &Restore;
    fn restore_mut(&mut self) -> &mut Restore;

    fn kept_places(&self) -> &places::Kept;
    fn kept_places_mut(&mut self) -> &mut places::Kept;


    fn window_id(&self) -> &str { "" }
    fn stage_active(&self) -> bool { false }
    fn run_background(&self, job: Box<dyn FnOnce() + Send>) {
        if let Err(e) = rune::task::spawn("restore-worker", job) {
            eprintln!("restore worker dropped: {e}");
        }
    }


    fn route(&self) -> RestoreRoute;
    fn set_route(&mut self, route: RestoreRoute);


    fn tabs(&self) -> Vec<RestoreTab> { Vec::new() }
    fn current_tab_uid(&self) -> Option<String> { None }
    fn home_return_tab(&self) -> Option<&str> { None }
    fn set_home_return_tab(&mut self, _uid: Option<String>) {}
    fn routed_child(&self) -> Option<(String, String)> { None }
    fn set_saved_routed_child(&mut self, _session: Option<String>) {}
    fn tab_key_by_uid(&self, uid: &str) -> Option<TabKey> {
        self.tabs().into_iter().find(|t| t.uid == uid).map(|t| t.key())
    }
    fn tab_key_by_id(&self, id: &str) -> Option<TabKey> {
        self.tabs().into_iter().find(|t| t.id == id).map(|t| t.key())
    }
    fn session_tab_ids(&self) -> Vec<String> {
        self.tabs().into_iter().filter(|t| !t.is_draft).map(|t| t.id).collect()
    }

    fn restore_closed_tabs(&mut self, _closed: &[ClosedTab]) {}
    fn hydrate_closed_tabs(&mut self, _closed: &[ClosedTab], _closed_drafts: &Value, _now_ms: i64) -> Vec<String> {
        Vec::new()
    }
    fn closed_tabs_doc(&self) -> Vec<ClosedTab> { Vec::new() }
    fn closed_drafts_json(&self) -> Value { Value::Array(Vec::new()) }
    fn closed_tabs_stamp(&self) -> u64 { 0 }


    fn composer(&self) -> &TextEdit;
    fn composer_mut(&mut self) -> &mut TextEdit;
    fn composer_version(&self) -> u64 { 0 }

    fn composer_mode(&self) -> Mode { Mode::Normal }
    fn park_composer_mode(&mut self, _key: String, _mode: Mode) {}
    fn swap_composer_mode_draft(&mut self, _from: Option<&str>, _to: Option<&str>) {}
    fn parked_composer_modes(&self) -> Vec<(String, Mode)> { Vec::new() }

    fn attach_files(&self) -> &[Attachment] { &[] }
    fn attach_paths(&self) -> &[PathAttachment] { &[] }
    fn attach_context(&self) -> &[ContextFile] { &[] }
    fn push_attach_file(&mut self, _file: Attachment) {}
    fn add_attach_path(&mut self, _path: PathAttachment) {}
    fn take_attach_files(&mut self) -> Vec<Attachment> { Vec::new() }
    fn take_attach_paths(&mut self) -> Vec<PathAttachment> { Vec::new() }
    fn take_attach_context(&mut self) -> Vec<ContextFile> { Vec::new() }
    fn set_attach_files(&mut self, _files: Vec<Attachment>) {}
    fn set_attach_paths(&mut self, _paths: Vec<PathAttachment>) {}
    fn set_attach_context(&mut self, _context: Vec<ContextFile>) {}

    fn quote_any(&self) -> bool { false }
    fn quote_revision(&self) -> u64 { 0 }
    fn quote_comments(&self) -> Vec<&PromptComment> { Vec::new() }
    fn take_quotes(&mut self) -> Vec<PromptComment> { Vec::new() }
    fn push_quote(&mut self, _comment: PromptComment) {}

    fn leave_queue_edits(&mut self) {}
    fn suggest_drop(&mut self) {}


    fn last_project(&self) -> Option<(&ServerKey, &str)> { None }
    fn set_last_project(&mut self, _project: Option<(ServerKey, String)>) {}

    fn sidebar_open(&self) -> bool { false }
    fn set_sidebar_open(&mut self, _open: bool) {}
    fn sidebar_width(&self) -> f32 { 240.0 }
    fn set_sidebar_width(&mut self, _width: f32) {}

    fn organize_collapsed(&self) -> bool { false }
    fn organize_expanded(&self) -> Option<&HashSet<String>> { None }
    fn organize_order(&self) -> Option<&BTreeMap<String, Vec<String>>> { None }
    fn apply_organize(&mut self, _state: OrganizeState) {}

    fn restore_sidebar_view(&mut self, _value: &Value) {}
    fn sidebar_view_json(&self) -> Value { Value::Null }
    fn sidebar_view_stamp(&self) -> u64 { 0 }

    fn restore_sidebar_recent(&mut self, _value: &Value) {}
    fn sidebar_recent_json(&self) -> Value { Value::Null }
    fn sidebar_recent_pins_stamp(&self) -> u64 { 0 }

    fn settings_open(&self) -> bool { false }
    fn settings_page_id(&self) -> &str { "" }
    fn open_restored_settings(&mut self, _tab: &str) {}
    fn reopen_settings_page(&mut self, _tx: &mut Tx) {}


    fn active_server(&self) -> ServerKey { ServerKey::sidecar() }
    fn current_server(&self) -> ServerKey { self.active_server() }
    fn sidecar_launch_waiting(&self) -> bool { false }
    fn is_cold_transcript(&self, _id: &str) -> bool { false }
    fn set_cold_transcript(&mut self, _cold: Option<crate::ColdTranscript>) {}
    fn more_above(&self, _id: &str) -> bool { false }

    fn has_session(&self, _id: &str) -> bool { false }
    fn session_title(&self, _id: &str) -> Option<&str> { None }
    fn session_updated(&self, _id: &str) -> Option<i64> { None }

    fn transcript(&self, _id: &str) -> Option<&Transcript> { None }
    fn has_transcript(&self, id: &str) -> bool { self.transcript(id).is_some() }
    fn insert_transcript(&mut self, _id: String, _transcript: Transcript) {}

    fn restore_expanded(&mut self, _touched: Vec<(String, bool)>) {}
    fn touched_expanded(&self) -> Vec<(String, bool)> { Vec::new() }
    fn restore_places(&mut self, _places: Vec<Place>) {}
    fn reopen_place(&mut self, _id: &str) {}
    fn place_due(&self, _id: &str) -> bool { false }
    fn place_due_row(&self, _id: &str) -> Option<&str> { None }
    fn land_place(&mut self, _id: &str, _tx: &mut Tx) {}
    fn wait_place(&mut self, _id: &str, _now: f64) -> bool { false }
    fn timeline_place(&self, _id: &str) -> Option<(String, f32)> { None }
    fn timeline_places(&self, _sessions: &[&str]) -> Vec<Place> { Vec::new() }

    fn timeline_has_row(&self, _id: &str, _row: &str) -> bool { false }
    fn timeline_row_message(&self, _id: &str, _row: &str) -> Option<usize> { None }
    fn settle_timeline_jump(&mut self, _tx: &mut Tx) {}
    fn read_toward_place(&mut self, _id: &str, _tx: &mut Tx) {}
    fn has_pages_gap(&self, _id: &str) -> bool { false }
    fn on_copy_received(&mut self, _id: &str) {}


    fn restore_side_json(&mut self, _value: &Value) {}
    fn restore_side_rest(&mut self, _value: &Value) {}
    fn side_json_where(&self, _pred: &dyn Fn(&str) -> bool) -> Value { Value::Null }
    fn side_stamp(&self) -> u64 { 0 }

    fn load_persisted_terminals(&mut self, _server: &str) {}
    fn flush_persisted_terminals(&mut self) {}


    fn storage_is_ready(&self) -> bool { false }
    fn storage_json(&self, _namespace: &str, _key: &str) -> Option<Value> { None }
    fn storage_set_json(&mut self, _namespace: &str, _key: &str, _value: &Value) {}
    fn storage_delete(&mut self, _namespace: &str, _key: &str) {}
    fn storage_update_json(&mut self, _namespace: &str, _key: &str, _edit: &mut dyn FnMut(&mut Map<String, Value>)) {}
    fn storage_window_rows(&self, _window_id: &str) -> BTreeMap<String, Arc<str>> { BTreeMap::new() }
    fn storage_doc(&self, _key: &str) -> Lookup { Lookup::Ready(None) }
    fn storage_set_doc(&mut self, _key: &str, _value: Option<String>) {}
    fn storage_doc_keys(&self, _prefix: &str) -> Vec<String> { Vec::new() }
    fn storage_load_docs(&mut self, _keys: &[&str], _done: Box<dyn FnOnce() + Send>) {}
    fn storage_boot_preview(&self, _server: &str, _session: &str) -> Option<(i64, Vec<u8>)> { None }
    fn storage_set_preview(&mut self, _server: &str, _session: &str, _value: Option<(i64, Arc<[u8]>)>) {}
    fn with_storage(&self, _op: Box<dyn FnOnce(&Storage) + Send>) {}
    fn storage_flush(&mut self, _reason: FlushReason, _wait: bool) {}
    fn take_storage_notice(&mut self) -> Option<StorageNotice> { None }


    fn take_skip_restore(&mut self, _session_id: &str) -> bool { false }
    fn note_restoring_session(&mut self, _session_id: &str) {}
    fn set_active_exit_session(&mut self, _session_id: Option<&str>) {}
    fn note_skipped_restore(&mut self, _server: ServerKey, _session_id: String, _title: String) {}

    fn commit_pending_undos(&mut self) {}
    fn before_close(&mut self) {}
    fn after_close(&mut self) {}
    fn notify_quitting(&mut self) {}
    fn after_quit(&mut self) {}

    fn toast_fail(&mut self, _title: &str, _description: &str) {}
    fn toast_succeed(&mut self, _title: &str, _description: &str) {}
}