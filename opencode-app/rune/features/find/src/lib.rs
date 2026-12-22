
#![forbid(unsafe_code)]

pub mod machine;
pub mod matches;
pub mod scan;
pub mod transcript_index;
pub mod view;

use std::borrow::Cow;
use std::sync::Arc;

use opencode_kit::model::Transcript;
use opencode_ui::keymap::Bind;
use rune::{Key, KeyEvent, Latest, TextEdit, Tx, Waker};
use session_view::disclosure::Disclosures;

pub use machine::{Effect, Event, OpenFind, State, transition};
pub use matches::{ACTIVE_KEY, markdown_mark, seek_active, text_mark, unfold_if_hidden};
use scan::{Answer, Copying, Target};
pub use scan::sync_index;
pub use transcript_index::{Index, KEY_BUDGET, Kind, Results, RowHit, Source, TranscriptIndex, retire, row_hash};
pub use view::{bar, menu_items};

pub trait FindHost: opencode_kernel::AppEnv {
    fn find(&self) -> &Find;
    fn find_mut(&mut self) -> &mut Find;

    fn is_home(&self) -> bool {
        false
    }

    fn transcript(&self, session: &str) -> Option<&Transcript>;
    fn transcript_version(&self, session: &str) -> u64;
    fn session_revert(&self, _session: &str) -> Option<&str> {
        None
    }
    fn is_session_stopped(&self, _session: &str) -> bool {
        false
    }
    fn code_block_lang(&self, language: &str) -> bool {
        language == "ui"
    }

    fn bubble_text<'a>(&self, _id: &str, body: &'a str) -> Cow<'a, str> {
        Cow::Borrowed(body)
    }

    fn expanded(&self) -> &Disclosures;
    fn expanded_mut(&mut self) -> &mut Disclosures;
    fn fold_user_messages(&self) -> bool {
        true
    }

    fn composer_focused_mut(&mut self) -> &mut bool;

    fn visible_timeline_rows(&self, _session: &str) -> Vec<String> {
        Vec::new()
    }
    fn timeline_view_rect(&self) -> Option<[f32; 4]> {
        None
    }
    fn timeline_page_rect(&self) -> Option<[f32; 4]> {
        None
    }
    fn is_narrow(&self) -> bool {
        false
    }

    fn has_unloaded_older_messages(&self, _session: &str) -> bool {
        false
    }
    fn read_older_messages(&mut self, _session: &str, _tx: &mut Tx) {}

    fn settings_open(&self) -> bool {
        false
    }
    fn session_opening(&self) -> bool {
        false
    }
    fn close_picker(&mut self) {}
    fn focus_home_search(&mut self, _tx: &mut Tx) {}
    fn handle_input_fallback_key(&mut self, _ev: &KeyEvent, _tx: &mut Tx) -> bool {
        false
    }

    fn search_fold_language(&self) -> &str {
        opencode_i18n::locale().tag()
    }
}

#[derive(Default)]
pub struct Find {
    pub state: State,
    pub input: TextEdit,

    pub(crate) indexer: Latest<Arc<Index>>,
    pub(crate) matcher: Latest<(u64, String, Arc<Results>)>,
}

impl Find {
    pub fn set_waker(&mut self, waker: Waker) {
        self.indexer.set_waker(waker.clone());
        self.matcher.set_waker(waker);
    }

    pub fn is_open(&self) -> bool {
        matches!(self.state, State::Open(_))
    }

    pub fn is_focused(&self) -> bool {
        self.is_open() && self.input.focused
    }

    pub(crate) fn open(&self) -> Option<&OpenFind> {
        match &self.state {
            State::Open(open) => Some(open),
            State::Closed => None,
        }
    }

    pub(crate) fn open_mut(&mut self) -> Option<&mut OpenFind> {
        match &mut self.state {
            State::Open(open) => Some(open),
            State::Closed => None,
        }
    }

    pub(crate) fn finish_close(&mut self, open: Box<OpenFind>) {
        retire(open);
        self.input.clear();
        self.indexer.cancel();
        self.matcher.cancel();
    }

    pub fn query(&self) -> &str {
        self.input.text.trim()
    }

    pub fn count(&self) -> usize {
        self.results().map_or(0, |r| r.total)
    }

    pub fn counting(&self) -> bool {
        self.open().is_some_and(|o| matches!(o.answer, Answer::Waiting { .. } | Answer::Partial { .. }))
    }

    pub fn active_index(&self) -> usize {
        let active = self.open().map_or(0, |o| o.active);
        active.min(self.count().saturating_sub(1))
    }
}

pub fn setup(s: &mut dyn FindHost, waker: Waker) {
    s.find_mut().set_waker(waker);
}

pub fn is_focused(s: &dyn FindHost) -> bool {
    s.find().is_focused()
}

fn apply_event(s: &mut dyn FindHost, event: Event<'_>, tx: &mut Tx) {
    let effects = s.find_mut().state.step(event);
    for effect in effects {
        match effect {
            Effect::FocusInput => {
                *s.composer_focused_mut() = false;
                let input = &mut s.find_mut().input;
                input.focused = true;
                let len = input.text.len();
                input.set_selection(0, len);
            }
            Effect::BlurInput => {
                let input = &mut s.find_mut().input;
                input.focused = false;
                input.cancel_composition();
                tx.blur();
            }
            Effect::Reveal => seek_active(s, tx),
            Effect::Release(open) => s.find_mut().finish_close(open),
            Effect::RetireAnswer(answer) => retire(answer),
        }
    }
}

pub fn open(s: &mut dyn FindHost, tx: &mut Tx) {
    let Some(id) = s.active_session_id().map(str::to_owned) else { return };
    s.close_picker();
    sync_index(s);
    apply_event(s, Event::Open { session: &id }, tx);
    sync_index(s);
    tx.instant();
}

pub fn open_at(s: &mut dyn FindHost, query: &str, message: &str, tx: &mut Tx) {
    open(s, tx);
    if !s.find().is_open() {
        return;
    }
    s.find_mut().input.replace_text(query.to_owned());
    typed(s, tx);
    let at = {
        let f = s.find_mut();
        let Some(open) = f.open_mut() else { return };
        open.target = Target::Message(message.to_owned());
        f.results().and_then(|r| r.first_in_message(message))
    };
    if let Some(at) = at {
        let f = s.find_mut();
        if let Some(open) = f.open_mut() {
            open.target = Target::First;
        }
        drop(f.state.step(Event::MatchesSynced { kept: Some(at) }));
        seek_active(s, tx);
    }
}

pub fn open_from_menu(s: &mut dyn FindHost, tx: &mut Tx) {
    if s.active_session_id().is_some() {
        open(s, tx);
    } else if s.is_home() {
        s.focus_home_search(tx);
    }
}

pub fn close(s: &mut dyn FindHost, tx: &mut Tx) {
    if !s.find().is_open() {
        return;
    }
    tx.instant();
    apply_event(s, Event::Close, tx);
}

pub fn step(s: &mut dyn FindHost, delta: i32, tx: &mut Tx) {
    sync_index(s);
    let count = s.find().count();
    apply_event(s, Event::Move { delta, count }, tx);
}

pub fn typed(s: &mut dyn FindHost, tx: &mut Tx) {
    let same = {
        let f = s.find_mut();
        if let Some(open) = f.open_mut() {
            open.target = Target::First;
        }
        f.answered() == Some(f.query())
    };
    if same {
        tx.instant();
        return;
    }
    drop(s.find_mut().state.step(Event::QueryChanged));
    sync_index(s);
    if s.find().count() == 0 {
        tx.instant();
        return;
    }
    seek_active(s, tx);
}

pub fn poll(s: &mut dyn FindHost, tx: &mut Tx) -> bool {
    let landed = scan::land(s, tx);
    if scan::target_waits(s)
        && let Some(id) = s.active_session_id().map(str::to_owned)
    {
        s.read_older_messages(&id, tx);
    }
    if !s.find().is_open() {
        return landed;
    }
    let was = {
        let f = s.find();
        (f.open().and_then(|o| o.checked.as_ref().map(|c| c.1)), f.count(), f.counting())
    };
    if scan::sync_index_inner(s) {
        seek_active(s, tx);
    }
    let f = s.find();
    let Some(open) = f.open() else {
        return true;
    };
    let copying = matches!(open.copying, Copying::Running { .. });
    landed || copying || (open.checked.as_ref().map(|c| c.1), f.count(), f.counting()) != was
}

pub fn shortcut(s: &mut dyn FindHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.settings_open() || s.session_opening() {
        return false;
    }
    if Bind::Find.matches_tx(ev, tx) {
        if s.is_narrow() && s.active_session_id().is_some() {
            return false;
        }
        if s.active_session_id().is_some() {
            open(s, tx);
            return true;
        }
        if s.is_home() {
            s.focus_home_search(tx);
            return true;
        }
        return false;
    }
    let delta = [(Bind::FindNext, 1), (Bind::FindPrev, -1)].into_iter().find(|(b, _)| b.matches_tx(ev, tx));
    if let Some((_, d)) = delta.filter(|_| s.active_session_id().is_some() && s.find().is_open()) {
        step(s, d, tx);
        return true;
    }
    false
}

pub fn dismiss_key(s: &mut dyn FindHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let take = ev.key == Key::Escape && s.find().is_open() && s.active_session_id().is_some();
    if take {
        close(s, tx);
    }
    take
}

pub fn input_key(s: &mut dyn FindHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.find().input.is_composing() {
        return false;
    }
    if ev.key == Key::Escape {
        close(s, tx);
        return true;
    }
    let m = ev.mods;
    if !m.alt && !m.cmd && !m.ctrl {
        let delta = match ev.key {
            Key::Enter => Some(if m.shift { -1 } else { 1 }),
            Key::Down if !m.shift => Some(1),
            Key::Up if !m.shift => Some(-1),
            _ => None,
        };
        if let Some(d) = delta {
            step(s, d, tx);
            return true;
        }
    }
    s.handle_input_fallback_key(ev, tx)
}