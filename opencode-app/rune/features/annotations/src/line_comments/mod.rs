
pub mod focus;
pub mod host;
pub mod machine;
pub mod saved;
pub mod selection;
pub mod view;

use std::collections::HashMap;
use std::rc::Rc;

use opencode_kit::model::{CommentOrigin, FileComment, PromptComment};
use opencode_ui::popup::Menu;
use rune::machine::{Attempt, Seq};
use rune::{El, TextEdit, Tx, Waker};
use rune_kit::diff::Side;
use serde_json::Value;

pub use machine::{Mode, Range};
pub use saved::poll as poll_saved;

use crate::quote::QuoteHost;
use crate::quote::comment::{self as field, Config, FieldEffect, FieldEvent, Mention};
use crate::quote::editor::PathSearch;

pub type CommentMenuPick = Rc<dyn Fn(&mut dyn LineCommentsHost, Option<&str>, &mut Tx)>;

pub type SavedCommentsLoaded = Box<dyn FnOnce(Vec<(String, String)>) + Send>;

pub trait LineCommentsHost: QuoteHost + opencode_kernel::AppEnv {
    fn line_comments(&self) -> &LineComments;
    fn line_comments_mut(&mut self) -> &mut LineComments;

    fn view_selection(&self, spot: &Spot) -> Option<Range> {
        let _ = spot;
        None
    }

    fn set_view_selection(&mut self, spot: &Spot, range: Option<Range>) {
        let _ = (spot, range);
    }

    fn line_preview(&self, spot: &Spot, range: Range) -> Option<String> {
        let _ = (spot, range);
        None
    }

    fn showing_surface(&self, sid: &str, path: &str) -> Option<Surface> {
        let _ = (sid, path);
        None
    }

    fn scroll_to_lines(&mut self, spot: &Spot, range: Range, tx: &mut Tx) {
        let _ = (spot, range, tx);
    }

    fn open_comment_source(&mut self, sid: &str, path: &str, origin: Option<CommentOrigin>, tx: &mut Tx) {
        let _ = (sid, path, origin, tx);
    }

    fn offer_discarded_comment(&mut self, title: &'static str, discarded: Discarded) {
        let _ = (title, discarded);
    }

    fn wrap_comment_menu_button(
        &self,
        trigger: El,
        anchor: String,
        menu: Menu,
        on_pick: CommentMenuPick,
    ) -> El {
        drop((anchor, menu, on_pick));
        trigger
    }

    fn storage_ready(&self) -> bool {
        false
    }

    fn load_saved_comments(&self, namespace: &'static str, on_loaded: SavedCommentsLoaded) {
        drop((namespace, on_loaded));
    }

    fn save_comments_json(&self, namespace: &'static str, key: &str, value: &Value) {
        let _ = (namespace, key, value);
    }

    fn delete_saved_comments(&self, namespace: &'static str, key: &str) {
        let _ = (namespace, key);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LineComment {
    pub id: String,
    pub file: String,
    pub selection: Range,
    pub comment: String,
    pub time: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Surface {
    Files,
    Review,
    Narrow,
}

impl Surface {
    pub fn origin(self) -> CommentOrigin {
        if self == Surface::Files { CommentOrigin::File } else { CommentOrigin::Review }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Spot {
    pub session: String,
    pub surface: Surface,
    pub path: String,
}

#[derive(Default)]
pub struct SessionComments {
    pub list: Vec<LineComment>,
    pub focus: focus::Focus,
    modes: HashMap<Surface, HashMap<String, Mode>>,
}

impl SessionComments {
    pub fn mode(&self, surface: Surface, path: &str) -> &Mode {
        static IDLE: Mode = Mode::Idle;
        self.modes.get(&surface).and_then(|m| m.get(path)).unwrap_or(&IDLE)
    }

    pub fn on_file<'a>(&'a self, path: &'a str) -> impl Iterator<Item = &'a LineComment> + 'a {
        self.list.iter().filter(move |c| c.file == path)
    }
}

#[derive(Default)]
pub struct LineComments {
    pub selection: selection::State,
    pub sessions: HashMap<String, SessionComments>,
    next: u64,
    focus_seq: Seq,
    field_seq: Seq,
    pub(crate) mention_fetch: rune::Latest<(Attempt, Option<Vec<String>>)>,
    mention_for: Option<Spot>,
    pub(crate) spare: TextEdit,
    pub active_card: Option<u64>,
    pub plus_quiet: bool,
    pub(crate) saved: saved::Saved,
}

impl LineComments {
    pub fn set_waker(&mut self, waker: Waker) {
        self.mention_fetch.set_waker(waker);
    }

    pub fn session(&self, sid: &str) -> Option<&SessionComments> {
        self.sessions.get(sid)
    }

    pub fn any_draft_focused(&self, sid: &str) -> bool {
        self.sessions.get(sid).is_some_and(|s| {
            s.modes.values().flat_map(|m| m.values()).any(|mode| mode.draft().is_some_and(|d| d.text.focused))
        })
    }

    pub fn version(&self, sid: &str) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        if let Some(s) = self.sessions.get(sid) {
            for c in &s.list {
                (&c.id, &c.file, c.selection, &c.comment).hash(&mut h);
            }
            let mut modes: Vec<_> = s.modes.iter().flat_map(|(surface, m)| m.iter().map(move |(p, mode)| (*surface as u8, p, mode))).collect();
            modes.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
            for (surface, path, mode) in modes {
                (surface, path).hash(&mut h);
                host::hash_mode(mode, &mut h);
            }
        }
        h.finish()
    }

    pub fn mode(&self, spot: &Spot) -> &Mode {
        static IDLE: Mode = Mode::Idle;
        self.sessions.get(&spot.session).map_or(&IDLE, |s| s.mode(spot.surface, &spot.path))
    }

    fn mode_mut(&mut self, spot: &Spot) -> Option<&mut Mode> {
        self.sessions.get_mut(&spot.session)?.modes.get_mut(&spot.surface)?.get_mut(&spot.path)
    }

    pub fn draft_mut(&mut self, spot: &Spot) -> Option<&mut machine::Draft> {
        self.mode_mut(spot).and_then(Mode::draft_mut)
    }

    pub fn draft_text_mut(&mut self, spot: &Spot) -> &mut TextEdit {
        self.sessions
            .get_mut(&spot.session)
            .and_then(|s| s.modes.get_mut(&spot.surface))
            .and_then(|m| m.get_mut(&spot.path))
            .and_then(Mode::draft_mut)
            .map_or(&mut self.spare, |d| &mut d.text)
    }
}

#[derive(Clone, Debug)]
pub struct Discarded {
    spot: Spot,
    selection: Range,
    comment: String,
    edit: Option<String>,
}

pub fn setup(host: &mut dyn LineCommentsHost, waker: Waker) {
    host.line_comments_mut().set_waker(waker);
}

pub fn restore_discarded_comment(host: &mut dyn LineCommentsHost, d: Discarded, tx: &mut Tx) {
    match d.edit {
        Some(id) => line_comment(host, &d.spot, machine::Event::EditOpened { id, range: d.selection, text: d.comment }, tx),
        None => {
            line_comment(host, &d.spot, machine::Event::DraftOpened(d.selection), tx);
            if let Some(draft) = host.line_comments_mut().draft_mut(&d.spot) {
                draft.text.replace_text(d.comment);
                let end = draft.text.text.len();
                draft.text.set_caret(end);
            }
        }
    }
}

pub fn line_comment(host: &mut dyn LineCommentsHost, spot: &Spot, event: machine::Event, tx: &mut Tx) {
    tx.instant();
    let before = host.line_comments().version(&spot.session);
    let effects = {
        let modes = host
            .line_comments_mut()
            .sessions
            .entry(spot.session.clone())
            .or_default()
            .modes
            .entry(spot.surface)
            .or_default();
        if spot.surface == Surface::Narrow {
            machine::step_files(modes, &spot.path, event)
        } else {
            let mut mode = modes.remove(&spot.path).unwrap_or_default();
            let effects = machine::step(&mut mode, event).effects;
            if !matches!(mode, Mode::Idle) {
                modes.insert(spot.path.clone(), mode);
            }
            effects
        }
    };
    if host.line_comments().mode(spot).draft().is_some_and(|d| d.text.focused) {
        host.set_composer_focused(false);
    }
    for effect in effects {
        match effect {
            machine::Effect::Sync(range) => sync_view_selection(host, spot, range),
            machine::Effect::SubmitDraft { comment, selection, send } => add_line_comment(host, spot, selection, comment, send, tx),
            machine::Effect::SubmitEdit { id, comment, selection, send } => update_line_comment(host, spot, &id, selection, comment, send, tx),
            machine::Effect::Delete { id } => remove_line_comment(host, &spot.session, &id),
            machine::Effect::Discarded { comment, selection, edit } => {
                let discarded = Discarded { spot: spot.clone(), selection, comment, edit };
                host.offer_discarded_comment(opencode_i18n::t!("rune.undo.commentDiscarded"), discarded);
            }
        }
    }
    if host.line_comments().version(&spot.session) != before {
        host.line_comments_mut().plus_quiet = true;
    }
}

pub fn line_comment_field(host: &mut dyn LineCommentsHost, spot: &Spot, event: FieldEvent, tx: &mut Tx) -> bool {
    let mode = host.line_comments().mode(spot);
    if mode.draft().is_none() {
        return false;
    }
    let editing = matches!(mode, Mode::Editing { .. });
    let (effects, handled) = {
        let LineComments { sessions, field_seq, .. } = host.line_comments_mut();
        let mode = sessions.get_mut(&spot.session).and_then(|s| s.modes.get_mut(&spot.surface)).and_then(|m| m.get_mut(&spot.path));
        let Some(draft) = mode.and_then(Mode::draft_mut) else { return false };
        field::field_step(field_seq, &mut draft.field, event)
    };
    for effect in effects {
        match effect {
            FieldEffect::Search { attempt, query, due } => {
                tx.wake_at(due);
                host.line_comments_mut().mention_for = Some(spot.clone());
                match crate::quote::editor::prepare_path_search(host, &query) {
                    PathSearch::Immediate(items) => {
                        line_comment_field(host, spot, FieldEvent::Loaded { attempt, items }, tx);
                    }
                    PathSearch::Live { server, directory } => {
                        crate::quote::editor::request_path_search(
                            &mut host.line_comments_mut().mention_fetch,
                            server,
                            directory,
                            attempt,
                            query,
                        );
                    }
                }
            }
            FieldEffect::Insert { path, token } => {
                if let Some(d) = host.line_comments_mut().mode_mut(spot).and_then(Mode::draft_mut) {
                    d.text.set_selection(token.start, token.end);
                    d.text.insert(&format!("@{path} "));
                }
            }
            FieldEffect::Submit { alternate } => {
                line_comment(
                    host,
                    spot,
                    if editing {
                        machine::Event::EditSubmitted { send: alternate }
                    } else {
                        machine::Event::DraftSubmitted { send: alternate }
                    },
                    tx,
                );
            }
            FieldEffect::Cancel => {
                line_comment(host, spot, if editing { machine::Event::EditCancelled } else { machine::Event::DraftCancelled }, tx);
            }
        }
    }
    handled
}

pub fn modifiers(host: &mut dyn LineCommentsHost, mods: rune::Mods, tx: &mut Tx) -> bool {
    let held = (mods.ctrl || mods.cmd) && !mods.alt && !mods.shift;
    let has_change = host.line_comments().sessions.values().any(|s| {
        s.modes
            .values()
            .flat_map(|m| m.values())
            .filter_map(Mode::draft)
            .any(|d| d.field.alternate != held)
    });
    if !has_change {
        return false;
    }
    for session in host.line_comments_mut().sessions.values_mut() {
        for modes in session.modes.values_mut() {
            for mode in modes.values_mut() {
                if let Some(d) = mode.draft_mut() {
                    d.field.alternate = held;
                }
            }
        }
    }
    tx.instant();
    true
}

pub fn line_comment_config(host: &dyn LineCommentsHost, spot: &Spot) -> Config {
    let blank = host.line_comments().mode(spot).draft().is_none_or(|d| d.text.text.trim().is_empty());
    Config { alternate: Some(!host.can_send_comment()), submitting: false, allow_empty: false, blank }
}

pub(crate) fn sync_view_selection(host: &mut dyn LineCommentsHost, spot: &Spot, range: Option<Range>) {
    if host.view_selection(spot) == range {
        return;
    }
    host.set_view_selection(spot, range);
}

fn add_line_comment(host: &mut dyn LineCommentsHost, spot: &Spot, selection: Range, comment: String, send: bool, tx: &mut Tx) {
    let time = host.now_ms();
    let preview = host.line_preview(spot, selection);
    let now = tx.clock();
    let id = {
        let lc = host.line_comments_mut();
        lc.next += 1;
        let id = format!("lc-{time}-{}", lc.next);
        let session = lc.sessions.entry(spot.session.clone()).or_default();
        session.list.push(LineComment { id: id.clone(), file: spot.path.clone(), selection, comment: comment.clone(), time });
        lc.saved.touch(&spot.session);
        let target = focus::Target { file: spot.path.clone(), id: id.clone() };
        for effect in focus::step(&mut lc.focus_seq, &mut session.focus, focus::Event::Set(Some(target), now)) {
            let focus::Effect::WakeAt(due) = effect;
            tx.wake_at(due);
        }
        id
    };
    let key = host.quotes_mut().push(FileComment {
        path: spot.path.clone(),
        lines: Some(selection.ordered()),
        comment,
        preview,
        origin: Some(spot.surface.origin()),
        id: Some(id.clone()),
    });
    if send && host.send_comment(key, tx).is_some() {
        remove_line_comment(host, &spot.session, &id);
    }
}

fn update_line_comment(host: &mut dyn LineCommentsHost, spot: &Spot, id: &str, selection: Range, comment: String, send: bool, tx: &mut Tx) {
    let preview = host.line_preview(spot, selection);
    {
        let lc = host.line_comments_mut();
        if let Some(c) = lc.sessions.get_mut(&spot.session).and_then(|s| s.list.iter_mut().find(|c| c.id == id)) {
            c.comment = comment.clone();
            lc.saved.touch(&spot.session);
        }
    }
    let mut key = None;
    for item in &mut host.quotes_mut().items {
        if let PromptComment::File(f) = &mut item.comment
            && f.id.as_deref() == Some(id)
        {
            f.comment = comment.clone();
            if preview.is_some() {
                f.preview = preview.clone();
            }
            key = Some(item.key);
        }
    }
    if send && let Some(key) = key && host.send_comment(key, tx).is_some() {
        remove_line_comment(host, &spot.session, id);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn add_comment_with_id(
    host: &mut dyn LineCommentsHost,
    sid: &str,
    id: String,
    file: String,
    selection: Range,
    comment: String,
    origin: Option<CommentOrigin>,
    tx: &mut Tx,
) {
    let time = host.now_ms();
    let surface = if origin == Some(CommentOrigin::Review) { Surface::Review } else { Surface::Files };
    let preview = host.line_preview(&Spot { session: sid.to_owned(), surface, path: file.clone() }, selection);
    let now = tx.clock();
    {
        let lc = host.line_comments_mut();
        let session = lc.sessions.entry(sid.to_owned()).or_default();
        session.list.push(LineComment { id: id.clone(), file: file.clone(), selection, comment: comment.clone(), time });
        lc.saved.touch(sid);
        let target = focus::Target { file: file.clone(), id: id.clone() };
        for effect in focus::step(&mut lc.focus_seq, &mut session.focus, focus::Event::Set(Some(target), now)) {
            let focus::Effect::WakeAt(due) = effect;
            tx.wake_at(due);
        }
    }
    host.quotes_mut().push(FileComment {
        path: file,
        lines: Some(selection.ordered()),
        comment,
        preview,
        origin: origin.or(Some(CommentOrigin::File)),
        id: Some(id),
    });
}

pub fn update_comment_by_id(host: &mut dyn LineCommentsHost, sid: &str, id: &str, comment: String) -> bool {
    let found = {
        let lc = host.line_comments_mut();
        let Some(c) = lc.sessions.get_mut(sid).and_then(|s| s.list.iter_mut().find(|c| c.id == id)) else {
            return false;
        };
        c.comment = comment.clone();
        lc.saved.touch(sid);
        true
    };
    if found {
        for item in &mut host.quotes_mut().items {
            if let PromptComment::File(f) = &mut item.comment
                && f.id.as_deref() == Some(id)
            {
                f.comment = comment.clone();
            }
        }
    }
    found
}

pub fn focused_comment_id<'a>(lc: &'a LineComments, sid: &str) -> Option<&'a str> {
    let s = lc.sessions.get(sid)?;
    s.focus.active().or_else(|| s.focus.target()).map(|t| t.id.as_str())
}

pub fn set_focused_comment(host: &mut dyn LineCommentsHost, sid: &str, id: Option<&str>, tx: &mut Tx) {
    let Some(id) = id else {
        let lc = host.line_comments_mut();
        lc.active_card = None;
        if let Some(session) = lc.sessions.get_mut(sid) {
            drop(focus::step(&mut lc.focus_seq, &mut session.focus, focus::Event::Reset));
        }
        return;
    };
    let Some(file) = host
        .line_comments()
        .sessions
        .get(sid)
        .and_then(|s| s.list.iter().find(|c| c.id == id))
        .map(|c| c.file.clone())
    else {
        return;
    };
    let (card_key, origin) = host
        .quotes()
        .items
        .iter()
        .find(|q| q.comment.file().is_some_and(|f| f.id.as_deref() == Some(id)))
        .map(|q| (Some(q.key), q.comment.file().and_then(|f| f.origin)))
        .unwrap_or((None, None));
    host.open_comment_source(sid, &file, origin, tx);
    let now = tx.clock();
    let lc = host.line_comments_mut();
    lc.active_card = card_key;
    let session = lc.sessions.entry(sid.to_owned()).or_default();
    for effect in focus::step(&mut lc.focus_seq, &mut session.focus, focus::Event::Opened(focus::Target { file, id: id.to_owned() }, now)) {
        let focus::Effect::WakeAt(due) = effect;
        tx.wake_at(due);
    }
}

pub fn remove_line_comment(host: &mut dyn LineCommentsHost, sid: &str, id: &str) {
    let removed_card = host
        .quotes()
        .items
        .iter()
        .find(|q| q.comment.file().is_some_and(|f| f.id.as_deref() == Some(id)))
        .map(|q| q.key);
    {
        let lc = host.line_comments_mut();
        if removed_card.is_some() && lc.active_card == removed_card {
            lc.active_card = None;
        }
        if let Some(session) = lc.sessions.get_mut(sid)
            && let Some(gone) = session.list.iter().position(|c| c.id == id).map(|i| session.list.remove(i))
        {
            drop(focus::step(&mut lc.focus_seq, &mut session.focus, focus::Event::Removed(focus::Target { file: gone.file, id: gone.id })));
            lc.saved.touch(sid);
        }
    }
    host.quotes_mut().items.retain(|q| q.comment.file().is_none_or(|f| f.id.as_deref() != Some(id)));
}

pub fn clear_line_comments(host: &mut dyn LineCommentsHost, sid: &str) {
    let lc = host.line_comments_mut();
    if let Some(session) = lc.sessions.get_mut(sid) {
        session.list.clear();
        drop(focus::step(&mut lc.focus_seq, &mut session.focus, focus::Event::Reset));
        lc.saved.touch(sid);
    }
}

pub fn open_line_comment_card(host: &mut dyn LineCommentsHost, key: u64, tx: &mut Tx) {
    tx.instant();
    {
        let lc = host.line_comments_mut();
        lc.active_card = if lc.active_card == Some(key) { None } else { Some(key) };
    }
    let Some(f) = host.quotes().items.iter().find(|q| q.key == key).and_then(|q| q.comment.file()).cloned() else { return };
    let (Some(id), Some(sid)) = (f.id.clone(), host.active_session_id().map(str::to_owned)) else { return };
    host.open_comment_source(&sid, &f.path, f.origin, tx);
    let now = tx.clock();
    let lc = host.line_comments_mut();
    let session = lc.sessions.entry(sid).or_default();
    for effect in focus::step(&mut lc.focus_seq, &mut session.focus, focus::Event::Opened(focus::Target { file: f.path, id }, now)) {
        let focus::Effect::WakeAt(due) = effect;
        tx.wake_at(due);
    }
}

pub fn remove_line_comment_card(host: &mut dyn LineCommentsHost, key: u64) {
    let Some(id) = host
        .quotes()
        .items
        .iter()
        .find(|q| q.key == key)
        .and_then(|q| q.comment.file())
        .and_then(|f| f.id.clone())
    else {
        host.quotes_mut().remove(key);
        return;
    };
    let Some(sid) = host.active_session_id().map(str::to_owned) else {
        host.quotes_mut().remove(key);
        if host.line_comments().active_card == Some(key) {
            host.line_comments_mut().active_card = None;
        }
        return;
    };
    remove_line_comment(host, &sid, &id);
    if host.line_comments().active_card == Some(key) {
        host.line_comments_mut().active_card = None;
    }
}

pub fn diff_selection(file: usize, r: Range) -> rune_kit::diff::LineRange {
    use rune_kit::diff::{LineRange, LineRef};
    let side = r.side.unwrap_or(Side::New);
    LineRange { file, start: LineRef::new(side, r.start), end: LineRef::new(r.end_side.unwrap_or(side), r.end) }
}

pub fn poll(host: &mut dyn LineCommentsHost, tx: &mut Tx) -> bool {
    let mut changed = selection::dispatch(host, selection::Event::Tick(tx.clock()), tx);
    let fetched = {
        let lc = host.line_comments();
        lc.mention_fetch.take().and_then(|res| Some((res, lc.mention_for.clone()?)))
    };
    if let Some(((attempt, items), spot)) = fetched {
        line_comment_field(host, &spot, items.map_or(FieldEvent::Failed { attempt }, |items| FieldEvent::Loaded { attempt, items }), tx);
        changed = true;
    }
    let now = tx.clock();
    let spots: Vec<Spot> = host
        .line_comments()
        .sessions
        .iter()
        .flat_map(|(sid, c)| c.modes.iter().flat_map(move |(surface, m)| m.iter().map(move |(path, mode)| (sid, *surface, path, mode))))
        .filter_map(|(sid, surface, path, mode)| match mode.draft().map(|d| &d.field.mention) {
            Some(Mention::Loading { due, .. }) if now + 1e-9 >= *due => Some(Spot { session: sid.clone(), surface, path: path.clone() }),
            _ => None,
        })
        .collect();
    for spot in spots {
        let attempt = host.line_comments().mode(&spot).draft().map(|d| d.field.attempt).unwrap_or_default();
        line_comment_field(host, &spot, FieldEvent::Failed { attempt }, tx);
        changed = true;
    }
    changed | host::reveal(host, tx)
}