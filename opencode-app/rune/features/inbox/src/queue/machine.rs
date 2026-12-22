
use opencode_kit::client::PathAttachment;
use opencode_kit::model::{Attachment, Delivery, InboxItem};
use opencode_kit::wire_error::{WireError, WireKind};
use rune::machine::{Attempt, Effects, Seq};
use opencode_ui::prompt_history::Entry;

pub use super::view::Row;
use super::view::RowLabel;

pub const MUTATION_TIMEOUT_SECS: f64 = 60.0;
pub const GONE_SECS: f64 = 30.0;
pub const UNDO_DOUBT_SECS: f64 = 60.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub entry: Entry,
    pub caret: usize,
    pub files: Vec<Attachment>,
    pub paths: Vec<PathAttachment>,
    pub shell: bool,
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        self.entry.text.trim().is_empty() && self.files.is_empty() && self.paths.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub id: String,
    pub loaded: Draft,
    pub stash: Draft,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditOp {
    pub original: String,
    pub delivery: Delivery,
    pub prompt: Draft,
    pub admission: serde_json::Value,
    pub text: String,
    pub files: usize,
    pub moved: Vec<(String, String)>,
    pub admitted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ReorderKind {
    Exact(Vec<String>),
    First { id: String, after: Vec<String> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Operation {
    Steer { id: String },
    Remove { id: String },
    Undo { id: String, text: String, files: Vec<Attachment> },
    Requeue { id: String },
    Delete { id: String },
    Edit(Box<EditOp>),
    First { id: String, after: Vec<String> },
    Reorder { kind: ReorderKind, rows: Vec<Row>, moved: Vec<(String, String)> },
}

impl Operation {
    pub fn id(&self) -> &str {
        match self {
            Operation::Steer { id }
            | Operation::Remove { id }
            | Operation::Undo { id, .. }
            | Operation::Requeue { id }
            | Operation::Delete { id }
            | Operation::First { id, .. } => id,
            Operation::Edit(e) => &e.original,
            Operation::Reorder { .. } => "",
        }
    }

    fn hides(&self) -> bool {
        matches!(self, Operation::Steer { .. } | Operation::Remove { .. })
    }

    fn concurrent(&self) -> bool {
        !matches!(self, Operation::Undo { .. } | Operation::First { .. } | Operation::Reorder { .. })
    }

    fn bounded(&self) -> bool {
        true
    }

    fn moved(&self) -> &[(String, String)] {
        match self {
            Operation::Edit(e) => &e.moved,
            Operation::Reorder { moved, .. } => moved,
            _ => &[],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Active {
    pub attempt: Attempt,
    pub operation: Operation,
    due: Option<f64>,
}



#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    Editing { edit: Edit },
    Mutating { active: Active, pending: Vec<Operation> },
    EditingWhileMutating { edit: Edit, active: Active, pending: Vec<Operation> },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Running,
    Committed,
    Settled,
}

#[derive(Clone, Debug, Default)]
pub struct Queue {
    pub state: State,
    gone: Vec<(String, f64)>,
    moved: Vec<(String, String)>,
    doubt: Option<Undone>,
    seq: Seq,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Undone {
    pub id: String,
    text: String,
    files: Vec<Attachment>,
    expiry: f64,
}

pub enum Event {
    Synced { ids: Vec<String>, delivered: bool, show: Option<String> },
    EditStart { id: String, reverted: bool, draft: Draft, loaded: Draft },
    EditCancel,
    EditConfirm { delivery: Delivery, reverted: bool, prompt: Draft, admission: serde_json::Value, ids: Vec<String>, now: f64 },
    ReorderRequested { ids: Vec<String>, reverted: bool, rows: Vec<Row>, now: f64 },
    FirstRequested { id: String, after: Vec<String>, reverted: bool, force: bool, now: f64 },
    SteerFirstRequested { now: f64 },
    Requested { operation: Operation, now: f64 },
    UndoRequested { id: String, text: String, files: Vec<Attachment>, shell: bool, now: f64 },
    Moved { attempt: Attempt, moved: Vec<(String, String)> },
    Admitted { attempt: Attempt },
    Succeeded { attempt: Attempt, now: f64 },
    Failed { attempt: Attempt, hidden: Vec<String>, why: Option<WireError>, now: f64 },
    Tick { now: f64, stage: Stage, hidden: Vec<String> },
    Leave,
}

struct Confirm {
    delivery: Delivery,
    reverted: bool,
    prompt: Draft,
    admission: serde_json::Value,
    ids: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    Load(Draft),
    Restore { stash: Draft, focus: bool, keep: Option<Draft> },
    Merge { text: String, files: Vec<Attachment>, paths: Vec<PathAttachment> },
    Run { attempt: Attempt, operation: Operation },
    Abort { attempt: Attempt },
    Failed(Option<WireError>),
    Reverted,
    UndoShell,
}

impl Queue {
    pub fn busy(&self) -> bool {
        self.active().is_some()
    }

    pub fn doubted(&self) -> Option<&str> {
        self.doubt.as_ref().map(|d| d.id.as_str())
    }

    pub fn editing(&self) -> Option<&str> {
        self.edit().map(|e| e.id.as_str())
    }

    pub fn edit(&self) -> Option<&Edit> {
        match &self.state {
            State::Editing { edit } | State::EditingWhileMutating { edit, .. } => Some(edit),
            _ => None,
        }
    }

    pub fn undoing(&self) -> bool {
        matches!(&self.state, State::Mutating { active: Active { operation: Operation::Undo { .. }, .. }, .. })
    }

    pub fn acting(&self, id: &str) -> bool {
        self.operations().any(|o| o.id() == id)
    }

    fn active(&self) -> Option<&Active> {
        match &self.state {
            State::Mutating { active, .. } | State::EditingWhileMutating { active, .. } => Some(active),
            _ => None,
        }
    }

    pub fn running(&self) -> Option<(Attempt, &Operation)> {
        self.active().map(|a| (a.attempt, &a.operation))
    }

    pub fn due(&self) -> Option<f64> {
        self.gone.iter().map(|(_, e)| *e).chain(self.active().and_then(|a| a.due)).chain(self.doubt.as_ref().map(|d| d.expiry)).reduce(f64::min)
    }

    fn operations(&self) -> impl Iterator<Item = &Operation> {
        let (active, pending) = match &self.state {
            State::Mutating { active, pending } | State::EditingWhileMutating { active, pending, .. } => (Some(&active.operation), pending.as_slice()),
            _ => (None, &[][..]),
        };
        active.into_iter().chain(pending)
    }

    pub fn moved(&self) -> Vec<(String, String)> {
        let mut out = self.moved.clone();
        if let Some(a) = self.active() {
            out.extend(a.operation.moved().iter().cloned());
        }
        out
    }

    pub fn origin(&self, id: &str) -> String {
        let moved = self.moved();
        let mut at = id.to_owned();
        for _ in 0..moved.len() {
            match moved.iter().find(|(_, next)| *next == at) {
                Some((old, _)) => at.clone_from(old),
                None => break,
            }
        }
        at
    }

    pub fn rows(&self, items: &[&InboxItem], label: impl Fn(&InboxItem) -> RowLabel) -> Vec<Row> {
        let operations: Vec<&Operation> = self.operations().collect();
        let hidden: Vec<&str> = self.gone.iter().map(|(g, _)| g.as_str()).chain(operations.iter().filter(|o| o.hides()).map(|o| o.id())).collect();
        let edits: Vec<&EditOp> = operations.iter().filter_map(|o| if let Operation::Edit(e) = o { Some(&**e) } else { None }).collect();
        let queued: Vec<&&InboxItem> = items.iter().filter(|i| !hidden.contains(&i.id.as_str())).collect();
        let listed = |id: &str| queued.iter().any(|i| i.id == id);
        let moves: Vec<&(String, String)> = edits.iter().flat_map(|e| e.moved.iter()).collect();
        let rows: Vec<Row> = queued
            .iter()
            .filter_map(|item| {
                let id = item.id.as_str();
                if moves.iter().any(|(old, next)| next == id && listed(old)) {
                    return None;
                }
                if edits.iter().any(|e| e.original == id && e.admitted && e.delivery == Delivery::Steer) {
                    return None;
                }
                let edit = edits.iter().rev().find(|e| e.original == id || e.moved.iter().any(|(o, n)| *o == e.original && n == id));
                let l = edit.map_or_else(
                    || label(item),
                    |e| {
                        let base = label(item);
                        let quotes = if e.text.is_empty() { 0 } else { base.quotes + usize::from(base.preview.is_some()) };
                        RowLabel { text: e.text.clone(), preview: None, quotes, files: e.files }
                    },
                );
                Some(l.into_row(id.to_owned(), moves.iter().any(|(old, next)| old == id || next == id)))
            })
            .collect();
        match self.active().map(|a| &a.operation) {
            Some(Operation::Undo { id, .. }) => rows.into_iter().map(|r| Row { pending: r.pending || r.id == *id, ..r }).collect(),
            Some(Operation::Reorder { rows: kept, moved, .. }) => {
                let covered = |id: &str| kept.iter().any(|r| r.id == id) || moved.iter().any(|(_, n)| n == id);
                kept.iter().filter(|r| !hidden.contains(&r.id.as_str())).cloned().chain(rows.into_iter().filter(|r| !covered(&r.id))).collect()
            }
            _ => rows,
        }
    }

    pub fn base_rows(&self, items: &[&InboxItem], label: impl Fn(&InboxItem) -> RowLabel) -> Vec<Row> {
        items
            .iter()
            .filter(|i| !self.gone.iter().any(|(g, _)| g == &i.id))
            .map(|item| label(item).into_row(item.id.clone(), false))
            .collect()
    }

    pub fn step(&mut self, event: Event, rows: &[Row], base_rows: &[Row]) -> Effects<Effect> {
        match event {
            Event::Synced { ids, delivered, show } => {
                let mut effects = self.synced(&ids, show.as_deref());
                if let Some(d) = self.doubt.take_if(|d| !ids.contains(&d.id))
                    && !delivered
                {
                    effects.push(Effect::Merge { text: d.text, files: d.files, paths: Vec::new() });
                }
                effects
            }
            Event::EditStart { id, reverted, draft, loaded } => self.start_edit(id, reverted, draft, loaded, rows),
            Event::EditCancel => match self.close_edit() {
                Some(edit) => Effects::one(Effect::Restore { stash: edit.stash, focus: true, keep: None }),
                None => Effects::none(),
            },
            Event::Leave => match self.close_edit() {
                Some(edit) => Effects::one(Effect::Restore { stash: edit.stash, focus: false, keep: None }),
                None => Effects::none(),
            },
            Event::EditConfirm { delivery, reverted, prompt, admission, ids, now } => self.confirm(Confirm { delivery, reverted, prompt, admission, ids }, rows, base_rows, now),
            Event::ReorderRequested { ids, reverted, rows: current, now } => self.reorder(ids, reverted, current, base_rows, now),
            Event::FirstRequested { id, after, reverted, force, now } => self.first(id, after, reverted, force, rows, base_rows, now),
            Event::SteerFirstRequested { now } => self.steer_first(rows, base_rows, now),
            Event::Requested { operation, now } => self.request(operation, rows, base_rows, now),
            Event::UndoRequested { id, text, files, shell, now } => {
                if !matches!(self.state, State::Idle) || !rows.iter().any(|r| r.id == id && !r.pending) {
                    return Effects::none();
                }
                if shell {
                    return Effects::one(Effect::UndoShell);
                }
                self.enqueue(Operation::Undo { id, text, files }, base_rows, now)
            }
            Event::Moved { attempt, moved } => {
                if let Some(Operation::Edit(e)) = self.current_mut(attempt) {
                    e.moved = moved;
                } else if let Some(Operation::Reorder { moved: m, .. }) = self.current_mut(attempt) {
                    *m = moved;
                }
                Effects::none()
            }
            Event::Admitted { attempt } => {
                if let Some(Operation::Edit(e)) = self.current_mut(attempt) {
                    e.admitted = true;
                }
                Effects::none()
            }
            Event::Succeeded { attempt, now } => self.succeeded(attempt, base_rows, now),
            Event::Failed { attempt, hidden, why, now } => self.failed(attempt, hidden, why, base_rows, now),
            Event::Tick { now, stage, hidden } => {
                self.gone.retain(|(_, expiry)| *expiry > now);
                self.doubt.take_if(|d| d.expiry <= now);
                let Some(attempt) = self.active().filter(|a| a.due.is_some_and(|d| now + 1e-9 >= d)).map(|a| a.attempt) else { return Effects::none() };
                if stage == Stage::Committed {
                    if let State::Mutating { active, .. } | State::EditingWhileMutating { active, .. } = &mut self.state {
                        active.due = None;
                    }
                    return Effects::none();
                }
                let mut effects = Effects::one(Effect::Abort { attempt });
                effects.extend(if stage == Stage::Settled {
                    self.succeeded(attempt, base_rows, now)
                } else {
                    self.failed(attempt, hidden, Some(WireError::new("", "", WireKind::TimedOut)), base_rows, now)
                });
                effects
            }
        }
    }

    fn current_mut(&mut self, attempt: Attempt) -> Option<&mut Operation> {
        match &mut self.state {
            State::Mutating { active, .. } | State::EditingWhileMutating { active, .. } if active.attempt == attempt => Some(&mut active.operation),
            _ => None,
        }
    }

    fn synced(&mut self, ids: &[String], show: Option<&str>) -> Effects<Effect> {
        self.gone.retain(|(g, _)| ids.contains(g) && show != Some(g.as_str()));
        let chains = self.moved();
        let reaches = |start: &str| {
            let mut at = start;
            for _ in 0..chains.len() {
                match chains.iter().find(|(o, _)| o == at) {
                    Some((_, next)) if ids.contains(next) => return true,
                    Some((_, next)) => at = next,
                    None => return false,
                }
            }
            false
        };
        let kept: Vec<(String, String)> = self.moved.iter().filter(|(_, next)| ids.contains(next) || reaches(next)).cloned().collect();
        self.moved = kept;
        let Some(edit) = self.edit().filter(|e| !ids.contains(&e.id)) else { return Effects::none() };
        let keep = Some(edit.loaded.clone());
        let Some(edit) = self.close_edit() else { return Effects::none() };
        Effects::one(Effect::Restore { stash: edit.stash, focus: true, keep })
    }

    fn start_edit(&mut self, id: String, reverted: bool, draft: Draft, loaded: Draft, rows: &[Row]) -> Effects<Effect> {
        if self.active().is_some_and(|a| !a.operation.concurrent()) || !rows.iter().any(|r| r.id == id && !r.pending) {
            return Effects::none();
        }
        if reverted {
            return Effects::one(Effect::Reverted);
        }
        if self.editing() == Some(id.as_str()) {
            return Effects::none();
        }
        let stash = self.edit().map_or(draft, |e| e.stash.clone());
        let edit = Edit { id, loaded: loaded.clone(), stash };
        self.state = match std::mem::take(&mut self.state) {
            State::Idle | State::Editing { .. } => State::Editing { edit },
            State::Mutating { active, pending } | State::EditingWhileMutating { active, pending, .. } => State::EditingWhileMutating { edit, active, pending },
        };
        Effects::one(Effect::Load(loaded))
    }

    fn close_edit(&mut self) -> Option<Edit> {
        let (edit, next) = match std::mem::take(&mut self.state) {
            State::Editing { edit } => (edit, State::Idle),
            State::EditingWhileMutating { edit, active, pending } => (edit, State::Mutating { active, pending }),
            other => {
                self.state = other;
                return None;
            }
        };
        self.state = next;
        Some(edit)
    }

    fn confirm(&mut self, c: Confirm, rows: &[Row], base_rows: &[Row], now: f64) -> Effects<Effect> {
        let Confirm { delivery, reverted, prompt, admission, ids } = c;
        let Some(edit) = self.edit().cloned() else { return Effects::none() };
        if reverted {
            return Effects::one(Effect::Reverted);
        }
        self.close_edit();
        let mut effects = Effects::one(Effect::Restore { stash: edit.stash.clone(), focus: true, keep: None });
        if prompt.is_empty() {
            return effects;
        }
        let pristine = prompt.entry.text.trim() == edit.loaded.entry.text.trim() && prompt.files == edit.loaded.files && prompt.paths == edit.loaded.paths;
        if pristine && delivery == Delivery::Queue {
            return effects;
        }
        if pristine {
            effects.extend(self.enqueue(Operation::Steer { id: edit.id }, base_rows, now));
            return effects;
        }
        let position = rows.iter().position(|r| r.id == edit.id);
        let after: Vec<&Row> = match (delivery, position) {
            (Delivery::Queue, Some(at)) => rows[at + 1..].iter().collect(),
            _ => Vec::new(),
        };
        let moved = std::iter::once(edit.id.clone()).chain(after.iter().map(|r| r.id.clone())).zip(ids).collect();
        let text = prompt.entry.text.trim().to_owned();
        let files = prompt.files.len() + prompt.paths.len();
        let op = EditOp { original: edit.id, delivery, prompt, admission, text, files, moved, admitted: false };
        effects.extend(self.enqueue(Operation::Edit(Box::new(op)), base_rows, now));
        effects
    }

    fn reorder(&mut self, ids: Vec<String>, reverted: bool, current: Vec<Row>, base_rows: &[Row], now: f64) -> Effects<Effect> {
        if !matches!(self.state, State::Idle | State::Editing { .. }) {
            return Effects::none();
        }
        if reverted {
            return Effects::one(Effect::Reverted);
        }
        let rows: Vec<Row> = ids.iter().filter_map(|id| current.iter().find(|r| r.id == *id).cloned()).collect();
        if rows.is_empty() {
            return Effects::none();
        }
        self.enqueue(Operation::Reorder { kind: ReorderKind::Exact(ids), rows, moved: Vec::new() }, base_rows, now)
    }

    fn first(&mut self, id: String, after: Vec<String>, reverted: bool, force: bool, rows: &[Row], base_rows: &[Row], now: f64) -> Effects<Effect> {
        if reverted {
            return Effects::one(Effect::Reverted);
        }
        if !force {
            let Some(pos) = rows.iter().position(|r| r.id == id) else { return Effects::none() };
            let target = after_index(rows, &id, &after);
            if pos == target {
                return Effects::none();
            }
        }
        self.enqueue(Operation::First { id, after }, base_rows, now)
    }

    fn steer_first(&mut self, rows: &[Row], base_rows: &[Row], now: f64) -> Effects<Effect> {
        if !matches!(self.state, State::Idle) {
            return Effects::none();
        }
        match rows.first().filter(|r| !r.pending) {
            Some(first) => self.request(Operation::Steer { id: first.id.clone() }, rows, base_rows, now),
            None => Effects::none(),
        }
    }

    fn request(&mut self, operation: Operation, rows: &[Row], base_rows: &[Row], now: f64) -> Effects<Effect> {
        let strip = matches!(operation, Operation::Steer { .. } | Operation::Remove { .. });
        if (strip && (!rows.iter().any(|r| r.id == operation.id() && !r.pending) || self.gone.iter().any(|(g, _)| g == operation.id()))) || self.acting(operation.id()) {
            return Effects::none();
        }
        let mut effects = Effects::none();
        if self.editing() == Some(operation.id())
            && let Some(edit) = self.close_edit()
        {
            effects.push(Effect::Restore { stash: edit.stash, focus: true, keep: None });
        }
        effects.extend(self.enqueue(operation, base_rows, now));
        effects
    }

    fn enqueue(&mut self, operation: Operation, base_rows: &[Row], now: f64) -> Effects<Effect> {
        match &mut self.state {
            State::Mutating { pending, .. } | State::EditingWhileMutating { pending, .. } => {
                pending.push(operation);
                Effects::none()
            }
            State::Idle | State::Editing { .. } => self.start(operation, Vec::new(), base_rows, now),
        }
    }

    fn start(&mut self, operation: Operation, pending: Vec<Operation>, base_rows: &[Row], now: f64) -> Effects<Effect> {
        let operation = activate(operation, base_rows);
        self.doubt.take_if(|d| d.id == operation.id());
        let attempt = self.seq.next();
        let due = operation.bounded().then_some(now + MUTATION_TIMEOUT_SECS);
        let concurrent = operation.concurrent();
        let active = Active { attempt, operation: operation.clone(), due };
        let mut effects = Effects::none();
        self.state = match std::mem::take(&mut self.state) {
            State::Editing { edit } | State::EditingWhileMutating { edit, .. } if concurrent => {
                State::EditingWhileMutating { edit, active, pending }
            }
            State::Editing { edit } | State::EditingWhileMutating { edit, .. } => {
                effects.push(Effect::Restore { stash: edit.stash, focus: true, keep: Some(edit.loaded) });
                State::Mutating { active, pending }
            }
            State::Idle | State::Mutating { .. } => State::Mutating { active, pending },
        };
        effects.push(Effect::Run { attempt, operation });
        effects
    }

    fn succeeded(&mut self, attempt: Attempt, base_rows: &[Row], now: f64) -> Effects<Effect> {
        let Some(active) = self.active().filter(|a| a.attempt == attempt).cloned() else { return Effects::none() };
        let confirmed: Vec<String> = match &active.operation {
            Operation::Steer { id } | Operation::Remove { id } | Operation::Undo { id, .. } => vec![id.clone()],
            Operation::Edit(e) => e.moved.iter().map(|(o, _)| o.clone()).collect(),
            Operation::Reorder { moved, .. } => moved.iter().map(|(o, _)| o.clone()).collect(),
            Operation::Requeue { id } => { self.gone.retain(|(g, _)| g != id); Vec::new() }
            Operation::Delete { .. } | Operation::First { .. } => Vec::new(),
        };
        self.hide(confirmed, now);
        let moved = active.operation.moved().to_vec();
        self.moved.extend(moved.iter().cloned());
        let mut effects = self.advance(&moved, base_rows, now);
        if let Operation::Undo { text, files, .. } = active.operation {
            effects.push(Effect::Merge { text, files, paths: Vec::new() });
        }
        effects
    }

    fn failed(&mut self, attempt: Attempt, hidden: Vec<String>, why: Option<WireError>, base_rows: &[Row], now: f64) -> Effects<Effect> {
        let Some(active) = self.active().filter(|a| a.attempt == attempt).cloned() else { return Effects::none() };
        self.hide(hidden, now);
        let mut effects = Effects::one(Effect::Failed(why));
        let returned = match active.operation {
            Operation::Edit(e) if !e.admitted => Some(e.prompt),
            Operation::Undo { id, text, files } => {
                self.doubt = Some(Undone { id, text, files, expiry: now + UNDO_DOUBT_SECS });
                None
            }
            _ => None,
        };
        match (returned, &mut self.state) {
            (Some(prompt), State::EditingWhileMutating { edit, .. }) => merge(&mut edit.stash, prompt),
            (Some(prompt), _) => effects.push(Effect::Merge { text: prompt.entry.text, files: prompt.files, paths: prompt.paths }),
            (None, _) => {}
        }
        effects.extend(self.advance(&[], base_rows, now));
        effects
    }

    fn hide(&mut self, ids: Vec<String>, now: f64) {
        self.gone.extend(ids.into_iter().map(|id| (id, now + GONE_SECS)));
    }

    fn advance(&mut self, moved: &[(String, String)], base_rows: &[Row], now: f64) -> Effects<Effect> {
        let remap = |id: &mut String| {
            if let Some((_, next)) = moved.iter().find(|(o, _)| o == id) {
                id.clone_from(next);
            }
        };
        let (edit, pending) = match std::mem::take(&mut self.state) {
            State::Mutating { pending, .. } => (None, pending),
            State::EditingWhileMutating { edit, pending, .. } => (Some(edit), pending),
            other => {
                self.state = other;
                return Effects::none();
            }
        };
        let mut rest = pending.into_iter().map(|mut op| {
            match &mut op {
                Operation::Steer { id } | Operation::Remove { id } | Operation::Requeue { id } | Operation::Delete { id } | Operation::Undo { id, .. } => remap(id),
                Operation::First { id, after } => {
                    remap(id);
                    for a in after {
                        remap(a);
                    }
                }
                Operation::Edit(e) => {
                    remap(&mut e.original);
                    for (old, _) in &mut e.moved {
                        remap(old);
                    }
                }
                Operation::Reorder { .. } => {}
            }
            op
        });
        self.state = match &edit {
            Some(edit) => State::Editing { edit: edit.clone() },
            None => State::Idle,
        };
        match rest.next() {
            None => Effects::none(),
            Some(next) => self.start(next, rest.collect(), base_rows, now),
        }
    }
}

fn after_index(rows: &[Row], id: &str, after: &[String]) -> usize {
    let mut at = 0;
    let mut k = 0;
    for r in rows {
        if r.id == id {
            continue;
        }
        k += 1;
        if after.iter().any(|a| a == &r.id) {
            at = k;
        }
    }
    at
}

fn activate(operation: Operation, base_rows: &[Row]) -> Operation {
    let Operation::First { id, after } = operation else { return operation };
    let mut rows: Vec<Row> = base_rows.iter().filter(|r| r.id != id).cloned().collect();
    if let Some(first) = base_rows.iter().find(|r| r.id == id).cloned() {
        let at = after_index(base_rows, &id, &after).min(rows.len());
        rows.insert(at, first);
    }
    Operation::Reorder { kind: ReorderKind::First { id, after }, rows, moved: Vec::new() }
}

fn merge(into: &mut Draft, prompt: Draft) {
    into.entry.text = merged_text(&into.entry.text, &prompt.entry.text);
    into.caret = into.entry.text.len();
    into.files.extend(prompt.files);
    into.paths.extend(prompt.paths);
}

pub fn merged_text(draft: &str, prompt: &str) -> String {
    match (draft.trim_end().is_empty(), prompt.trim().is_empty()) {
        (true, _) => prompt.to_owned(),
        (false, true) => draft.to_owned(),
        (false, false) => format!("{}\n\n{prompt}", draft.trim_end()),
    }
}