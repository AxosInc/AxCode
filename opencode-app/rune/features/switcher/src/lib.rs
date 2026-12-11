
#![forbid(unsafe_code)]

mod band;
mod entries;
mod order;
pub mod poll;
pub mod project;
mod quick_open;
mod search;
pub mod search_index;
pub mod servers;
mod session_index;
pub mod shown;
pub mod view;

use std::cell::RefCell;

use opencode_kit::client::Server;
use opencode_kit::model::{Project, SessionInfo};
use opencode_kit::servers::ServerKey;
use opencode_search::file_rank::parse_path_and_line;
use opencode_search::fulltext::{Kind as FullTextKind, Snippet};
use opencode_search::query::{Highlight, HighlightEvent};
use opencode_ui::keymap::Bind;
use rune::machine::Seq;
use rune::{Chord, Direction, El, Key, KeyEvent, Latest, Phase, PointerEvent, TextEdit, Tx, Waker};
use opencode_ui::palette::Pal;

pub use entries::{
    Action, COMMAND_SEARCH_ID, COMMON, COMMON_VIEW, Entry, HOME_COMMON, MATCHES, Move, RECENT, RECENT_SESSIONS, active, entries, matches, merged_roots, merged_roots_for, move_for, project_label,
    rank, target,
};
pub use poll::{fetch_live_find, poll};
pub use project::{ProjectSwitcher, ProjectSwitcherHost};
pub use quick_open::{RECENT_PROJECTS, open_quick_open};
pub use search_index::{
    Scope, SessionSearch, find_sessions, is_building as session_search_building, poll as poll_session_search, rest as rest_session_search, search_session,
};
pub use servers::RemoteSeed;
pub use session_index::parse_session_id;
pub use view::{dialog, highlighted, relative_time, snippet_line, snippet_line_parts, view};

pub const OVERLAY_ID: &str = "dialog.switcher";
pub const PROJECT_OVERLAY_ID: &str = "dialog.project_switcher";

pub const RESTORE_TIMEOUT: f64 = 15.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SwitcherMode {
    #[default]
    All,
    Sessions,
    Commands,
    Archived,
    QuickOpen,
}

#[derive(Clone, Debug)]
pub struct PaletteCommand {
    pub id: &'static str,
    pub title: String,
    pub description: String,
    pub hint: Option<Bind>,
    pub chord: Option<Chord>,
    pub featured: bool,
}

#[derive(Clone, Debug)]
pub struct PaletteSetting {
    pub id: String,
    pub title: String,
    pub where_: String,
}

#[derive(Clone, Debug)]
pub struct FullTextRow {
    pub session: String,
    pub kind: FullTextKind,
    pub message: Option<String>,
    pub snippet: Snippet,
    pub more: usize,
    pub fallback: Option<SessionInfo>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SessionMarks {
    pub attention: bool,
    pub busy: bool,
    pub unread: bool,
}

pub trait SwitcherHost: opencode_kernel::AppEnv + opencode_kernel::AppFeedback + opencode_kernel::AppOverlays {
    fn switcher(&self) -> &Switcher;
    fn switcher_mut(&mut self) -> &mut Switcher;
    fn session_search(&self) -> &SessionSearch;
    fn session_search_mut(&mut self) -> &mut SessionSearch;

    fn sessions(&self) -> &[SessionInfo];
    fn session(&self, id: &str) -> Option<&SessionInfo>;
    fn session_active_ms(&self, session: &SessionInfo) -> i64 {
        session.active_ms()
    }
    fn push_session(&mut self, session: SessionInfo);
    fn project(&self, id: &str) -> Option<&Project>;
    fn project_for_session(&self, session: &SessionInfo) -> Option<&Project>;
    fn listed_projects(&self) -> (Vec<&Project>, Vec<&Project>) {
        (Vec::new(), Vec::new())
    }
    fn sessions_version(&self) -> (u32, u64);
    fn projects_version(&self) -> (u32, u64);

    fn is_home(&self) -> bool;
    fn is_session_open(&self, id: &str) -> bool;
    fn is_tab_open(&self, server: Option<&ServerKey>, id: &str) -> bool;
    fn settings_open(&self) -> bool {
        false
    }
    fn is_stage(&self) -> bool {
        false
    }
    fn home_search_active(&self) -> bool {
        false
    }
    fn view_runs(&self) -> u64 {
        2
    }
    fn peer_waker(&self) -> Option<Waker> {
        self.waker()
    }
    fn narrow_width(&self) -> f32 {
        0.0
    }

    fn live_server(&self) -> Option<Server>;
    fn active_server(&self) -> ServerKey {
        ServerKey::sidecar()
    }
    fn server_label(&self, key: &ServerKey) -> String {
        key.as_str().to_owned()
    }
    fn server_health_failed(&self, _key: &ServerKey) -> bool {
        false
    }
    fn remote_server_seeds(&mut self, _archived: bool) -> Vec<RemoteSeed> {
        Vec::new()
    }
    fn switch_server(&mut self, _server: &ServerKey) {}
    fn unarchive_session(&mut self, _id: String) -> bool {
        false
    }
    fn unarchive_session_locally(&mut self, _id: &str) {}

    fn palette_commands(&self) -> Vec<PaletteCommand> {
        Vec::new()
    }
    fn run_command(&mut self, id: &'static str, tx: &mut Tx);
    fn palette_settings(&self, _query: &str) -> Vec<PaletteSetting> {
        Vec::new()
    }
    fn reveal_setting(&mut self, _id: &str, _tx: &mut Tx) {}

    fn side_tab_keys(&self, _session_id: &str) -> Option<(Option<&str>, &[String])> {
        None
    }
    fn local_workspace_files(&self, _session_id: &str, _query: &str, _limit: usize) -> Vec<String> {
        Vec::new()
    }
    fn fixture_find(&self) -> Option<(Vec<String>, Option<f64>)> {
        None
    }
    fn ensure_workspace_files(&mut self, _session_id: &str) {}
    fn open_workspace_file(&mut self, _path: &str, _preview: bool, _line: Option<u32>, _tx: &mut Tx) {}

    fn palette_fulltext_rows(&self) -> Vec<FullTextRow> {
        Vec::new()
    }
    fn palette_indexing_history(&self) -> bool {
        false
    }

    fn before_switcher_open(&mut self) -> bool {
        false
    }
    fn after_switcher_close(&mut self, _restore_composer: bool) {}
    fn prefetch_session(&self, _id: &str) {}
    fn open_session(&mut self, id: &str, find: Option<(&str, &str)>, tx: &mut Tx);
    fn open_project(&mut self, _server: &ServerKey, _directory: &str, _tx: &mut Tx) {}
    fn open_inbox_session(&mut self, id: &str, tx: &mut Tx) {
        self.open_session(id, None, tx);
    }
    fn handle_shortcut(&mut self, _ev: &KeyEvent, _tx: &mut Tx) -> bool {
        false
    }
    fn is_session_hidden(&self, _server: &ServerKey, _id: &str) -> bool {
        false
    }
    fn unhide_session(&mut self, _server: &ServerKey, _id: &str) {}

    fn session_marks(&self, _id: &str) -> SessionMarks {
        SessionMarks::default()
    }
    fn session_avatar(&self, p: &Pal, project: Option<&Project>, name: &str, open: bool, unread: bool) -> El;
    fn avatar_memo_version(&self) -> u64 {
        0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Restore {
    #[default]
    Idle,
    Restoring { session: String, due: f64 },
}

pub(crate) struct Reply<T> {
    pub attempt: rune::machine::Attempt,
    pub items: Result<Vec<T>, ()>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SwitcherPhase {
    #[default]
    Closed,
    Open {
        restore_composer: bool,
        pointer: Option<[f32; 2]>,
    },
    Dispatching {
        restore_composer: bool,
    },
}

pub struct Switcher {
    pub phase: SwitcherPhase,
    pub mode: SwitcherMode,
    pub search: TextEdit,
    pub(crate) active: Highlight,
    pub loaded: Vec<SessionInfo>,
    pub(crate) band: band::Band,
    pub(crate) order: RefCell<order::Order>,
    pub(crate) seq: Seq,
    pub(crate) sessions: search::Source<()>,
    pub(crate) files: search::Source<String>,
    pub(crate) fetch: Latest<Reply<SessionInfo>>,
    pub(crate) files_fetch: Latest<Reply<String>>,
    pub(crate) fixture_find: Option<(f64, Reply<String>)>,
    pub(crate) shown: shown::Shown,
    pub(crate) restore: Restore,
    pub(crate) remotes: Vec<servers::Remote>,
    pub(crate) prefetched: RefCell<Option<String>>,
}

impl Default for Switcher {
    fn default() -> Self {
        Switcher {
            phase: SwitcherPhase::Closed,
            mode: SwitcherMode::All,
            search: TextEdit::new(""),
            active: Highlight::default(),
            loaded: Vec::new(),
            band: Default::default(),
            order: Default::default(),
            seq: Seq::default(),
            sessions: search::Source::default(),
            files: search::Source::default(),
            fetch: Latest::default(),
            files_fetch: Latest::default(),
            fixture_find: None,
            shown: shown::Shown::default(),
            restore: Restore::Idle,
            remotes: Vec::new(),
            prefetched: RefCell::default(),
        }
    }
}

impl Switcher {
    pub fn is_open(&self) -> bool {
        matches!(self.phase, SwitcherPhase::Open { .. })
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.fetch = Latest::new(waker.clone());
        self.files_fetch = Latest::new(waker);
    }

    pub fn activate(&mut self, key: String) {
        self.active.set(key);
    }

    pub fn point(&mut self, key: &str, at: [f32; 2]) -> bool {
        let SwitcherPhase::Open { pointer, .. } = &mut self.phase else {
            return false;
        };
        if pointer.replace(at) == Some(at) || self.active.pointed(key) {
            return false;
        }
        self.active.step(HighlightEvent::Pointer(key.to_owned()));
        true
    }

    pub fn query_changed(&mut self) {
        self.active.step(HighlightEvent::QueryChanged);
    }

    pub fn query(&self) -> &str {
        self.search.text.trim()
    }

    pub fn restore_composer(&self) -> bool {
        match self.phase {
            SwitcherPhase::Open { restore_composer, .. } | SwitcherPhase::Dispatching { restore_composer } => restore_composer,
            SwitcherPhase::Closed => false,
        }
    }

    pub fn loaded(&self) -> &[SessionInfo] {
        &self.loaded
    }

    pub(crate) fn failed_now(&self) -> bool {
        self.sessions.failed() && self.sessions.query() == Some(self.query())
    }
}

pub fn open(host: &mut dyn SwitcherHost) {
    open_mode(host, SwitcherMode::All, None);
}

pub fn open_with_tx(host: &mut dyn SwitcherHost, mode: SwitcherMode, tx: &mut Tx) {
    open_mode(host, mode, tx.focused().map(str::to_owned));
}

pub fn open_session_search(host: &mut dyn SwitcherHost, tx: &mut Tx) {
    tx.instant();
    open_with_tx(host, SwitcherMode::Sessions, tx);
}

pub fn open_command_search(host: &mut dyn SwitcherHost, tx: &mut Tx) {
    tx.instant();
    open_with_tx(host, SwitcherMode::Commands, tx);
}

pub fn open_file_search(host: &mut dyn SwitcherHost, tx: &mut Tx) {
    tx.instant();
    if let Some(sid) = host.active_session_id().map(str::to_owned) {
        host.ensure_workspace_files(&sid);
    }
    open_with_tx(host, SwitcherMode::All, tx);
}

pub fn open_archived_search(host: &mut dyn SwitcherHost, tx: &mut Tx) {
    tx.instant();
    open_with_tx(host, SwitcherMode::Archived, tx);
}

pub fn open_mode(host: &mut dyn SwitcherHost, mode: SwitcherMode, return_focus: Option<String>) {
    let (was_open, carried_restore) = match host.switcher().phase {
        SwitcherPhase::Open { restore_composer, .. } => {
            if host.switcher().mode == mode {
                return;
            }
            (true, Some(restore_composer))
        }
        SwitcherPhase::Dispatching { restore_composer } => (false, Some(restore_composer)),
        SwitcherPhase::Closed => (false, None),
    };
    let shell_restore = host.before_switcher_open();
    let restore_composer = carried_restore.unwrap_or(shell_restore);
    let now = host.clock();
    {
        let sw = host.switcher_mut();
        sw.phase = SwitcherPhase::Open { restore_composer, pointer: None };
        sw.mode = mode;
        *sw.order.get_mut() = Default::default();
        sw.search = TextEdit::new("");
        sw.search.focused = true;
        sw.active.clear();
        sw.loaded.clear();
        sw.fetch.cancel();
        sw.files_fetch.cancel();
        sw.fixture_find = None;
        sw.sessions = search::Source::default();
        sw.files = search::Source::default();
        sw.restore = Restore::Idle;
        *sw.prefetched.get_mut() = None;
    }
    let remotes = servers::open(host);
    {
        let sw = host.switcher_mut();
        sw.remotes = remotes;
        sw.shown.step(shown::Event::Opened { now });
    }
    if !was_open {
        host.on_overlay_opened(OVERLAY_ID, return_focus);
    }
}

pub fn close(host: &mut dyn SwitcherHost, restore: bool) {
    let restore_composer = match host.switcher().phase {
        SwitcherPhase::Open { restore_composer, .. } => restore_composer,
        SwitcherPhase::Closed | SwitcherPhase::Dispatching { .. } => return,
    };
    {
        let sw = host.switcher_mut();
        sw.phase = SwitcherPhase::Closed;
        sw.search.focused = false;
        sw.search.cancel_composition();
        sw.fetch.cancel();
        sw.files_fetch.cancel();
        sw.fixture_find = None;
        sw.sessions = search::Source::default();
        sw.files = search::Source::default();
        sw.restore = Restore::Idle;
        sw.remotes.clear();
    }
    host.after_switcher_close(restore && restore_composer);
    host.on_overlay_closed(OVERLAY_ID);
}

pub fn run_action(host: &mut dyn SwitcherHost, action: Action, tx: &mut Tx) {
    let back = match host.switcher().phase {
        SwitcherPhase::Open { restore_composer, .. } => restore_composer,
        SwitcherPhase::Closed | SwitcherPhase::Dispatching { .. } => return,
    };
    if matches!(host.switcher().restore, Restore::Restoring { .. }) {
        return;
    }
    if let Action::RemoteSession { server, id } = action {
        let found = host.switcher().remotes.iter().find(|r| r.server == server).and_then(|r| r.session(&id).cloned());
        host.switch_server(&server);
        if let Some(info) = found.filter(|_| host.session(&id).is_none()) {
            host.switcher_mut().loaded.push(info);
        }
        return run_action(host, Action::Session(id), tx);
    }
    let restore = host.switcher().mode == SwitcherMode::Archived;
    let line = parse_path_and_line(host.switcher().query()).1;
    if let (true, Action::Session(id)) = (restore, &action) {
        let due = tx.clock() + RESTORE_TIMEOUT;
        host.switcher_mut().restore = Restore::Restoring { session: id.clone(), due };
        tx.wake_at(due);
        let stage = host.is_stage();
        if !host.unarchive_session(id.clone()) || stage {
            restore_replied(host, id.clone(), stage, "", tx);
        }
        return;
    }
    let q = host.switcher().query().trim().to_owned();
    let find = match &action {
        Action::Session(id) => found_message(host, id, &q),
        _ => None,
    };
    close(host, false);
    if let Action::Session(id) = &action
        && !restore
        && host.session(id).is_none()
        && let Some(s) = host.switcher().loaded.iter().find(|s| s.id == *id).cloned()
    {
        host.push_session(s);
    }
    match action {
        Action::Session(_) if restore => {}
        Action::Session(id) => {
            host.open_session(&id, find.as_deref().map(|m| (q.as_str(), m)), tx);
        }
        Action::RemoteSession { .. } => {}
        Action::Project { server, directory } => host.open_project(&server, &directory, tx),
        Action::Command(id) => {
            host.switcher_mut().phase = SwitcherPhase::Dispatching { restore_composer: back };
            host.run_command(id, tx);
            if matches!(host.switcher().phase, SwitcherPhase::Dispatching { .. }) {
                host.switcher_mut().phase = SwitcherPhase::Closed;
            }
            if back {
                tx.return_focus("prompt", tx.focus_visible());
            }
        }
        Action::File(path) => {
            host.open_workspace_file(&path, false, line, tx);
            tx.focus_when_shown(format!("cl{}", line.unwrap_or(1).max(1)), tx.focus_visible());
        }
        Action::Setting(id) => {
            host.reveal_setting(&id, tx);
        }
    }
}

pub fn restore_replied(host: &mut dyn SwitcherHost, id: String, ok: bool, why: &str, tx: &mut Tx) {
    let ours = matches!(&host.switcher().restore, Restore::Restoring { session, .. } if *session == id);
    if !ours {
        if ok {
            host.unarchive_session_locally(&id);
        }
        return;
    }
    host.switcher_mut().restore = Restore::Idle;
    if !ok {
        let title = opencode_i18n::t!("common.requestFailed");
        host.toast_fail(title.to_owned(), (if why.is_empty() { title } else { why }).to_owned());
        return;
    }
    if host.session(&id).is_none()
        && let Some(s) = host.switcher().loaded.iter().find(|s| s.id == id).cloned()
    {
        host.push_session(s);
    }
    host.unarchive_session_locally(&id);
    close(host, false);
    host.open_inbox_session(&id, tx);
}

pub fn key(host: &mut dyn SwitcherHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if Bind::CommandSearch.matches_tx(ev, tx) {
        if host.switcher().is_open() && host.switcher().mode == SwitcherMode::Commands {
            close(host, true);
        } else {
            open_command_search(host, tx);
        }
        return true;
    }
    if Bind::FileOpen.matches_tx(ev, tx) && host.active_session_id().is_some() && !host.settings_open() {
        if host.switcher().is_open() && host.switcher().mode == SwitcherMode::All {
            tx.instant();
            close(host, true);
        } else {
            open_file_search(host, tx);
        }
        return true;
    }
    if quick_open::key(host, ev, tx) {
        return true;
    }
    for (bind, mode) in [(Bind::Palette, SwitcherMode::All), (Bind::SessionSearch, SwitcherMode::Sessions)] {
        if !bind.matches_tx(ev, tx) {
            continue;
        }
        if host.switcher().is_open() && host.switcher().mode == mode {
            close(host, true);
        } else if mode == SwitcherMode::All {
            open_file_search(host, tx);
        } else {
            tx.instant();
            open_with_tx(host, mode, tx);
        }
        return true;
    }
    host.switcher().is_open() && nav(host, ev, tx)
}

pub fn nav(host: &mut dyn SwitcherHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if host.switcher().search.is_composing() {
        return false;
    }
    if let Some(mv) = move_for(ev) {
        let rows = entries(host);
        let lit = active(host, &rows);
        let from = rows.iter().position(|e| Some(&e.key) == lit.as_ref()).unwrap_or(0);
        let sections: Vec<&str> = rows.iter().map(|e| e.group).collect();
        if let Some(i) = target(&sections, from, mv) {
            let key = rows[i].key.clone();
            tx.instant();
            if i == 0 {
                tx.scroll_to_y("switcher-scroll", 0.0);
            } else {
                tx.scroll_into_view_in("switcher-scroll", format!("sw-{key}"));
            }
            host.switcher_mut().activate(key);
            if let Action::Session(id) = &rows[i].action {
                prefetch(host, id);
            }
        }
        return true;
    }
    match ev.key {
        Key::Enter if !ev.mods.shift => {
            let rows = entries(host);
            if let Some(key) = active(host, &rows)
                && let Some(entry) = rows.into_iter().find(|e| e.key == key)
            {
                run_action(host, entry.action, tx);
            }
            true
        }
        Key::Escape => {
            tx.instant();
            close(host, true);
            true
        }
        _ => false,
    }
}

pub fn encode(s: &str) -> String {
    opencode_search::query::percent_encode(s)
}

fn found_message(host: &dyn SwitcherHost, id: &str, query: &str) -> Option<String> {
    let q = query.trim();
    let fold = opencode_search::SearchFold::for_query(q);
    let rows = host.palette_fulltext_rows();
    let row = rows.iter().find(|r| r.session == id)?;
    let titled = host.session(id).is_some_and(|s| fold.fold(&s.title).contains(&fold.fold(q)));
    row.message.clone().filter(|_| !titled)
}


pub(crate) fn nav_or_shortcut(host: &mut dyn SwitcherHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    quick_open::key(host, ev, tx) || nav(host, ev, tx) || host.handle_shortcut(ev, tx)
}

pub(crate) fn row_key(host: &mut dyn SwitcherHost, action: &Action, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let press = matches!(ev.key, Key::Enter) || ev.key == Key::Text(" ".into());
    if press && !ev.mods.cmd && !ev.mods.alt && !ev.mods.shift {
        run_action(host, action.clone(), tx);
    }
    press
}

pub(crate) fn row_pointer_move(host: &mut dyn SwitcherHost, key: &str, ev: PointerEvent, tx: &mut Tx) {
    if !host.switcher_mut().point(key, [ev.window_x, ev.window_y]) {
        return tx.live_only();
    }
    tx.instant();
    if let Some(id) = key.strip_prefix("session:").filter(|id| !id.contains(':')) {
        prefetch(host, id);
    }
}

pub(crate) fn prefetch(host: &dyn SwitcherHost, id: &str) {
    let mut last = host.switcher().prefetched.borrow_mut();
    if last.as_deref() == Some(id) {
        return;
    }
    *last = Some(id.to_owned());
    drop(last);
    host.prefetch_session(id);
}

pub(crate) fn row_drag(host: &mut dyn SwitcherHost, id: &str, phase: Phase) {
    if phase == Phase::Down {
        prefetch(host, id);
    }
}

pub(crate) fn unhide_and_close(host: &mut dyn SwitcherHost, server: &ServerKey, id: &str, tx: &mut Tx) {
    tx.instant();
    host.unhide_session(server, id);
    close(host, true);
}


pub(crate) fn ui_direction() -> Direction {
    match opencode_i18n::direction() {
        opencode_i18n::Direction::Ltr => Direction::Ltr,
        opencode_i18n::Direction::Rtl => Direction::Rtl,
    }
}

pub(crate) fn title_of(s: &SessionInfo) -> String {
    if s.title.is_empty() { opencode_i18n::t!("rune.session.untitled").into() } else { s.title.clone() }
}

pub(crate) fn project_or_dir(project: Option<&Project>, dir: &str) -> String {
    project.map(|p| p.name.clone()).unwrap_or_else(|| opencode_kit::path::basename(dir).to_owned())
}

pub(crate) fn clean_dir(raw: &str) -> String {
    opencode_kit::path::trim(raw.trim()).to_owned()
}

pub(crate) fn folder_name(dir: &str) -> String {
    Some(opencode_kit::path::basename(dir)).filter(|n| !n.is_empty()).unwrap_or(dir).to_owned()
}

pub(crate) fn is_automation(title: &str) -> bool {
    title.starts_with("flow:")
}

pub(crate) fn search_fold() -> rune_kit::search::Fold {
    rune_kit::search::Fold::for_language(opencode_i18n::locale().tag())
}