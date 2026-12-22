
use std::collections::{HashMap, HashSet};

use opencode_kit::model::{Field, FieldKind, Pending};
use rune::{Key, KeyEvent, TextEdit, Tx};
use serde_json::Value;

use super::{DockHost, knobs, morph};

mod classic;
mod composer;

pub fn classic<S: DockHost>(s: &S) -> bool {
    !s.dock_question_composer()
}

pub fn face<S: DockHost>(s: &S, p: &crate::palette::Pal) -> Option<Vec<rune::El>> {
    if classic(s) { classic::face(s, p) } else { composer::face(s, p) }
}

#[derive(Default)]
pub struct Dock {
    form: String,
    pub tab: usize,
    pub focus: usize,
    pub picks: HashMap<String, Vec<String>>,
    pub typed: HashMap<String, TextEdit>,
    custom: HashSet<String>,
    pub minimized: bool,
    keyboard: bool,
    active_option: Option<usize>,
}

impl Dock {
    pub fn custom_on(&self, key: &str) -> bool {
        self.custom.contains(key)
    }

    pub fn forget(&mut self, form: &str) {
        let prefix = format!("{form}/");
        self.picks.retain(|k, _| !k.starts_with(&prefix));
        self.typed.retain(|k, _| !k.starts_with(&prefix));
        self.custom.retain(|k| !k.starts_with(&prefix));
    }

    pub fn typed_mut(&mut self, form: &str, key: &str) -> &mut TextEdit {
        self.typed.entry(format!("{form}/{key}")).or_insert_with(|| TextEdit::new(""))
    }

    pub fn answer(&self, id: &str, fields: &[Field]) -> Option<Value> {
        let mut answer = serde_json::Map::new();
        for f in fields {
            let k = format!("{id}/{}", f.key);
            let typed = self.typed.get(&k).filter(|_| self.custom_on(&k)).map(|t| t.text.trim().to_owned()).filter(|t| !t.is_empty());
            let picks = self.picks.get(&k).cloned().unwrap_or_default();
            let v = match f.kind {
                FieldKind::Multi => {
                    let mut all = picks;
                    all.extend(typed);
                    (!all.is_empty()).then(|| Value::from(all))
                }
                FieldKind::Boolean => picks.first().map(|v| Value::Bool(v == "true")),
                FieldKind::Number => typed.and_then(|t| t.parse::<f64>().ok()).map(Value::from),
                FieldKind::Text => typed.or_else(|| picks.first().cloned()).map(Value::from),
            };
            match v {
                Some(v) => {
                    answer.insert(f.key.clone(), v);
                }
                None if f.required || fields.len() == 1 => return None,
                None => {}
            }
        }
        Some(Value::Object(answer))
    }
}

pub(super) fn focus_in_dock(focused: Option<&str>) -> bool {
    match focused {
        None => true,
        Some(k) => k.starts_with("q-") || k.starts_with("question"),
    }
}

pub(super) fn focus_in_options(focused: Option<&str>) -> bool {
    match focused {
        None | Some("q-custom" | "q-custom-mark") => true,
        Some(k) => k.starts_with("q-opt-") || k.starts_with("q-options-"),
    }
}

pub fn initial_focus<S: DockHost>(s: &S) -> String {
    let Some(f) = asking(s) else { return "q-opt-0".to_owned() };
    let (tab, _) = place(s, &f);
    let n = rows(&f.fields[tab]).len();
    if classic(s) {
        if n > 0 { "q-opt-0".to_owned() } else { "q-input".to_owned() }
    } else {
        let k = f.key(tab);
        let has_typed = s.dock().custom_on(&k) && s.dock().typed.get(&k).is_some_and(|t| !t.text.is_empty());
        if n == 0 || has_typed { "q-input".to_owned() } else { format!("q-options-{tab}") }
    }
}

pub(super) fn focused_option(focused: Option<&str>, n: usize, has_custom: bool) -> Option<usize> {
    match focused {
        Some("q-custom" | "q-custom-mark") if has_custom => Some(n),
        Some(k) => k.strip_prefix("q-opt-").and_then(|s| s.parse::<usize>().ok()).filter(|&i| i < n),
        None => None,
    }
}

pub(super) const FIELD_LINE: f32 = 18.0;
pub(super) const FIELD_MAX_H: f32 = 6.0 * FIELD_LINE;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SubmitKey {
    #[default]
    Enter,
    ModEnter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enter {
    Submit,
    Select,
}

pub fn enter(ev: &KeyEvent, submit: SubmitKey) -> Option<Enter> {
    let m = ev.mods;
    if ev.key != Key::Enter || m.alt {
        return None;
    }
    if m.cmd || m.ctrl {
        return Some(Enter::Submit);
    }
    if submit == SubmitKey::ModEnter {
        return Some(Enter::Select);
    }
    Some(if m.shift { Enter::Select } else { Enter::Submit })
}

pub(super) fn submit_hint(submit: SubmitKey) -> String {
    match submit {
        SubmitKey::Enter => "⏎".to_owned(),
        SubmitKey::ModEnter if cfg!(target_os = "macos") => "⌘⏎".to_owned(),
        SubmitKey::ModEnter => format!("{}+⏎", opencode_i18n::t!("common.key.ctrl")),
    }
}

pub fn rows(f: &Field) -> Vec<(String, String, String)> {
    if f.kind == FieldKind::Boolean {
        return vec![("true".into(), opencode_i18n::t!("provider.connect.form.yes").into(), String::new()), ("false".into(), opencode_i18n::t!("provider.connect.form.no").into(), String::new())];
    }
    f.options.iter().map(|o| (o.value.clone(), if o.label.is_empty() { o.value.clone() } else { o.label.clone() }, o.description.clone())).collect()
}

pub fn has_custom(f: &Field) -> bool {
    f.kind != FieldKind::Boolean && (f.custom || f.options.is_empty())
}

fn count(f: &Field) -> usize {
    rows(f).len() + has_custom(f) as usize
}

pub struct Form {
    pub id: String,
    pub fields: Vec<Field>,
}

impl Form {
    fn key(&self, tab: usize) -> String {
        format!("{}/{}", self.id, self.fields[tab].key)
    }
    fn multi(&self, tab: usize) -> bool {
        self.fields[tab].kind == FieldKind::Multi
    }
    fn last(&self, tab: usize) -> bool {
        tab + 1 >= self.fields.len()
    }
}

pub fn asking<S: DockHost>(s: &S) -> Option<Form> {
    let id = s.active_session_id()?;
    if s.dock_parent(id).is_some() {
        return None;
    }
    s.dock_pending(id).into_iter().find_map(|p| match p {
        Pending::Form { id, fields, .. } if !fields.is_empty() => Some(Form { id, fields }),
        _ => None,
    })
}

pub fn id<S: DockHost>(s: &S) -> Option<String> {
    asking(s).map(|f| f.id)
}

fn place<S: DockHost>(s: &S, f: &Form) -> (usize, usize) {
    let d = s.dock();
    if d.form == f.id { (d.tab.min(f.fields.len() - 1), d.focus) } else { (0, pick_focus(s, f, 0)) }
}

fn dock<'a, S: DockHost>(s: &'a mut S, f: &Form) -> &'a mut Dock {
    if s.dock().form != f.id {
        let focus = pick_focus(s, f, 0);
        let d = s.dock_mut();
        (d.form, d.tab, d.focus) = (f.id.clone(), 0, focus);
        (d.minimized, d.keyboard, d.active_option) = (false, false, Some(focus));
    }
    s.dock_mut()
}

fn pick_focus<S: DockHost>(s: &S, f: &Form, tab: usize) -> usize {
    let k = f.key(tab);
    let list = rows(&f.fields[tab]);
    if s.dock().custom_on(&k) && has_custom(&f.fields[tab]) {
        return list.len();
    }
    let picks = s.dock().picks.get(&k);
    list.iter().position(|(v, ..)| picks.is_some_and(|p| p.contains(v))).unwrap_or(0)
}

fn busy<S: DockHost>(s: &S, f: &Form) -> bool {
    s.dock_busy(&f.id)
}

fn editing<S: DockHost>(s: &S, f: &Form, tab: usize) -> bool {
    s.dock().typed.get(&f.key(tab)).is_some_and(|t| t.focused)
}

pub fn takes_text<S: DockHost>(s: &S) -> bool {
    let Some(f) = asking(s) else { return false };
    let (tab, _) = place(s, &f);
    editing(s, &f, tab)
}

pub fn can_insert_text<S: DockHost>(s: &S) -> bool {
    let Some(f) = asking(s) else { return false };
    let (tab, _) = place(s, &f);
    editing(s, &f, tab) && !busy(s, &f)
}

pub fn active_input_mut<S: DockHost>(s: &mut S) -> Option<&mut TextEdit> {
    let f = asking(s)?;
    let (tab, _) = place(s, &f);
    if !editing(s, &f, tab) || busy(s, &f) {
        return None;
    }
    let is_composer = !classic(s);
    let k = f.key(tab);
    let d = dock(s, &f);
    if is_composer && !d.custom_on(&k) && d.typed.get(&k).is_some_and(|t| !t.text.is_empty()) {
        let e = d.typed_mut(&f.id, &f.fields[tab].key);
        *e = TextEdit::new("");
        e.focused = true;
    }
    d.custom.insert(k.clone());
    d.active_option = None;
    if !f.multi(tab) {
        d.picks.remove(&k);
    }
    Some(d.typed_mut(&f.id, &f.fields[tab].key))
}

pub fn type_text<S: DockHost>(s: &mut S, text: &str) {
    let Some(f) = asking(s) else { return };
    let (tab, _) = place(s, &f);
    start_typing(s, &f, tab);
    let t = s.dock_mut().typed_mut(&f.id, &f.fields[tab].key);
    *t = TextEdit::new(text);
    t.focused = true;
}

pub fn go_last<S: DockHost>(s: &mut S) {
    let Some(f) = asking(s) else { return };
    let last = f.fields.len() - 1;
    let focus = pick_focus(s, &f, last);
    let d = dock(s, &f);
    d.tab = last;
    d.focus = focus;
}

pub fn leave_field<S: DockHost>(s: &mut S) {
    let Some(f) = asking(s) else { return };
    let (tab, _) = place(s, &f);
    stop_typing(s, &f, tab);
    dock(s, &f).focus = rows(&f.fields[tab]).len();
}

fn answered<S: DockHost>(s: &S, f: &Form, tab: usize) -> bool {
    let k = f.key(tab);
    let d = s.dock();
    d.picks.get(&k).is_some_and(|p| !p.is_empty()) || (d.custom_on(&k) && d.typed.get(&k).is_some_and(|t| !t.text.trim().is_empty()))
}

fn commit_typing<S: DockHost>(s: &mut S, f: &Form, tab: usize) {
    let k = f.key(tab);
    let committed = s.dock_mut().typed.get_mut(&k).is_some_and(|t| t.finish_composition() && !t.text.is_empty());
    if committed {
        let d = dock(s, f);
        d.custom.insert(k.clone());
        d.active_option = None;
        if !f.multi(tab) {
            d.picks.remove(&k);
        }
    }
}

fn blur_typing<S: DockHost>(s: &mut S, f: &Form, tab: usize) {
    if let Some(t) = s.dock_mut().typed.get_mut(&f.key(tab)) {
        t.cancel_composition();
        t.focused = false;
    }
}

fn stop_typing<S: DockHost>(s: &mut S, f: &Form, tab: usize) {
    commit_typing(s, f, tab);
    if let Some(t) = s.dock_mut().typed.get_mut(&f.key(tab)) {
        t.focused = false;
    }
}

fn select<S: DockHost>(s: &mut S, f: &Form, tab: usize, i: usize) {
    if busy(s, f) {
        return;
    }
    let Some((value, ..)) = rows(&f.fields[tab]).into_iter().nth(i) else { return };
    let k = f.key(tab);
    let clear_typed = !classic(s) && !f.multi(tab);
    if f.multi(tab) {
        stop_typing(s, f, tab);
        let picks = dock(s, f).picks.entry(k).or_default();
        match picks.iter().position(|v| *v == value) {
            Some(at) => {
                picks.remove(at);
            }
            None => picks.push(value),
        }
    } else {
        blur_typing(s, f, tab);
        let d = dock(s, f);
        d.picks.insert(k.clone(), vec![value]);
        d.custom.remove(&k);
        if clear_typed {
            d.typed.remove(&k);
        }
    }
}

fn start_typing<S: DockHost>(s: &mut S, f: &Form, tab: usize) {
    if busy(s, f) {
        return;
    }
    let k = f.key(tab);
    let d = dock(s, f);
    d.focus = rows(&f.fields[tab]).len();
    d.active_option = None;
    d.custom.insert(k.clone());
    if !f.multi(tab) {
        d.picks.remove(&k);
    }
    s.composer_edit_mut().focused = false;
    s.dock_mut().typed_mut(&f.id, &f.fields[tab].key).focused = true;
}

fn toggle_custom<S: DockHost>(s: &mut S, f: &Form, tab: usize) {
    if busy(s, f) {
        return;
    }
    let k = f.key(tab);
    if !f.multi(tab) || !s.dock().custom_on(&k) {
        return start_typing(s, f, tab);
    }
    blur_typing(s, f, tab);
    let d = dock(s, f);
    d.custom.remove(&k);
    d.focus = rows(&f.fields[tab]).len();
}

fn jump<S: DockHost>(s: &mut S, f: &Form, tab: usize, tx: &mut Tx) {
    let (from, _) = place(s, f);
    if tab == from || tab >= f.fields.len() || busy(s, f) {
        return;
    }
    stop_typing(s, f, from);
    let focus = pick_focus(s, f, tab);
    let d = dock(s, f);
    d.tab = tab;
    d.focus = focus;
    d.active_option = Some(focus);
    tx.motion_curve(knobs::morph(s.knobs()));
    if !classic(s) {
        composer::land(s, f, tab, tx);
    }
}

fn next<S: DockHost>(s: &mut S, f: &Form, tx: &mut Tx) {
    let (tab, _) = place(s, f);
    commit_typing(s, f, tab);
    if !f.last(tab) {
        stop_typing(s, f, tab);
        return jump(s, f, tab + 1, tx);
    }
    if s.dock().answer(&f.id, &f.fields).is_none() {
        let gap = (0..f.fields.len()).find(|&t| !answered(s, f, t) && (f.fields[t].required || f.fields.len() == 1));
        if let Some(t) = gap && t != tab {
            stop_typing(s, f, tab);
            jump(s, f, t, tx);
        }
        return;
    }
    stop_typing(s, f, tab);
    s.dock_submit_form(&f.id);
    closed_if_gone(s, f, tx);
}

fn dismiss<S: DockHost>(s: &mut S, f: &Form, tx: &mut Tx) {
    s.dock_dismiss_form(&f.id);
    closed_if_gone(s, f, tx);
}

fn closed_if_gone<S: DockHost>(s: &mut S, f: &Form, tx: &mut Tx) {
    if !s.dock_waiting(&f.id) {
        morph(s, tx);
    }
}

pub fn key<S: DockHost>(s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if classic(s) {
        classic::key(s, ev, tx)
    } else {
        composer::key(s, ev, tx)
    }
}

pub(super) fn insert_typed_newline<S: DockHost>(s: &mut S, f: &Form, tab: usize) {
    let k = f.key(tab);
    let d = dock(s, f);
    d.typed.entry(k.clone()).or_insert_with(|| TextEdit::new("")).insert("\n");
    d.custom.insert(k.clone());
    d.active_option = None;
    if !f.multi(tab) {
        d.picks.remove(&k);
    }
}

pub fn reveal_focus<S: DockHost>(s: &S, tx: &mut Tx) {
    let Some(f) = asking(s) else { return };
    let (tab, focus) = place(s, &f);
    let field = &f.fields[tab];
    let scope = format!("q-scroll-{tab}");
    if focus == 0 {
        tx.scroll_into_view_in(scope.clone(), format!("q-details-{tab}"));
    }
    let key = if focus >= rows(field).len() && has_custom(field) { "q-custom".to_owned() } else { format!("q-opt-{focus}") };
    tx.focus(key.clone(), true);
    tx.scroll_into_view_in(scope, key);
}