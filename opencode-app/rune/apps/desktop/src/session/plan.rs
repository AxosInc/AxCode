use opencode_kit::client::{Prompt, Write};
use opencode_runtime::SessionMode as Mode;
use rune::TextEdit;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{App, Route};

pub const MODE_KEY: &str = "axcode.mode";
pub const PLAN_KEY: &str = "axcode.plan";
pub const APPROVE_PROMPT: &str =
    "Plan approved. Begin building the steps in order. Mark each step with plan_update as you start and finish it.";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<String>>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub phase: String,
    pub steps: Vec<Step>,
    pub revision: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    #[serde(rename = "updatedAt")]
    pub updated_at: f64,
}

impl State {
    pub fn steps(&self) -> usize {
        self.steps.len()
    }
}

#[derive(Clone, Debug)]
pub enum Edit {
    Rename { step_id: String, title: String },
    Note { step_id: String, note: Option<String> },
    Move { step_id: String, to: usize },
    Remove { step_id: String },
    Add { title: String },
}

pub fn read_mode(metadata: &Value) -> Mode {
    Mode::parse(metadata.get(MODE_KEY).and_then(Value::as_str))
}

pub fn read_state(metadata: &Value) -> Option<State> {
    let state: State = serde_json::from_value(metadata.get(PLAN_KEY)?.clone()).ok()?;
    let phase_ok = matches!(state.phase.as_str(), "idle" | "drafting" | "awaiting-approval" | "approved" | "building" | "done");
    let steps_ok = state.steps.iter().all(|s| {
        matches!(s.status.as_str(), "pending" | "in_progress" | "done" | "skipped" | "blocked")
    });
    (phase_ok && steps_ok).then_some(state)
}

fn record(metadata: &Value) -> Value {
    metadata.as_object().cloned().map(Value::Object).unwrap_or_else(|| json!({}))
}

fn write_state(metadata: &Value, state: &State) -> Value {
    let mut out = record(metadata);
    if let Some(obj) = out.as_object_mut() && let Ok(v) = serde_json::to_value(state) {
        obj.insert(PLAN_KEY.into(), v);
    }
    out
}

pub fn mode_transition(metadata: &Value, mode: Mode, now: i64) -> Value {
    let mut out = record(metadata);
    if let Some(obj) = out.as_object_mut() {
        obj.insert(MODE_KEY.into(), json!(mode.name()));
    }
    if mode == Mode::Build && let Some(mut state) = read_state(metadata) && state.phase == "awaiting-approval" {
        state.phase = "building".into();
        state.updated_at = now as f64;
        out = write_state(&out, &state);
    }
    out
}

pub fn approve_transition(metadata: &Value, now: i64) -> Value {
    let Some(mut state) = read_state(metadata) else { return record(metadata) };
    state.phase = "building".into();
    state.updated_at = now as f64;
    let mut out = write_state(metadata, &state);
    if let Some(obj) = out.as_object_mut() {
        obj.insert(MODE_KEY.into(), json!("build"));
    }
    out
}

pub fn changes_transition(metadata: &Value, feedback: &str, now: i64) -> Value {
    let Some(mut state) = read_state(metadata) else { return record(metadata) };
    state.phase = "drafting".into();
    state.feedback = Some(feedback.to_owned());
    state.updated_at = now as f64;
    write_state(metadata, &state)
}

fn apply_edit(steps: &[Step], edit: &Edit) -> Vec<Step> {
    match edit {
        Edit::Add { title } => {
            let highest = steps
                .iter()
                .filter_map(|s| s.id.strip_prefix("step-").and_then(|n| n.parse::<u64>().ok()))
                .max()
                .unwrap_or(0);
            let mut out = steps.to_vec();
            out.push(Step {
                id: format!("step-{}", highest + 1),
                title: title.clone(),
                detail: None,
                files: None,
                status: "pending".into(),
                note: None,
            });
            out
        }
        Edit::Rename { step_id, title } => steps
            .iter()
            .map(|s| if &s.id == step_id { Step { title: title.clone(), ..s.clone() } } else { s.clone() })
            .collect(),
        Edit::Note { step_id, note } => steps
            .iter()
            .map(|s| if &s.id == step_id { Step { note: note.clone(), ..s.clone() } } else { s.clone() })
            .collect(),
        Edit::Remove { step_id } => steps.iter().filter(|s| &s.id != step_id).cloned().collect(),
        Edit::Move { step_id, to } => {
            let Some(from) = steps.iter().position(|s| &s.id == step_id) else { return steps.to_vec() };
            let to = (*to).min(steps.len().saturating_sub(1));
            if from == to {
                return steps.to_vec();
            }
            let mut out = steps.to_vec();
            let moved = out.remove(from);
            out.insert(to, moved);
            out
        }
    }
}

pub fn edit_transition(metadata: &Value, edit: &Edit, now: i64) -> Value {
    let Some(mut state) = read_state(metadata) else { return record(metadata) };
    if state.phase != "awaiting-approval" && state.phase != "drafting" {
        return record(metadata);
    }
    state.steps = apply_edit(&state.steps, edit);
    state.updated_at = now as f64;
    write_state(metadata, &state)
}

pub fn phase_label(mode: Mode, state: Option<&State>) -> Option<&'static str> {
    if mode != Mode::Auto {
        return None;
    }
    match state.map(|s| s.phase.as_str()) {
        Some("approved" | "building" | "done") => Some("building"),
        _ => Some("planning"),
    }
}

pub fn status_mark(status: &str) -> &'static str {
    match status {
        "done" => "\u{2713}",
        "in_progress" => "\u{25d0}",
        "skipped" => "\u{2013}",
        "blocked" => "!",
        _ => "\u{25cb}",
    }
}

pub static PLAN_UI: opencode_kernel::Slot<GateUi> = opencode_kernel::Slot::new();

/// Transient composer-side plan UI state; the durable plan lives in session metadata.
pub struct GateUi {
    pub draft_mode: Option<Mode>,
    pub editing: bool,
    pub renaming: Option<String>,
    pub noting: Option<String>,
    pub feedback: TextEdit,
    pub new_step: TextEdit,
    pub rename: TextEdit,
    pub note: TextEdit,
}

impl Default for GateUi {
    fn default() -> Self {
        GateUi {
            draft_mode: None,
            editing: false,
            renaming: None,
            noting: None,
            feedback: TextEdit::new(""),
            new_step: TextEdit::new(""),
            rename: TextEdit::new(""),
            note: TextEdit::new(""),
        }
    }
}

impl App {
    pub(crate) fn plan_ui(&self) -> &GateUi {
        self.kernel.slots.get(&PLAN_UI)
    }

    pub(crate) fn plan_ui_mut(&mut self) -> &mut GateUi {
        self.kernel.slots.get_mut(&PLAN_UI)
    }

    pub(crate) fn session_route_id(&self) -> Option<String> {
        match &*self.route {
            Route::Session { id, .. } => Some(id.clone()),
            _ => None,
        }
    }

    pub(crate) fn plan_mode_for(&self, id: Option<&str>) -> Mode {
        match id.and_then(|id| self.session(id).map(|s| read_mode(&s.metadata))) {
            Some(mode) => mode,
            None => self.plan_ui().draft_mode.unwrap_or(self.settings.default_mode),
        }
    }

    pub(crate) fn plan_state_for(&self, id: &str) -> Option<State> {
        self.session(id).and_then(|s| read_state(&s.metadata))
    }

    /// New sessions inherit the composer's draft mode or the General default mode.
    pub(crate) fn apply_new_session_mode(&mut self, id: &str) {
        let Some(info) = self.session(id) else { return };
        if info.metadata.get(MODE_KEY).is_some() {
            return;
        }
        let metadata = info.metadata.clone();
        let mode = self.plan_ui().draft_mode.unwrap_or(self.settings.default_mode);
        self.plan_ui_mut().draft_mode = None;
        if mode == Mode::Build {
            return;
        }
        let next = mode_transition(&metadata, mode, *self.now_ms);
        self.set_session_metadata(id, next);
    }

    fn set_session_metadata(&mut self, id: &str, metadata: Value) {
        if let Some(info) = self.sessions.iter_mut().find(|s| s.id == id) {
            info.metadata = metadata.clone();
        }
        let _ = self.write(Write::Metadata { session: id.to_owned(), metadata });
    }

    fn send_plan_prompt(&mut self, id: &str, text: &str) {
        let prompt = Prompt { text: text.to_owned(), ..Default::default() };
        let _ = self.write(Write::Send { session: id.to_owned(), prompt });
    }

    pub(crate) fn set_plan_mode(&mut self, id: Option<&str>, mode: Mode, tx: &mut rune::Tx) {
        let Some(id) = id else {
            self.plan_ui_mut().draft_mode = Some(mode);
            tx.instant();
            return;
        };
        let Some(metadata) = self.session(id).map(|s| s.metadata.clone()) else { return };
        if read_mode(&metadata) == mode {
            return;
        }
        let pending = mode == Mode::Build && read_state(&metadata).is_some_and(|s| s.phase == "awaiting-approval");
        let next = mode_transition(&metadata, mode, *self.now_ms);
        self.set_session_metadata(id, next);
        if pending {
            self.send_plan_prompt(id, APPROVE_PROMPT);
        }
        tx.instant();
    }

    pub(crate) fn approve_plan(&mut self, id: &str, tx: &mut rune::Tx) {
        let Some(metadata) = self.session(id).map(|s| s.metadata.clone()) else { return };
        let next = approve_transition(&metadata, *self.now_ms);
        self.set_session_metadata(id, next);
        self.send_plan_prompt(id, APPROVE_PROMPT);
        self.plan_ui_mut().editing = false;
        tx.instant();
    }

    pub(crate) fn request_plan_changes(&mut self, id: &str, feedback: &str, tx: &mut rune::Tx) {
        let text = feedback.trim().to_owned();
        if text.is_empty() {
            return;
        }
        let Some(metadata) = self.session(id).map(|s| s.metadata.clone()) else { return };
        let next = changes_transition(&metadata, &text, *self.now_ms);
        self.set_session_metadata(id, next);
        self.send_plan_prompt(id, &text);
        self.plan_ui_mut().editing = false;
        self.plan_ui_mut().feedback = TextEdit::new("");
        tx.instant();
    }

    pub(crate) fn edit_plan(&mut self, id: &str, edit: Edit, tx: &mut rune::Tx) {
        let Some(metadata) = self.session(id).map(|s| s.metadata.clone()) else { return };
        let next = edit_transition(&metadata, &edit, *self.now_ms);
        self.set_session_metadata(id, next);
        tx.instant();
    }
}
