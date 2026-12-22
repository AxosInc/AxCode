
use std::collections::HashMap;

use rune::TextEdit;
use rune::machine::Effects;

use crate::quote::comment::Field;

pub type Range = opencode_code_view::notes::LineRange;

#[derive(Clone, Debug)]
pub struct Draft {
    pub text: TextEdit,
    pub original: String,
    pub field: Field,
    pub height: Option<f32>,
    pub grip: Grip,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Grip {
    #[default]
    Idle,
    Dragging { from: f32 },
}

pub enum GripEvent {
    Down { height: f32 },
    Move { dy: f32 },
    Up,
}

impl Draft {
    fn new(original: &str) -> Draft {
        let mut text = TextEdit::new(original);
        text.focused = true;
        Draft { text, original: original.to_owned(), field: Field::default(), height: None, grip: Grip::Idle }
    }

    fn discards(&self) -> Option<String> {
        let words = self.text.text.trim();
        (words != self.original.trim() && words.chars().count() >= KEEP_CHARS).then(|| words.to_owned())
    }

    pub fn grip(&mut self, event: GripEvent, min: f32) {
        match (self.grip, event) {
            (_, GripEvent::Down { height }) => self.grip = Grip::Dragging { from: height },
            (Grip::Dragging { from }, GripEvent::Move { dy }) => self.height = Some((from + dy).max(min)),
            (_, GripEvent::Up) => self.grip = Grip::Idle,
            (Grip::Idle, GripEvent::Move { .. }) => {}
        }
    }

    fn holds_text(&self) -> bool {
        !self.text.text.trim().is_empty()
    }
}

#[derive(Clone, Debug, Default)]
pub enum Mode {
    #[default]
    Idle,
    Selecting { range: Range },
    Drafting { range: Range, draft: Draft },
    Viewing { id: String, range: Range },
    Editing { id: String, range: Range, draft: Draft },
}

#[derive(Clone, Debug)]
pub enum Event {
    LineSelected(Option<Range>),
    SelectionEnded(Option<Range>),
    DraftOpened(Range),
    DraftCancelled,
    DraftSubmitted { send: bool },
    CommentHovered(Range),
    CommentToggled { id: String, range: Range },
    CommentFocused { id: String, range: Range },
    CommentDeleted { id: String },
    EditOpened { id: String, range: Range, text: String },
    EditCancelled,
    EditSubmitted { send: bool },
    PassiveCleared,
    Reset,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Sync(Option<Range>),
    SubmitDraft { comment: String, selection: Range, send: bool },
    SubmitEdit { id: String, comment: String, selection: Range, send: bool },
    Delete { id: String },
    Discarded { comment: String, selection: Range, edit: Option<String> },
}

const KEEP_CHARS: usize = 12;

pub struct Step {
    pub effects: Effects<Effect>,
    pub changed: bool,
}

impl Mode {
    pub fn selected(&self) -> Option<Range> {
        match self {
            Mode::Idle => None,
            Mode::Selecting { range } | Mode::Drafting { range, .. } | Mode::Viewing { range, .. } | Mode::Editing { range, .. } => Some(*range),
        }
    }

    pub fn draft_range(&self) -> Option<Range> {
        match self {
            Mode::Drafting { range, .. } => Some(*range),
            _ => None,
        }
    }

    pub fn gutter_selected(&self) -> Option<Range> {
        match self {
            Mode::Selecting { range } | Mode::Drafting { range, .. } => Some(*range),
            _ => None,
        }
    }

    pub fn opened(&self, id: &str) -> bool {
        matches!(self, Mode::Viewing { id: i, .. } | Mode::Editing { id: i, .. } if i == id)
    }

    pub fn editing(&self, id: &str) -> Option<&Draft> {
        match self {
            Mode::Editing { id: i, draft, .. } if i == id => Some(draft),
            _ => None,
        }
    }

    pub fn draft(&self) -> Option<&Draft> {
        match self {
            Mode::Drafting { draft, .. } | Mode::Editing { draft, .. } => Some(draft),
            _ => None,
        }
    }

    pub fn draft_mut(&mut self) -> Option<&mut Draft> {
        match self {
            Mode::Drafting { draft, .. } | Mode::Editing { draft, .. } => Some(draft),
            _ => None,
        }
    }

    fn range_mut(&mut self) -> Option<&mut Range> {
        match self {
            Mode::Idle => None,
            Mode::Selecting { range } | Mode::Drafting { range, .. } | Mode::Viewing { range, .. } | Mode::Editing { range, .. } => Some(range),
        }
    }

    fn holds_text(&self) -> bool {
        match self {
            Mode::Editing { .. } => true,
            Mode::Drafting { draft, .. } => draft.holds_text(),
            _ => false,
        }
    }

    fn is_idle(&self) -> bool {
        matches!(self, Mode::Idle)
    }
}

pub fn step(mode: &mut Mode, event: Event) -> Step {
    match event {
        Event::LineSelected(None) | Event::SelectionEnded(None) => clear(mode),
        Event::LineSelected(Some(r)) => {
            if mode.selected().is_some_and(|s| s.same(r)) {
                return stay();
            }
            match std::mem::take(mode) {
                editing @ Mode::Editing { .. } => {
                    *mode = editing;
                    restore(mode, Some(r))
                }
                Mode::Drafting { draft, .. } => enter(mode, Mode::Drafting { range: r, draft }),
                _ => enter(mode, Mode::Selecting { range: r }),
            }
        }
        Event::SelectionEnded(Some(r)) => {
            if matches!(mode, Mode::Editing { .. }) {
                return restore(mode, Some(r));
            }
            open_draft(mode, r)
        }
        Event::DraftOpened(r) => open_draft(mode, r),
        Event::DraftCancelled => {
            let Mode::Drafting { range, draft } = &*mode else { return stay() };
            let discarded = draft.discards().map(|comment| Effect::Discarded { comment, selection: *range, edit: None });
            let mut s = enter(mode, Mode::Idle);
            s.effects.extend(discarded);
            s
        }
        Event::DraftSubmitted { send } => {
            let Mode::Drafting { range, draft } = &*mode else { return stay() };
            let comment = draft.text.text.trim().to_owned();
            if comment.is_empty() {
                return stay();
            }
            let selection = *range;
            let mut s = enter(mode, Mode::Idle);
            s.effects.push(Effect::SubmitDraft { comment, selection, send });
            s
        }
        Event::CommentHovered(r) => match mode {
            Mode::Idle => enter(mode, Mode::Selecting { range: r }),
            Mode::Selecting { range } if range.same(r) => stay(),
            Mode::Selecting { .. } => enter(mode, Mode::Selecting { range: r }),
            _ => stay(),
        },
        Event::CommentToggled { id, range } => {
            if mode.holds_text() {
                return stay();
            }
            if matches!(mode, Mode::Viewing { id: i, .. } if *i == id) {
                return enter(mode, Mode::Idle);
            }
            enter(mode, Mode::Viewing { id, range })
        }
        Event::CommentFocused { id, range } => {
            if mode.holds_text() {
                return stay();
            }
            if matches!(mode, Mode::Viewing { id: i, range: r } if *i == id && r.same(range)) {
                return stay();
            }
            enter(mode, Mode::Viewing { id, range })
        }
        Event::CommentDeleted { id } => {
            let effect = Effect::Delete { id: id.clone() };
            if mode.opened(&id) {
                let mut s = enter(mode, Mode::Idle);
                s.effects.push(effect);
                return s;
            }
            Step { effects: Effects::one(effect), changed: false }
        }
        Event::EditOpened { id, range, text } => {
            if mode.holds_text() {
                return stay();
            }
            enter(mode, Mode::Editing { id, range, draft: Draft::new(&text) })
        }
        Event::EditCancelled => {
            let Mode::Editing { id, range, draft } = &*mode else { return stay() };
            let discarded = draft.discards().map(|comment| Effect::Discarded { comment, selection: *range, edit: Some(id.clone()) });
            let mut s = enter(mode, Mode::Idle);
            s.effects.extend(discarded);
            s
        }
        Event::EditSubmitted { send } => {
            let Mode::Editing { id, range, draft } = &*mode else { return stay() };
            let comment = draft.text.text.trim().to_owned();
            if comment.is_empty() {
                return stay();
            }
            let (id, selection) = (id.clone(), *range);
            let mut s = enter(mode, Mode::Idle);
            s.effects.push(Effect::SubmitEdit { id, comment, selection, send });
            s
        }
        Event::PassiveCleared => {
            if !matches!(mode, Mode::Selecting { .. } | Mode::Viewing { .. }) {
                return stay();
            }
            *mode = Mode::Idle;
            Step { effects: Effects::none(), changed: true }
        }
        Event::Reset => {
            if mode.is_idle() {
                return stay();
            }
            *mode = Mode::Idle;
            Step { effects: Effects::none(), changed: true }
        }
    }
}

pub fn step_files(modes: &mut HashMap<String, Mode>, file: &str, event: Event) -> Effects<Effect> {
    let mut mode = modes.remove(file).unwrap_or_default();
    let s = step(&mut mode, event);
    if s.changed {
        let idle = mode.is_idle();
        modes.retain(|_, m| idle || matches!(m, Mode::Drafting { .. } | Mode::Editing { .. }));
    }
    if !mode.is_idle() {
        modes.insert(file.to_owned(), mode);
    }
    s.effects
}

fn open_draft(mode: &mut Mode, r: Range) -> Step {
    match mode {
        Mode::Editing { .. } => stay(),
        Mode::Drafting { range, .. } if range.same(r) => stay(),
        Mode::Drafting { .. } => {
            if let Mode::Drafting { draft, .. } = std::mem::take(mode) {
                enter(mode, Mode::Drafting { range: r, draft })
            } else {
                stay()
            }
        }
        _ => enter(mode, Mode::Drafting { range: r, draft: Draft::new("") }),
    }
}

fn clear(mode: &mut Mode) -> Step {
    if mode.is_idle() {
        return stay();
    }
    if mode.holds_text() {
        return restore(mode, None);
    }
    enter(mode, Mode::Idle)
}

fn restore(mode: &mut Mode, r: Option<Range>) -> Step {
    let held = mode.selected();
    if r.zip(held).is_some_and(|(r, h)| h.same(r)) {
        return stay();
    }
    if let (Some(range), Some(h)) = (mode.range_mut(), held) {
        *range = h;
    }
    Step { effects: Effects::one(Effect::Sync(held)), changed: true }
}

fn enter(mode: &mut Mode, next: Mode) -> Step {
    let sync = next.selected();
    *mode = next;
    Step { effects: Effects::one(Effect::Sync(sync)), changed: true }
}

fn stay() -> Step {
    Step { effects: Effects::none(), changed: false }
}