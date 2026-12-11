
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use opencode_i18n::t;
use opencode_kit::persistent_pty::PersistentPtyInfo;
use rune::machine::{Attempt, Effects, Seq};
use rune::{El, Key, KeyEvent, PointerPress, TextEdit, Tx};
use opencode_ui::palette::Pal;
use opencode_ui::style::UI;

use crate::{ContextMenuEntry, ContextMenuSpec, TerminalJob, TerminalSurfaceHost, ops, panel_key, persist};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Pointer,
    Menu,
}

#[derive(Debug)]
pub struct Field {
    ws: String,
    id: String,
    field: TextEdit,
}

#[derive(Debug, Default)]
pub enum Edit {
    #[default]
    Idle,
    Arming { at: Field, attempt: Attempt, edited: bool },
    Editing { at: Field },
}

#[derive(Debug, Default)]
pub struct Renames {
    seq: Seq,
    edit: Edit,
    saving: HashMap<String, (Attempt, (String, bool))>,
}

enum Event {
    Start { ws: String, id: String, title: String },
    Armed { attempt: Attempt },
    Typed,
    Submit,
    Blur,
    Cancel,
}

enum Effect {
    Arm,
    Save(Box<Field>),
}

impl Renames {
    fn field(&self) -> Option<&Field> {
        match &self.edit {
            Edit::Idle => None,
            Edit::Arming { at, .. } | Edit::Editing { at } => Some(at),
        }
    }

    fn field_mut(&mut self) -> Option<&mut Field> {
        match &mut self.edit {
            Edit::Idle => None,
            Edit::Arming { at, .. } | Edit::Editing { at } => Some(at),
        }
    }

    pub(crate) fn on_typed_field_mut(&mut self) -> Option<&mut TextEdit> {
        let _ = self.step(Event::Typed);
        self.field_mut().map(|f| &mut f.field)
    }

    fn needs_poll(&self) -> bool {
        !matches!(&self.edit, Edit::Idle) && !matches!(&self.edit, Edit::Editing { at } if at.field.focused)
    }

    fn step(&mut self, event: Event) -> Effects<Effect> {
        match (std::mem::take(&mut self.edit), event) {
            (Edit::Idle, Event::Start { ws, id, title }) => {
                let mut field = TextEdit::new(&title);
                field.set_selection(0, field.text.len());
                field.focused = true;
                self.edit = Edit::Arming { at: Field { ws, id, field }, attempt: self.seq.next(), edited: false };
                Effects::one(Effect::Arm)
            }
            (Edit::Arming { at, attempt, .. }, Event::Armed { attempt: a }) if attempt == a => {
                self.edit = Edit::Editing { at };
                Effects::none()
            }
            (Edit::Arming { at, attempt, .. }, Event::Typed) => {
                self.edit = Edit::Arming { at, attempt, edited: true };
                Effects::none()
            }
            (edit @ Edit::Arming { .. }, Event::Blur) => {
                self.edit = edit;
                Effects::none()
            }
            (Edit::Arming { .. } | Edit::Editing { .. }, Event::Cancel) => Effects::none(),
            (Edit::Arming { at, .. } | Edit::Editing { at }, Event::Submit | Event::Blur) => {
                Effects::one(Effect::Save(Box::new(at)))
            }
            (edit, _) => {
                self.edit = edit;
                Effects::none()
            }
        }
    }
}

pub fn start(host: &mut dyn TerminalSurfaceHost, id: &str, _source: Source, tx: &mut Tx) {
    let Some(sid) = host.active_session_id().map(str::to_owned) else { return };
    let ws = ops::terminal_workspace_key_for_session(host, &sid);
    let Some(title) = host
        .terminal()
        .workspaces
        .get(&ws)
        .and_then(|w| w.tabs.iter().find(|t| t.id == id))
        .map(|t| t.title.clone())
    else {
        return;
    };
    let effects = host.terminal_mut().renaming.step(Event::Start { ws, id: id.to_owned(), title });
    run(host, effects, tx);
}

pub fn menu(host: &mut dyn TerminalSurfaceHost, id: &str, press: PointerPress, tx: &mut Tx) {
    tx.instant();
    let spec = ContextMenuSpec {
        label: t!("plugin.terminal.tab.title"),
        entries: vec![
            ContextMenuEntry::Item { id: "rename", label: t!("common.rename"), enabled: true },
            ContextMenuEntry::Item { id: "close", label: t!("common.close"), enabled: true },
        ],
    };
    let id = id.to_owned();
    host.open_context_menu(
        spec,
        press,
        tx,
        Box::new(move |host, pick, tx| match pick {
            Some("rename") => start(host, &id, Source::Menu, tx),
            Some("close") => close(host, &id, tx),
            _ => {}
        }),
    );
}

fn close(host: &mut dyn TerminalSurfaceHost, id: &str, tx: &mut Tx) {
    let ws = host
        .terminal()
        .workspaces
        .iter()
        .find(|(_, w)| w.tabs.iter().any(|t| t.id == id))
        .map(|(k, _)| k.clone());
    match ws {
        Some(ws) => ops::close_terminal_tab(host, &ws, id, tx),
        None => host.close_side_tab(&panel_key(id), tx),
    }
}

pub fn stamp(host: &dyn TerminalSurfaceHost, h: &mut impl Hasher) {
    host.terminal().renaming.field().map(|r| (&r.id, &r.field)).hash(h);
}

fn on_submit(host: &mut dyn TerminalSurfaceHost, tx: &mut Tx) {
    let effects = host.terminal_mut().renaming.step(Event::Submit);
    run(host, effects, tx);
}

fn on_key(host: &mut dyn TerminalSurfaceHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key != Key::Escape {
        return false;
    }
    tx.instant();
    let _ = host.terminal_mut().renaming.step(Event::Cancel);
    true
}

pub fn field<H: TerminalSurfaceHost + 'static>(s: &H, p: &Pal, id: &str) -> Option<El> {
    let r = s.terminal().renaming.field().filter(|r| r.id == id)?;
    Some(
        field_shell(p, &r.field, s.spellcheck())
            .on_edit(|s: &mut H| s.terminal_mut().rename_field_on_edit())
            .on_submit(|s: &mut H, tx: &mut Tx| on_submit(s, tx))
            .on_key(|s: &mut H, ev: &KeyEvent, tx: &mut Tx| on_key(s, ev, tx)),
    )
}

fn field_shell(p: &Pal, edit: &TextEdit, spellcheck: bool) -> El {
    opencode_ui::style::field(edit, UI)
        .key("terminal-rename")
        .label_static(t!("common.rename"))
        .spellcheck(spellcheck)
        .single_line()
        .pin(Some(20.0), Some(0.0), Some(0.0), Some(0.0))
        .px(4.0)
        .radius(4.0)
        .fill(p.layer1)
        .color(p.text)
        .caret(p.text, p.selection)
        .selection_style(p.field_selection)
}

pub fn poll(host: &mut dyn TerminalSurfaceHost, tx: &mut Tx) -> bool {
    if !host.terminal().renaming.needs_poll() {
        return false;
    }
    let event = match &mut host.terminal_mut().renaming.edit {
        Edit::Arming { at, attempt, edited } => {
            if !at.field.focused {
                at.field.focused = true;
                if !*edited {
                    at.field.set_selection(0, at.field.text.len());
                }
            }
            Event::Armed { attempt: *attempt }
        }
        Edit::Editing { at } if !at.field.focused => Event::Blur,
        Edit::Idle | Edit::Editing { .. } => return false,
    };
    let effects = host.terminal_mut().renaming.step(event);
    run(host, effects, tx);
    true
}

fn run(host: &mut dyn TerminalSurfaceHost, effects: Effects<Effect>, tx: &mut Tx) {
    for effect in effects {
        match effect {
            Effect::Arm => {
                tx.instant();
                tx.wake_after(std::time::Duration::ZERO);
            }
            Effect::Save(at) => save(host, *at, tx),
        }
    }
}

fn save(host: &mut dyn TerminalSurfaceHost, r: Field, tx: &mut Tx) {
    tx.instant();
    let typed = r.field.text.trim().to_owned();
    let title = (!typed.is_empty()).then_some(typed);
    let before = {
        let Some(tab) = ops::terminal_tab_mut(host, &r.ws, &r.id) else { return };
        if title.as_deref() == Some(tab.title.as_str()) || (title.is_none() && !tab.custom_title) {
            return;
        }
        let before = (tab.title.clone(), tab.custom_title);
        if let Some(t) = &title {
            tab.title = t.clone();
            tab.custom_title = true;
        }
        before
    };
    if ops::live_terminals(host).is_none() {
        return;
    }
    let attempt = {
        let renaming = &mut host.terminal_mut().renaming;
        let attempt = renaming.seq.next();
        let before = renaming.saving.get(&r.id).map_or(before, |(_, b)| b.clone());
        renaming.saving.insert(r.id.clone(), (attempt, before));
        attempt
    };
    host.spawn_job(TerminalJob::Rename { ws: r.ws, pty_id: r.id, title, attempt });
}

pub(crate) fn apply_rename_reply(
    host: &mut dyn TerminalSurfaceHost,
    ws: &str,
    id: &str,
    attempt: Attempt,
    answer: Result<PersistentPtyInfo, String>,
    tx: &mut Tx,
) {
    if host.terminal().renaming.saving.get(id).is_none_or(|(a, _)| *a != attempt) {
        return;
    }
    let Some((_, before)) = host.terminal_mut().renaming.saving.remove(id) else { return };
    tx.instant();
    let failed = {
        let Some(tab) = ops::terminal_tab_mut(host, ws, id) else { return };
        match answer {
            Ok(info) => {
                tab.title = info.title;
                tab.custom_title = info.user_title.is_some();
                None
            }
            Err(e) => {
                (tab.title, tab.custom_title) = before;
                Some(e)
            }
        }
    };
    if let Some(e) = failed {
        host.toast_fail(t!("plugin.terminal.rename.failed").to_owned(), e);
    }
    persist::queue_terminal_save(host);
}