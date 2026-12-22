
use rune::{KeyEvent, Transition, Tx};
use rune_knobs::Knobs;
use serde_json::{Value, json};

pub use session_view::dock::knobs::QUESTION_DOCK;
pub use session_view::dock::question::Dock;

pub mod long;
pub mod reply;

pub trait QuestionHost {
    fn question_dock(&self) -> &Dock;
    fn question_dock_mut(&mut self) -> &mut Dock;
    fn knobs(&self) -> &Knobs;

    fn question_shown(&self) -> bool;
    fn question_id(&self) -> Option<String>;
    fn question_takes_text(&self) -> bool;

    fn question_type(&mut self, text: &str);
    fn question_last(&mut self);
    fn question_leave_field(&mut self);

    fn dock_morph(&mut self, tx: &mut Tx);
    fn question_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool;

    fn fixture_question(&self) -> Option<&Value> {
        None
    }
}

pub fn shown(host: &dyn QuestionHost) -> bool {
    host.question_shown()
}

pub fn id(host: &dyn QuestionHost) -> Option<String> {
    host.question_id()
}

pub fn takes_text(host: &dyn QuestionHost) -> bool {
    host.question_takes_text()
}

pub fn type_text(host: &mut dyn QuestionHost, text: &str) {
    host.question_type(text);
}

pub fn go_last(host: &mut dyn QuestionHost) {
    host.question_last();
}

pub fn leave_field(host: &mut dyn QuestionHost) {
    host.question_leave_field();
}

pub fn morph(host: &mut dyn QuestionHost, tx: &mut Tx) {
    host.dock_morph(tx);
}

pub fn key(host: &mut dyn QuestionHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    host.question_key(ev, tx)
}

pub fn face_transition(host: &dyn QuestionHost) -> Transition {
    session_view::dock::face_transition(host.knobs())
}

pub fn face_transition_with_knobs(knobs: &Knobs) -> Transition {
    session_view::dock::face_transition(knobs)
}

pub fn scene_replied_payload(question: &Value) -> Value {
    json!({ "id": question["id"], "sessionID": question["sessionID"] })
}