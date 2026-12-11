
#![forbid(unsafe_code)]

pub mod code_paths;
pub mod content;
pub mod data;
pub mod delimited;
mod frontmatter;
pub mod host;
pub mod html;
pub mod image;
mod label_find;
pub mod link_tip;
pub mod links;
pub mod markdown;
mod mermaid;
pub mod narrow;
pub mod ops;
pub mod path_index;
pub mod poll;
mod table_view;
pub mod trace;
pub mod video;
pub mod view;
pub mod viewer;
pub mod watch;

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use opencode_code_view::CodeDocState;
use rune::time::Instant;
use rune::{Latest, TextEdit, Waker};
use rune_kit::{FileNode, TreeModel};

use data::build_workspace_tree;

pub use code_paths::{
    CodePaths, PathCheck, check_code_paths, open_code_path, open_file_picker, reply_code_links,
};
pub use host::{
    FilesHost, FilesJob, FilesKeyMatch, FilesReply, MenuPick, OpenInCurrent, OpenInMenuOption,
    ResolvedCodeLink,
};
pub use links::{Link, ReplyFileClick, click_reply_link, link_directory, open_link, open_reply_link};
pub use markdown::{
    MdView, PreviewMode, PreviewModeEvent, READ_ICON, READ_W, WRAP_STORAGE_KEY, WRAP_STORAGE_NS,
    WrapPrefs, file_find_step, scroll_to_heading, set_file_wrap, sync_rendered_find,
    toggle_rendered,
};
pub use ops::{
    apply_reply, ensure_file_loaded, ensure_workspace_files, execute_job, filtered_files,
    filtered_sidebar_files, on_tree_shown, open_workspace_file, open_workspace_file_at,
    open_workspace_file_for_session, open_workspace_file_source, open_workspace_file_viewer,
    prepare_preview_reload, read_file, refresh_workspace_tree, relist_workspace_dir,
    request_file_search, request_sidebar_file_search, retry_workspace_files, start_read,
    submit_files_filter, toggle_workspace_dir,
};
pub use poll::{key_files, poll_files, poll_reply_links};

pub struct SessionFiles {
    pub docs: HashMap<String, CodeDocState>,
    pub known_files: BTreeSet<String>,
    pub(crate) paths: path_index::LivePaths,
    pub known_dirs: BTreeSet<String>,
    pub expanded_dirs: BTreeSet<String>,
    pub listed_dirs: BTreeSet<String>,
    pub tree: TreeModel<FileNode<bool>>,
    pub recent: Vec<String>,
    pub highlighted_filter_path: Option<String>,
    pub search: Search,
    pub pending_jump: HashMap<String, (u32, u32)>,
    pub link_opens: HashMap<String, LinkOpen>,
    pub md: HashMap<String, markdown::MdView>,
    pub(crate) tables: HashMap<String, std::sync::Arc<delimited::Table>>,
    pub(crate) table_find: label_find::TableFind,
    pub(crate) html: HashMap<String, std::sync::Arc<html::Page>>,
    pub(crate) html_find: label_find::LabelFind<std::sync::Arc<html::Page>>,
    pub(crate) diagram_find: label_find::DiagramFind,
    pub(crate) diagram: mermaid::Stage,
    pub code_paths: HashMap<String, code_paths::CodePaths>,
    pub images: HashMap<String, image::FileImage>,
    pub videos: HashMap<String, video::FileVideo>,
    pub tree_load: TreeLoad,
    pub tree_refresh: TreeRefresh,
    pub tree_rev: u64,
    pub narrow: narrow::NarrowFiles,
}

const ROOT_RETRY_MAX_AUTO: u8 = 3;

const ROOT_RETRY_BASE: Duration = Duration::from_secs(1);

pub(crate) const TREE_REFRESH_THROTTLE: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TreeLoad {
    #[default]
    Idle,
    Loading { attempt: u8 },
    RetryWait { attempt: u8, retry_at: Instant },
    Failed,
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeLoadEvent {
    RequestLive(Instant),
    RetryNow,
    Poll(Instant),
    Loaded,
    Failed(Instant),
    ResetFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeLoadEffect {
    None,
    FetchRoot,
    WakeAfter(Duration),
}

impl TreeLoad {
    pub fn is_idle(self) -> bool {
        matches!(self, Self::Idle)
    }

    pub fn is_ready(self) -> bool {
        matches!(self, Self::Ready)
    }

    pub fn can_request_live(self, now: Instant) -> bool {
        match self {
            Self::Idle => true,
            Self::RetryWait { retry_at, .. } => now >= retry_at,
            Self::Loading { .. } | Self::Failed | Self::Ready => false,
        }
    }

    pub fn step(&mut self, event: TreeLoadEvent) -> TreeLoadEffect {
        match (*self, event) {
            (Self::Idle, TreeLoadEvent::RequestLive(_)) => {
                *self = Self::Loading { attempt: 0 };
                TreeLoadEffect::FetchRoot
            }
            (Self::RetryWait { attempt, retry_at }, TreeLoadEvent::RequestLive(now)) if now >= retry_at => {
                *self = Self::Loading { attempt };
                TreeLoadEffect::FetchRoot
            }
            (Self::Idle | Self::RetryWait { .. } | Self::Failed, TreeLoadEvent::RetryNow) => {
                *self = Self::Loading { attempt: 0 };
                TreeLoadEffect::FetchRoot
            }
            (Self::RetryWait { retry_at, .. }, TreeLoadEvent::Poll(now)) if now < retry_at => {
                TreeLoadEffect::WakeAfter(retry_at - now)
            }
            (Self::RetryWait { attempt, .. }, TreeLoadEvent::Poll(_)) => {
                *self = Self::Loading { attempt };
                TreeLoadEffect::FetchRoot
            }
            (Self::Loading { attempt }, TreeLoadEvent::Failed(now)) => {
                let next = attempt.saturating_add(1);
                if next <= ROOT_RETRY_MAX_AUTO {
                    let shift = u32::from(attempt).min(4);
                    let delay = ROOT_RETRY_BASE.saturating_mul(1u32 << shift);
                    *self = Self::RetryWait { attempt: next, retry_at: now + delay };
                    TreeLoadEffect::WakeAfter(delay)
                } else {
                    *self = Self::Failed;
                    TreeLoadEffect::None
                }
            }
            (Self::RetryWait { .. } | Self::Failed, TreeLoadEvent::ResetFailed) => {
                *self = Self::Idle;
                TreeLoadEffect::None
            }
            (_, TreeLoadEvent::Loaded) => {
                *self = Self::Ready;
                TreeLoadEffect::None
            }
            _ => TreeLoadEffect::None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TreeRefresh {
    #[default]
    Idle,
    Running { started: Instant },
    RunningStale { started: Instant },
    Cooldown { until: Instant },
    Scheduled { due: Instant },
    Stale,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeRefreshEvent {
    Request(Instant),
    Force(Instant),
    MarkStale,
    Finished(Instant),
    Poll(Instant),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeRefreshEffect {
    None,
    Run,
    WakeAfter(Duration),
}

impl TreeRefresh {
    pub fn step(&mut self, event: TreeRefreshEvent) -> TreeRefreshEffect {
        match (*self, event) {
            (Self::Idle | Self::Stale, TreeRefreshEvent::Request(now)) => {
                *self = Self::Running { started: now };
                TreeRefreshEffect::Run
            }
            (Self::Cooldown { until }, TreeRefreshEvent::Request(now)) if now >= until => {
                *self = Self::Running { started: now };
                TreeRefreshEffect::Run
            }
            (Self::Cooldown { until }, TreeRefreshEvent::Request(now)) => {
                *self = Self::Scheduled { due: until };
                TreeRefreshEffect::WakeAfter(until - now)
            }
            (Self::Scheduled { due }, TreeRefreshEvent::Request(now)) if now >= due => {
                *self = Self::Running { started: now };
                TreeRefreshEffect::Run
            }
            (Self::Running { started }, TreeRefreshEvent::Request(_) | TreeRefreshEvent::Force(_) | TreeRefreshEvent::MarkStale) => {
                *self = Self::RunningStale { started };
                TreeRefreshEffect::None
            }
            (Self::Idle | Self::Cooldown { .. } | Self::Scheduled { .. } | Self::Stale, TreeRefreshEvent::Force(now)) => {
                *self = Self::Running { started: now };
                TreeRefreshEffect::Run
            }
            (Self::Idle | Self::Cooldown { .. } | Self::Scheduled { .. } | Self::Stale, TreeRefreshEvent::MarkStale) => {
                *self = Self::Stale;
                TreeRefreshEffect::None
            }
            (Self::Running { .. }, TreeRefreshEvent::Finished(now)) => {
                *self = Self::Cooldown { until: now + TREE_REFRESH_THROTTLE };
                TreeRefreshEffect::None
            }
            (Self::RunningStale { .. }, TreeRefreshEvent::Finished(now)) => {
                *self = Self::Scheduled { due: now + TREE_REFRESH_THROTTLE };
                TreeRefreshEffect::WakeAfter(TREE_REFRESH_THROTTLE)
            }
            (Self::Scheduled { due }, TreeRefreshEvent::Poll(now)) if now < due => {
                TreeRefreshEffect::WakeAfter(due - now)
            }
            (Self::Scheduled { .. }, TreeRefreshEvent::Poll(now)) => {
                *self = Self::Running { started: now };
                TreeRefreshEffect::Run
            }
            (Self::Cooldown { until }, TreeRefreshEvent::Poll(now)) if now >= until => {
                *self = Self::Idle;
                TreeRefreshEffect::None
            }
            _ => TreeRefreshEffect::None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Search {
    #[default]
    Idle,
    Searching { query: String, previous: Vec<String> },
    Ready { query: String, files: Vec<String> },
}

impl Search {
    pub fn asked(&self) -> Option<&str> {
        match self {
            Search::Idle => None,
            Search::Searching { query, .. } | Search::Ready { query, .. } => Some(query),
        }
    }

    pub fn found(&self) -> &[String] {
        match self {
            Search::Idle => &[],
            Search::Searching { previous, .. } => previous,
            Search::Ready { files, .. } => files,
        }
    }

    pub(crate) fn ask(&mut self, query: &str) -> bool {
        if self.asked() == Some(query) {
            return false;
        }
        let previous = std::mem::take(self).found().to_vec();
        *self = Search::Searching { query: query.to_owned(), previous };
        true
    }

    pub(crate) fn answered(&mut self, query: &str, files: Vec<String>) -> bool {
        if !matches!(self, Search::Searching { query: q, .. } if q == query) {
            return false;
        }
        *self = Search::Ready { query: query.to_owned(), files };
        true
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkOpen {
    pub lines: Option<(u32, u32)>,
    pub heading: Option<String>,
}

impl Default for SessionFiles {
    fn default() -> Self {
        Self {
            docs: HashMap::new(),
            known_files: BTreeSet::new(),
            paths: Default::default(),
            known_dirs: BTreeSet::new(),
            expanded_dirs: BTreeSet::new(),
            listed_dirs: BTreeSet::new(),
            tree: TreeModel::new().key("files-tree"),
            recent: Vec::new(),
            highlighted_filter_path: None,
            search: Search::Idle,
            pending_jump: HashMap::new(),
            link_opens: HashMap::new(),
            md: HashMap::new(),
            tables: HashMap::new(),
            table_find: Default::default(),
            html: HashMap::new(),
            html_find: Default::default(),
            diagram_find: Default::default(),
            diagram: Default::default(),
            code_paths: HashMap::new(),
            images: HashMap::new(),
            videos: HashMap::new(),
            tree_load: TreeLoad::Idle,
            tree_refresh: TreeRefresh::Idle,
            tree_rev: 0,
            narrow: narrow::NarrowFiles::default(),
        }
    }
}

impl SessionFiles {
    pub fn invalidate_document(&mut self, path: &str) {
        self.close_preview(path);
        self.docs.remove(path);
        if let Some(previous) = self.tables.remove(path) {
            self.table_find.forget(&previous);
        }
        if let Some(previous) = self.html.remove(path) {
            self.html_find.forget(&previous);
        }
        self.md.remove(path);
    }

    pub(crate) fn shown_table(&self, path: &str) -> Option<&std::sync::Arc<delimited::Table>> {
        if self.md.get(path).is_some_and(|v| v.mode.is_forced_source()) {
            return None;
        }
        self.tables.get(path).filter(|_| {
            self.docs
                .get(path)
                .is_some_and(|d| d.content().is_text())
        })
    }

    pub fn file_matches(&self, path: &str, doc: &CodeDocState) -> (usize, usize) {
        if let Some(page) = self.shown_html(path) {
            self.html_find.count(page)
        } else if let Some(table) = self.shown_table(path) {
            self.table_find.count(table)
        } else if let Some(drawing) = self.shown_diagram(path) {
            self.diagram_find.count(&drawing)
        } else if markdown::shows_rendered(self, path) {
            self.md.get(path).map_or((0, 0), |v| (v.active, v.matches.len()))
        } else {
            (doc.active_match_index(), doc.match_count())
        }
    }

    pub fn close_preview(&mut self, path: &str) {
        if let Some(doc) = self.docs.get(path)
            && let Some(drawing) = self.diagram.current(doc)
        {
            self.diagram_find.forget(&drawing);
            self.diagram.clear(doc);
        }
        if let Some(table) = self.tables.get(path) {
            self.table_find.forget(table);
        }
        if let Some(page) = self.html.get(path) {
            self.html_find.forget(page);
        }
        self.md.remove(path);
        if let Some(doc) = self.docs.get_mut(path) {
            doc.set_find_open(false);
        }
    }

    pub fn close_file(&mut self, path: &str) {
        self.close_preview(path);
        self.tables.remove(path);
        self.html.remove(path);
        self.images.remove(path);
        self.videos.remove(path);
        self.docs.remove(path);
    }

    pub(crate) fn shown_diagram(&self, path: &str) -> Option<std::rc::Rc<mermaid::Diagram>> {
        if self.md.get(path).is_some_and(|v| v.mode.is_forced_source()) {
            return None;
        }
        self.diagram.current(self.docs.get(path)?)
    }

    pub(crate) fn shown_html(&self, path: &str) -> Option<&std::sync::Arc<html::Page>> {
        if !markdown::shows_rendered(self, path) {
            return None;
        }
        self.html.get(path)
    }

    pub(crate) fn previewable(&self, path: &str) -> bool {
        self.docs.get(path).is_some_and(|d| {
            d.content().is_text()
                && (markdown::is_markdown(path)
                    || image::is_svg(path)
                    || self.html.contains_key(path)
                    || self.tables.contains_key(path)
                    || self.diagram.current(d).is_some())
        })
    }

    pub fn local_files(&self, q: &str, limit: usize) -> Vec<String> {
        self.paths.query(q, limit)
    }

    pub fn reindex(&mut self, waker: Option<&Waker>) {
        if let Some(w) = waker {
            self.paths.set_waker(w.clone());
        }
        self.paths.changed(self.known_files.iter().cloned().collect());
    }

    pub fn rebuild_tree(&mut self) {
        let selected: Vec<String> = self.tree.selected().map(str::to_owned).collect();
        self.tree = build_workspace_tree(&self.known_files, &self.known_dirs, &self.expanded_dirs);
        let mut first = true;
        for id in selected {
            if self.tree.contains(&id) {
                if first {
                    self.tree.select(&id);
                    first = false;
                } else {
                    self.tree.set_selected(&id, true);
                }
            }
        }
        self.tree_rev = self.tree_rev.wrapping_add(1);
    }

    pub fn push_recent(&mut self, path: &str) {
        self.recent.retain(|p| p != path);
        self.recent.push(path.to_owned());
        if self.recent.len() > 30 {
            self.recent.remove(0);
        }
    }
}

pub(crate) type DirEntries = Vec<(String, bool)>;

pub(crate) struct DirBatch {
    pub session_id: String,
    pub is_refresh: bool,
    pub results: Vec<(String, Option<DirEntries>)>,
}

pub struct FilesPane {
    pub(crate) replies: code_paths::Replies,
    pub(crate) spoken_match: Option<(String, String, usize, usize)>,
    pub sessions: HashMap<String, SessionFiles>,
    pub empty_doc: CodeDocState,
    pub filter: TextEdit,
    pub wrap: markdown::WrapPrefs,
    pub reads: content::Reads,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) auth_videos: video::AuthVideoDownloads,
    pub watches: watch::Watches,
    pub(crate) shown: Option<(String, String)>,
    pub(crate) shown_session: Option<String>,
    pub(crate) shown_tree: Option<String>,
    pub(crate) dir_results: (
        std::sync::mpsc::Sender<DirBatch>,
        std::sync::mpsc::Receiver<DirBatch>,
    ),
    pub(crate) find_fetch: Latest<(String, String, Vec<String>)>,
    images: Option<rune::ImageCache>,
    pub(crate) waker: Option<Waker>,
    pub spare_zoom: rune_kit::StageZoom,
    pub stage_size: std::rc::Rc<std::cell::Cell<[f32; 2]>>,
}

impl Default for FilesPane {
    fn default() -> Self {
        Self {
            sessions: HashMap::new(),
            replies: Default::default(),
            spoken_match: None,
            empty_doc: CodeDocState::default(),
            filter: TextEdit::new(""),
            wrap: markdown::WrapPrefs::default(),
            reads: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            auth_videos: Default::default(),
            watches: Default::default(),
            shown: None,
            shown_session: None,
            shown_tree: None,
            dir_results: std::sync::mpsc::channel(),
            find_fetch: Latest::default().debounce(Duration::from_millis(100)),
            images: None,
            waker: None,
            spare_zoom: rune_kit::StageZoom::default(),
            stage_size: Default::default(),
        }
    }
}

impl FilesPane {
    pub fn reply_version(&self, sid: &str) -> u64 {
        self.replies.version(sid)
    }

    pub fn retain_reply_links(&self, keep: impl Fn(&str) -> bool) {
        self.replies.retain(keep);
    }

    pub fn video_loading(&self, sid: &str, path: &str) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.auth_videos.is_loading(sid, path)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (sid, path);
            false
        }
    }

    pub(crate) fn video_auth_failed(&self, sid: &str, path: &str) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.auth_videos.has_failed(sid, path)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (sid, path);
            false
        }
    }

    pub fn forget_video_auth(&mut self, sid: &str, path: &str) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.auth_videos.clear(sid, path);
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (sid, path);
        }
    }

    pub(crate) fn forget_video_auth_session(&mut self, sid: &str) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.auth_videos.forget_session(sid);
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = sid;
        }
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.reads.set_waker(waker.clone());
        self.find_fetch.set_waker(waker.clone());
        self.waker = Some(waker);
    }

    pub(crate) fn picture(&mut self, bytes: Vec<u8>, svg: bool) -> image::FileImage {
        let waker = self.waker.clone().unwrap_or_else(|| std::sync::Arc::new(|| {}));
        image::FileImage::new(self.images.get_or_insert_with(|| rune::ImageCache::new(waker)), bytes, svg)
    }
}