
#![forbid(unsafe_code)]

pub mod chrome;
mod engine;
mod focus;
mod folders;
pub mod mobile;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use opencode_code_view::data::review::{FetchedDiffs, FetchedVcs, ReviewFileMeta, build_change_tree, collapsed_folders};
use opencode_code_view::{DiffDocState, ExpandMode};
use opencode_kit::client::Server;
use opencode_kit::wire_error::WireError;
use rune::time::Instant;
use rune::{Latest, Tx, Waker};
use rune_kit::diff::{DiffMode, FileDiff};
use rune_kit::{FileNode, TreeModel};
use serde_json::Value;

pub use engine::{
    apply_reply, ensure_session, execute_job, note_branch_updated, note_event, open_for_session, poll,
    prefetch_vcs, refresh, refresh_on_open, request_file_text, set_diff_mode, set_expand_mode, set_mode,
    set_session_mode, show, sync_narrow_wrap,
};
pub use focus::{Anchor, Located, focus_change, locate};
pub use folders::{expand_folder, toggle_folder};
pub use opencode_code_view::data::review as data;
pub use opencode_code_view::data::review::ChangeMode;

pub const REVIEW_KEY: &str = "review:changes";

#[derive(Debug)]
pub enum Load {
    Loading { focus: Option<(String, Option<Anchor>)> },
    Ready { mode: ChangeMode, revision: u64 },
    NoVcs { mode: ChangeMode, revision: u64 },
    Failed { mode: ChangeMode, revision: u64, why: String, offline: bool },
}

impl Load {
    pub fn ready(&self) -> bool {
        matches!(self, Load::Ready { .. } | Load::NoVcs { .. })
    }

    pub fn failed(&self) -> Option<&str> {
        match self {
            Load::Failed { why, .. } => Some(why),
            _ => None,
        }
    }

    pub fn offline(&self) -> bool {
        matches!(self, Load::Failed { offline: true, .. })
    }

    pub fn no_git(&self) -> bool {
        matches!(self, Load::NoVcs { .. })
    }

    pub fn loaded_revision(&self) -> Option<(ChangeMode, u64)> {
        match *self {
            Load::Loading { .. } => None,
            Load::Ready { mode, revision } | Load::NoVcs { mode, revision } | Load::Failed { mode, revision, .. } => Some((mode, revision)),
        }
    }

    pub(crate) fn landed(&mut self, mode: ChangeMode, revision: u64, no_git: bool) -> Option<(String, Option<Anchor>)> {
        let next = if no_git { Load::NoVcs { mode, revision } } else { Load::Ready { mode, revision } };
        match std::mem::replace(self, next) {
            Load::Loading { focus } => focus,
            Load::Ready { .. } | Load::NoVcs { .. } | Load::Failed { .. } => None,
        }
    }

    pub(crate) fn failed_with(&mut self, mode: ChangeMode, revision: u64, why: String, offline: bool) {
        *self = Load::Failed { mode, revision, why, offline };
    }

    pub(crate) fn restart(&mut self) {
        *self = Load::Loading { focus: None };
    }
}

pub struct SessionReview {
    pub mode: ChangeMode,
    pub diffs: DiffDocState,
    pub meta: Vec<ReviewFileMeta>,
    pub root_count: usize,
    pub(crate) generation: u64,
    pub(crate) folders: HashMap<String, folders::Listing>,
    pub listed: Vec<String>,
    pub tree: TreeModel<FileNode<ReviewFileMeta>>,
    pub active_path: Option<String>,
    pub highlighted_filter_path: Option<String>,
    pub load: Load,
    pub(crate) pending_focus: Option<(String, Option<Anchor>)>,
    pub branch_current: Option<String>,
    pub branch_default: Option<String>,
    pub narrow: mobile::NarrowReview,
    pub stamp: u64,
}

impl Default for SessionReview {
    fn default() -> Self {
        Self {
            mode: ChangeMode::Git,
            diffs: DiffDocState::default(),
            meta: Vec::new(),
            root_count: 0,
            generation: 0,
            folders: HashMap::new(),
            listed: Vec::new(),
            tree: TreeModel::new().key("review-tree"),
            active_path: None,
            highlighted_filter_path: None,
            load: Load::Loading { focus: None },
            pending_focus: None,
            branch_current: None,
            branch_default: None,
            narrow: mobile::NarrowReview::default(),
            stamp: 0,
        }
    }
}

impl SessionReview {
    pub fn available_modes(&self) -> Vec<ChangeMode> {
        let mut out = vec![ChangeMode::Git];
        if let (Some(cur), Some(def)) = (&self.branch_current, &self.branch_default)
            && !cur.is_empty()
            && !def.is_empty()
            && cur != def
        {
            out.push(ChangeMode::Branch);
        }
        out.push(ChangeMode::Turn);
        out
    }

    pub fn totals(&self) -> (u32, u32) {
        self.meta.iter().fold((0, 0), |(a, d), m| (a + m.additions, d + m.deletions))
    }

    pub fn show(&mut self, path: &str) {
        if self.active_path.as_deref() != Some(path) || self.diffs.only().is_none() {
            self.active_path = Some(path.to_owned());
            self.diffs.show_only(self.diffs.file_index(path));
            self.tree.select(path);
            self.stamp += 1;
        }
    }

    pub(crate) fn clear_for_mode_switch(&mut self) {
        self.meta.clear();
        self.listed.clear();
        self.folders.clear();
        self.tree = TreeModel::new().key("review-tree");
        self.diffs = DiffDocState::default();
        self.narrow = mobile::NarrowReview::default();
        self.root_count = 0;
        self.active_path = None;
        self.highlighted_filter_path = None;
        self.pending_focus = None;
        self.load.restart();
        self.stamp += 1;
    }

    pub(crate) fn hydrate_from_cache(
        &mut self,
        cached: &CachedReview,
        vcs: Option<&CachedVcs>,
        diff_mode: DiffMode,
        expand_mode: ExpandMode,
        wrap: bool,
    ) {
        self.branch_current = vcs
            .and_then(|v| v.branch_current.clone())
            .or_else(|| cached.branch_current.clone());
        self.branch_default = vcs
            .and_then(|v| v.branch_default.clone())
            .or_else(|| cached.branch_default.clone());
        self.root_count = cached.count;
        self.folders = cached.folders.iter().map(|p| (p.clone(), folders::Listing::default())).collect();
        self.land(cached.files.clone(), cached.meta.clone(), cached.listed.clone(), diff_mode, expand_mode, wrap);
        let no_git = vcs.map_or(cached.no_git, |v| v.lacks_provider && cached.count == 0);
        let _ = self.load.landed(self.mode, 0, no_git);
    }

    pub(crate) fn land(
        &mut self,
        files: Vec<FileDiff>,
        meta: Vec<ReviewFileMeta>,
        listed: Vec<String>,
        diff_mode: DiffMode,
        expand_mode: ExpandMode,
        wrap: bool,
    ) {
        let prev = self.active_path.take();
        self.meta = meta;
        self.tree = build_change_tree(&self.meta, &collapsed_folders(&self.tree));
        self.add_folder_nodes();
        self.diffs.set_mode(diff_mode);
        self.diffs.set_files(files);
        self.narrow.refresh(self.diffs.files());
        self.narrow.set_wrap(wrap);
        self.diffs.set_expand_mode(expand_mode);
        self.listed = listed;
        let next = prev
            .filter(|p| self.tree.get(p).is_some_and(|n| !n.dir))
            .or_else(|| self.listed.first().cloned());
        self.diffs.show_only(None);
        match next {
            Some(path) => self.show(&path),
            None => self.stamp += 1,
        }
        self.stamp += 1;
    }
}

const FILESYSTEM_DEBOUNCE: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Refresh {
    #[default]
    Idle,
    Due,
    Waiting(Instant),
}

pub enum RefreshEvent {
    Debounced(Instant),
    Immediate,
    Poll(Instant),
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshEffect {
    None,
    WakeNow,
    WakeAfter(Duration),
    Run,
}

impl Refresh {
    pub fn step(&mut self, event: RefreshEvent) -> RefreshEffect {
        match event {
            RefreshEvent::Clear => {
                *self = Self::Idle;
                RefreshEffect::None
            }
            RefreshEvent::Immediate => {
                *self = Self::Due;
                RefreshEffect::WakeNow
            }
            RefreshEvent::Debounced(now) => {
                let was_idle = matches!(self, Self::Idle);
                if !matches!(self, Self::Due) {
                    *self = Self::Waiting(now + FILESYSTEM_DEBOUNCE);
                }
                if was_idle { RefreshEffect::WakeNow } else { RefreshEffect::None }
            }
            RefreshEvent::Poll(now) => match *self {
                Self::Idle => RefreshEffect::None,
                Self::Due => {
                    *self = Self::Idle;
                    RefreshEffect::Run
                }
                Self::Waiting(due) if now < due => RefreshEffect::WakeAfter(due - now),
                Self::Waiting(_) => {
                    *self = Self::Idle;
                    RefreshEffect::Run
                }
            },
        }
    }
}

pub fn dir_key(dir: &str) -> String {
    let trimmed = opencode_kit::path::trim(dir);
    if opencode_kit::path::windows(trimmed) {
        trimmed.replace('\\', "/").to_ascii_lowercase()
    } else {
        trimmed.replace('\\', "/")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CachedVcs {
    pub branch_current: Option<String>,
    pub branch_default: Option<String>,
    pub lacks_provider: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ReviewCacheKey {
    Vcs { server_base: String, directory: String, mode: ChangeMode },
    Turn { server_base: String, session_id: String },
}

impl ReviewCacheKey {
    pub fn for_target(server_base: &str, directory: &str, session_id: &str, mode: ChangeMode) -> Self {
        match mode {
            ChangeMode::Turn => Self::Turn { server_base: server_base.to_owned(), session_id: session_id.to_owned() },
            ChangeMode::Git | ChangeMode::Branch => Self::Vcs {
                server_base: server_base.to_owned(),
                directory: dir_key(directory),
                mode,
            },
        }
    }
}

#[derive(Clone)]
pub struct CachedReview {
    pub files: Vec<FileDiff>,
    pub meta: Vec<ReviewFileMeta>,
    pub listed: Vec<String>,
    pub folders: Vec<String>,
    pub count: usize,
    pub no_git: bool,
    pub branch_current: Option<String>,
    pub branch_default: Option<String>,
    pub seq: u64,
}

const REVIEW_CACHE_CAP: usize = 8;

pub struct ReviewPane {
    pub sessions: HashMap<String, SessionReview>,
    pub empty_diffs: DiffDocState,
    pub diff_mode: DiffMode,
    pub expand_mode: ExpandMode,
    pub refresh: Refresh,
    pub revision: u64,
    pub(crate) diff_fetch: Latest<FetchedDiffs>,
    pub(crate) vcs_fetch: Latest<(String, String, Option<FetchedVcs>)>,
    pub(crate) file_fetch: Latest<(String, String, Option<String>)>,
    pub(crate) asked: Option<(String, ChangeMode, u64)>,
    pub(crate) waiting: HashSet<String>,
    pub(crate) vcs_asked: Option<(String, String)>,
    pub(crate) vcs_cache: HashMap<(String, String), CachedVcs>,
    pub(crate) cache: HashMap<ReviewCacheKey, CachedReview>,
    pub(crate) cache_seq: u64,
}

impl Default for ReviewPane {
    fn default() -> Self {
        Self {
            sessions: HashMap::new(),
            empty_diffs: DiffDocState::default(),
            diff_mode: DiffMode::Split,
            expand_mode: ExpandMode::Collapse,
            refresh: Refresh::Idle,
            revision: 1,
            diff_fetch: Latest::default(),
            vcs_fetch: Latest::default(),
            file_fetch: Latest::default(),
            asked: None,
            waiting: HashSet::new(),
            vcs_asked: None,
            vcs_cache: HashMap::new(),
            cache: HashMap::new(),
            cache_seq: 0,
        }
    }
}

impl ReviewPane {
    pub fn has_read(&self, sid: &str, mode: ChangeMode) -> bool {
        self.sessions.get(sid).is_some_and(|sr| {
            sr.mode == mode && (sr.load.loaded_revision() == Some((mode, self.revision)) || self.waiting.contains(sid))
        }) || self.asked.as_ref().is_some_and(|(id, m, rev)| id == sid && *m == mode && *rev == self.revision)
    }

    pub fn wait_for_listing(&mut self, sid: &str) {
        self.waiting.insert(sid.to_owned());
    }

    pub fn waits(&self, sid: &str) -> bool {
        self.waiting.contains(sid)
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.diff_fetch.set_waker(waker.clone());
        self.vcs_fetch.set_waker(waker.clone());
        self.file_fetch.set_waker(waker);
    }

    pub(crate) fn store_cache(&mut self, key: ReviewCacheKey, mut entry: CachedReview) {
        self.cache_seq += 1;
        entry.seq = self.cache_seq;
        self.cache.insert(key, entry);
        while self.cache.len() > REVIEW_CACHE_CAP {
            if let Some(oldest) = self.cache.iter().min_by_key(|(_, v)| v.seq).map(|(k, _)| k.clone()) {
                self.cache.remove(&oldest);
            } else {
                break;
            }
        }
    }

    pub fn prune_cache(&mut self, keep_sessions: &HashSet<&str>, keep_dirs: &HashSet<String>) {
        self.cache.retain(|k, _| match k {
            ReviewCacheKey::Turn { session_id, .. } => keep_sessions.contains(session_id.as_str()),
            ReviewCacheKey::Vcs { directory, .. } => keep_dirs.contains(directory),
        });
        self.vcs_cache.retain(|(_, dir), _| keep_dirs.contains(dir));
        self.waiting.retain(|sid| self.sessions.contains_key(sid));
    }
}

#[derive(Clone, Debug)]
pub enum ReviewJob {
    ReadFolder {
        session_id: String,
        path: String,
        mode: ChangeMode,
        generation: u64,
        url: String,
    },
}

#[derive(Debug)]
pub enum ReviewReply {
    FolderLoaded {
        session_id: String,
        path: String,
        mode: ChangeMode,
        generation: u64,
        result: Result<Value, String>,
    },
}

pub trait ReviewHost: opencode_kernel::AppEnv {
    fn review(&self) -> &ReviewPane;
    fn review_mut(&mut self) -> &mut ReviewPane;

    fn session_directory(&self, sid: &str) -> Option<&str>;
    fn session_project_root(&self, sid: &str) -> Option<String> {
        self.session_directory(sid).map(str::to_owned)
    }

    fn live_server(&self) -> Option<&Server>;
    fn fixture_root(&self) -> Option<&Value> {
        None
    }

    fn saved_mode(&self, sid: &str) -> Option<ChangeMode> {
        let _ = sid;
        None
    }

    fn review_shown(&self) -> bool;
    fn should_refresh_on_poll(&self) -> bool {
        self.review_shown()
    }

    fn wrap_lines(&self) -> bool {
        true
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

    fn show_review_tab(&mut self, sid: &str, focus_panel: bool, tx: &mut Tx) {
        let _ = (sid, focus_panel, tx);
    }

    fn open_file_in_files_panel(&mut self, sid: &str, path: &str, tx: &mut Tx) {
        let _ = (sid, path, tx);
    }

    fn spawn_job(&mut self, job: ReviewJob) {
        let _ = job;
    }

    fn trace_review_asked(&self, sid: &str, revision: u64) {
        let _ = (sid, revision);
    }

    fn trace_review_landed(&self, sid: &str, revision: u64, swap: Instant, files: usize) {
        let _ = (sid, revision, swap, files);
    }

    fn on_review_changed(&mut self, sid: &str) {
        let _ = sid;
    }
}