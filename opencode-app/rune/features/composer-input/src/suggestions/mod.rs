
pub mod history;
pub mod machine;
pub mod popover;

use rune::{Key, KeyEvent, TextEdit, Tx};
use session_view::composer::history::Entry;

use crate::prompt_history::PromptHistory;
use machine::{Effect, Event, Pick, Popover, Saved};

pub use history::history_rows;
pub use popover::{PopoverRow, PopoverSpec, boundary, max_height, popup, suggest_search};

#[derive(Default)]
pub struct Suggest {
    pub state: Popover,
    pub search: TextEdit,
}

pub trait SuggestionsHost {
    fn suggest(&self) -> &Suggest;
    fn suggest_mut(&mut self) -> &mut Suggest;

    fn composer(&self) -> &TextEdit;
    fn composer_mut(&mut self) -> &mut TextEdit;

    fn prompts(&self) -> &PromptHistory;

    fn shell_mode(&self) -> bool {
        false
    }
    fn has_composer(&self) -> bool {
        true
    }
    fn history_key_blocked(&self) -> bool {
        false
    }
    fn composer_has_attachments_or_quotes(&self) -> bool {
        false
    }
    fn auto_focus_composer(&self, tx: &Tx) -> bool {
        !session_view::style::touch_controls() || tx.by_keys()
    }

    fn mention_suggestion_ids(&self, query: &str) -> Vec<String> {
        let _ = query;
        Vec::new()
    }
    fn slash_suggestion_ids(&self) -> Vec<String> {
        Vec::new()
    }
    fn mention_whitespace_empty(&self, query: &str) -> bool {
        let _ = query;
        false
    }

    fn pick_mention(&mut self, key: &str) {
        let _ = key;
    }
    fn pick_command(&mut self, id: &str, menu: bool, tx: &mut Tx) {
        let _ = (id, menu, tx);
    }
    fn sync_mention_search(&mut self, tx: &mut Tx) {
        let _ = tx;
    }
    fn close_mention_search(&mut self) {}
    fn on_command_trigger(&mut self) {}
}

fn put_end(entry: &Entry, edit: &mut TextEdit) {
    entry.put(edit, entry.text.len());
}

fn history_index(id: &str) -> Option<usize> {
    id.strip_prefix("history:")?.parse().ok()
}

pub fn mention_trigger(before: &str, open: bool) -> Option<(usize, &str)> {
    let at = before.rfind('@')?;
    if before[..at].chars().next_back().is_some_and(|c| !c.is_whitespace()) {
        return None;
    }
    let query = &before[at + 1..];
    let ok = if open {
        !query.starts_with(' ') && !query.contains("  ") && query.chars().all(|c| c == ' ' || !c.is_whitespace())
    } else {
        !query.chars().any(char::is_whitespace)
    };
    ok.then_some((at, query))
}

pub fn suggest(host: &mut dyn SuggestionsHost, event: Event<'_>, tx: &mut Tx) -> bool {
    let was = host.suggest().state.is_open();
    let step = machine::step(&mut host.suggest_mut().state, event);
    let open = host.suggest().state.is_open();
    if was || open {
        tx.instant();
    }
    for effect in step.effects {
        apply_suggestion(host, effect, tx);
    }
    if open {
        refresh_suggestions(host, tx);
    }
    step.handled
}

fn apply_suggestion(host: &mut dyn SuggestionsHost, effect: Effect, tx: &mut Tx) {
    match effect {
        Effect::AddText(t) => host.composer_mut().insert(t),
        Effect::RemoveTextBefore(t) => {
            let composer = host.composer_mut();
            let caret = composer.range().1;
            if composer.text[..caret].ends_with(t) {
                composer.set_selection(caret - t.len(), caret);
                composer.insert("");
            }
        }
        Effect::SetText(text) => put_end(&Entry { text, pills: Vec::new() }, host.composer_mut()),
        Effect::Mention(key) => host.pick_mention(&key),
        Effect::Command { id, menu } => host.pick_command(&id, menu, tx),
        Effect::FocusEditor => {
            host.suggest_mut().search.focused = false;
            if host.auto_focus_composer(tx) {
                host.composer_mut().focused = true;
            }
        }
        Effect::FocusSearch => {
            let keep_keyboard = host.composer().focused || host.auto_focus_composer(tx);
            let s = host.suggest_mut();
            s.search = TextEdit::new("");
            s.search.focused = keep_keyboard;
            host.composer_mut().focused = false;
        }
        Effect::Preview(id) => {
            let shell = host.shell_mode();
            if let Some(entry) = history_index(&id).and_then(|i| host.prompts().entries(shell).get(i).cloned()) {
                put_end(&entry, host.composer_mut());
                tx.scroll_to_instant("editor-scroll", 0.0, 0.0);
            }
        }
        Effect::Apply { index, caret } => {
            let shell = host.shell_mode();
            if let Some(entry) = host.prompts().entries(shell).get(index).cloned() {
                let caret = caret.unwrap_or(entry.text.len());
                entry.put(host.composer_mut(), caret);
                host.suggest_mut().search.focused = false;
                if host.auto_focus_composer(tx) {
                    host.composer_mut().focused = true;
                }
            }
        }
        Effect::Restore { saved, focus } => {
            saved.entry.put(host.composer_mut(), saved.caret);
            if focus {
                host.suggest_mut().search.focused = false;
                if host.auto_focus_composer(tx) {
                    host.composer_mut().focused = true;
                }
            }
        }
        Effect::Select(id) => {
            let pick = match &host.suggest().state {
                Popover::History { .. } => history_index(&id).map(Pick::History),
                Popover::Context(_) => Some(Pick::Mention(id)),
                Popover::CommandInline(_) | Popover::CommandMenu(_) => Some(Pick::Command(id)),
                Popover::Closed | Popover::Browsing { .. } => None,
            };
            if let Some(pick) = pick {
                suggest(host, Event::Picked(pick), tx);
            }
        }
        Effect::Reveal(id) => {
            let (scroll, row) = match &host.suggest().state {
                Popover::Context(_) => ("mentions-scroll", format!("mention-{id}")),
                Popover::History { .. } => ("history-scroll", format!("history-row-{id}")),
                _ => ("commands-scroll", format!("command-{id}")),
            };
            tx.scroll_into_view_in(scroll, row);
        }
    }
}

pub fn suggestion_ids(host: &dyn SuggestionsHost) -> Vec<String> {
    match &host.suggest().state {
        Popover::Context(list) => host.mention_suggestion_ids(&list.query),
        Popover::CommandInline(_) | Popover::CommandMenu(_) => host.slash_suggestion_ids(),
        Popover::History { list, .. } => history_rows(host, &list.query).into_iter().map(|(id, _)| id).collect(),
        Popover::Closed | Popover::Browsing { .. } => Vec::new(),
    }
}

pub fn refresh_suggestions(host: &mut dyn SuggestionsHost, tx: &mut Tx) {
    host.sync_mention_search(tx);
    if !host.suggest().state.is_open() {
        return;
    }
    let ids = suggestion_ids(host);
    let step = machine::step(&mut host.suggest_mut().state, Event::Results(&ids));
    for effect in step.effects {
        apply_suggestion(host, effect, tx);
    }
    let auto_close = matches!(
        &host.suggest().state,
        Popover::Context(list) if list.query.chars().any(char::is_whitespace) && host.mention_whitespace_empty(&list.query)
    );
    if auto_close {
        tx.instant();
        machine::step(&mut host.suggest_mut().state, Event::Close);
        host.sync_mention_search(tx);
    }
}

pub fn suggest_input(host: &mut dyn SuggestionsHost, tx: &mut Tx) {
    let (closed, open, command) = {
        let composer = host.composer();
        let caret = composer.range().1.min(composer.text.len());
        let before = &composer.text[..caret];
        let pills: Vec<_> = composer.pills().map(|(r, _)| r).collect();
        let context = |open: bool| {
            mention_trigger(before, open)
                .filter(|(at, _)| !pills.iter().any(|r| r.start <= *at && *at < r.end))
                .map(|(_, q)| q.to_owned())
        };
        let closed = context(false);
        let open = context(true);
        let command = composer
            .text
            .strip_prefix('/')
            .filter(|q| !q.chars().any(char::is_whitespace))
            .map(str::to_owned);
        (closed, open, command)
    };
    if command.is_some() {
        host.on_command_trigger();
    }
    suggest(
        host,
        Event::Input {
            context: closed.as_deref(),
            context_open: open.as_deref(),
            command: command.as_deref(),
        },
        tx,
    );
}

pub fn suggest_key(host: &mut dyn SuggestionsHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let open = host.suggest().state.is_open();
    let key = keys(ev, tx);
    if !open && !matches!(key, machine::Key::Escape | machine::Key::Backspace | machine::Key::Cancel) {
        return false;
    }
    let ids = if open { suggestion_ids(host) } else { Vec::new() };
    let composing = host.composer().is_composing();
    if suggest(host, Event::Key { key, ids: &ids, composing }, tx) {
        return true;
    }
    let plain = !(ev.mods.shift || ev.mods.alt || ev.mods.ctrl || ev.mods.cmd);
    open && plain && matches!(ev.key, Key::PageUp | Key::PageDown)
}

pub fn history_key(host: &mut dyn SuggestionsHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let (up, down) = (ev.key == Key::Up, ev.key == Key::Down);
    if !(up || down) || ev.mods.alt || ev.mods.ctrl || ev.mods.cmd || !host.composer().focused || !host.has_composer() {
        return false;
    }
    if host.history_key_blocked() {
        return false;
    }
    if host.composer().anchor != host.composer().focus || host.composer().is_composing() {
        return false;
    }
    if ev.mods.shift {
        return up && open_history(host, tx);
    }
    let entries = host.prompts().entries(host.shell_mode()).len();
    let (len, caret, draft) = {
        let composer = host.composer();
        (composer.text.len(), composer.focus, Saved { entry: Entry::of(composer), caret: composer.focus })
    };
    suggest(host, Event::HistoryStep { up, len, caret, entries, draft }, tx)
}

fn open_history(host: &mut dyn SuggestionsHost, tx: &mut Tx) -> bool {
    if host.suggest().state.is_open() || host.prompts().entries(host.shell_mode()).is_empty() || !host.composer().text.is_empty() {
        return false;
    }
    let saved = {
        let composer = host.composer();
        Saved { entry: Entry::of(composer), caret: composer.focus }
    };
    let height = rune::memo::layout_size("composer").map(|[_, h]| h);
    let s = host.suggest_mut();
    s.search = TextEdit::new("");
    s.search.focused = true;
    host.composer_mut().focused = false;
    suggest(host, Event::HistoryOpen { first: "history:0".into(), saved, height }, tx)
}

pub fn open_commands(host: &mut dyn SuggestionsHost, tx: &mut Tx) {
    let populated = !host.composer().text.trim().is_empty() || host.composer_has_attachments_or_quotes();
    let bare = host.composer().text == "/";
    suggest(host, Event::CommandsOpen { populated, bare }, tx);
}

pub fn open_context(host: &mut dyn SuggestionsHost, tx: &mut Tx) {
    suggest(host, Event::ContextOpen, tx);
}

pub fn suggest_mode(host: &mut dyn SuggestionsHost) {
    let shell = host.shell_mode();
    let effects = machine::step(&mut host.suggest_mut().state, Event::ModeSynced { shell }).effects;
    for effect in effects {
        if let Effect::Restore { saved, .. } = effect {
            saved.entry.put(host.composer_mut(), saved.caret);
        }
    }
}

pub fn suggest_drop(host: &mut dyn SuggestionsHost) {
    machine::step(&mut host.suggest_mut().state, Event::HistoryReset);
    host.close_mention_search();
}

pub fn suggest_edited(host: &mut dyn SuggestionsHost) {
    if matches!(host.suggest().state, Popover::Browsing { .. }) {
        machine::step(&mut host.suggest_mut().state, Event::DraftEdited);
    }
}

pub fn suggest_query(host: &mut dyn SuggestionsHost, tx: &mut Tx) {
    let query = host.suggest().search.text.clone();
    suggest(host, Event::Query(&query), tx);
}

pub fn suggest_pointed(host: &mut dyn SuggestionsHost, id: &str, tx: &mut Tx) {
    if host.suggest().state.active() == Some(id) || !suggestion_ids(host).iter().any(|x| x == id) {
        tx.live_only();
        return;
    }
    suggest(host, Event::Pointed(id), tx);
}

pub fn suggest_pick(host: &mut dyn SuggestionsHost, id: &str, tx: &mut Tx) {
    tx.instant();
    apply_suggestion(host, Effect::Select(id.to_owned()), tx);
}

pub fn poll_suggestions(host: &mut dyn SuggestionsHost, tx: &mut Tx) -> bool {
    let s = host.suggest();
    if !s.state.is_history() || s.search.focused {
        return false;
    }
    let in_draft = host.composer().focused;
    suggest(host, if in_draft { Event::Close } else { Event::Dismiss }, tx);
    true
}

fn keys(ev: &KeyEvent, tx: &Tx) -> machine::Key {
    use machine::Key as K;
    if let Some(step) = session_view::popover::nav_step_tx(ev, true, tx) {
        return K::Step(step);
    }
    if ev.key != Key::Escape && opencode_ui::keymap::Bind::Stop.matches_tx(ev, tx) {
        return K::Cancel;
    }
    match &ev.key {
        Key::Escape => K::Escape,
        Key::Backspace => K::Backspace,
        Key::Tab => K::Tab,
        Key::Enter if !ev.mods.cmd && !ev.mods.ctrl => K::Enter,
        _ => K::Other,
    }
}