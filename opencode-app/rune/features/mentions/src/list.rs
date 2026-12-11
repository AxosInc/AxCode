
use std::rc::Rc;

use opencode_kit::model::SessionInfo;
use opencode_search::query::upsert_latest;
use rune::{Color, Cx, El, KeyEvent, TextEdit, TextStyle, Transition, Tx, col, row, text};
use serde_json::Value;
use opencode_ui::palette::{Elevate as _, Pal};
use opencode_ui::popover::search_field;
use opencode_ui::scroller::scroller;
use opencode_ui::style::{UI, composer_fill};

use crate::MentionsHost;

pub use opencode_ui::popover::{Highlight, cycle};

const WORDS: TextStyle = TextStyle::new(13.0, 440.0).lh(24.0);

const ROW_H: f32 = 28.0;
const PAD: f32 = 6.0;
const MAX_H: f32 = 320.0;
const PEEK: f32 = 18.0;
const RESERVE: f32 = 80.0;
const EMPTY_H: f32 = 32.0;
const SEARCH_H: f32 = 28.0;

pub fn boundary<S: 'static>(cx: &Cx<S>) -> Option<f32> {
    cx.layout_size("timeline-area").map(|[_, h]| h).filter(|h| *h > 0.0)
}

pub fn max_height(boundary: f32, search: bool, history: bool) -> f32 {
    let limit = MAX_H.min(boundary - RESERVE.min(boundary / 4.0));
    let chrome = PAD * if history { 2.0 } else { 1.0 } + if search { SEARCH_H } else { 0.0 };
    let peek = if history { 0.0 } else { PEEK };
    if limit < chrome + ROW_H + peek {
        return limit;
    }
    chrome + ((limit - chrome - peek) / ROW_H).floor() * ROW_H + peek
}

fn suggest_search_shell(p: &Pal, edit: &TextEdit, label: &str, placeholder: &str) -> El {
    search_field(p, "suggest-search-input", edit, placeholder).label(label.to_owned()).spellcheck(false)
}

fn suggest_search_row(field: El) -> El {
    row().key("suggest-search").h(SEARCH_H).w_full().px(8.0).center_y().child(field)
}

fn on_suggest_query(host: &mut dyn MentionsHost, tx: &mut Tx) {
    host.suggest_query(tx);
}

fn on_suggest_key(host: &mut dyn MentionsHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    host.suggest_key(ev, tx)
}

pub fn suggest_search<H: MentionsHost + 'static>(p: &Pal, edit: &TextEdit, label: &str, placeholder: &str) -> El {
    suggest_search_row(
        suggest_search_shell(p, edit, label, placeholder)
            .on_edit(|s: &mut H| s.suggest_search_mut())
            .on_input_change(|s: &mut H, tx: &mut Tx| on_suggest_query(s, tx))
            .on_input_key(|s: &mut H, ev, tx| on_suggest_key(s, ev, tx)),
    )
}

pub fn data_list(v: &Value) -> impl Iterator<Item = &Value> {
    v.get("data").unwrap_or(v).as_array().into_iter().flatten()
}

pub fn upsert_sessions(into: &mut Vec<SessionInfo>, incoming: Vec<SessionInfo>) {
    upsert_latest(into, incoming, |a, b| a.id == b.id, |s| s.updated);
}

pub struct Spec {
    pub key: &'static str,
    pub label: &'static str,
    pub empty: &'static str,
    pub width: f32,
    pub boundary: Option<f32>,
    pub search: Option<El>,
}

pub struct Row {
    pub id: String,
    pub key: String,
    pub label: String,
    pub lead: Option<El>,
    pub description: String,
    pub trail: Option<String>,
}

fn focus_composer_if_auto(host: &mut dyn MentionsHost, tx: &Tx) {
    if host.auto_focus_composer(tx) {
        host.composer_mut().focused = true;
    }
}

fn build_row_shell(p: &Pal, r: Row, is_active: bool) -> El {
    let mut words = row().key("words").grow(1.0).shrink().min_w(0.0).gap(8.0).center_y().children(r.lead);
    words = words.child(text(r.label.clone()).key("label").font(WORDS).color(p.text));
    if !r.description.is_empty() {
        words = words.child(text(r.description).key("description").font(WORDS).color(p.muted).truncate());
    }
    let trail = r.trail.map(|keys| text(keys).key("keys").font(WORDS).color(p.muted));
    row()
        .key(r.key)
        .role("option")
        .label(r.label)
        .focus_selected(is_active)
        .preserve_focus_on_press(true)
        .w_full()
        .h(ROW_H)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .fill(if is_active { p.hover } else { Color::TRANSPARENT })
        .child(words)
        .children(trail)
}

fn build_popup_frame(p: &Pal, spec: Spec, row_els: Vec<El>) -> El {
    let empty = row_els.is_empty();
    let count = row_els.len();
    let searching = spec.search.is_some();
    let list = col().key(format!("{}-list", spec.key)).w_full().padding(PAD).children(spec.search).children(row_els);
    let scroll = format!("{}-scroll", spec.key);
    let body = if empty {
        list.child(row().key("empty").h(EMPTY_H).px(8.0).center_y().child(text(spec.empty).font(UI).color(p.muted))).key(scroll)
    } else {
        let search = if searching { SEARCH_H } else { 0.0 };
        let h = (search + count as f32 * ROW_H + 2.0 * PAD).min(max_height(spec.boundary.unwrap_or(2.0 * MAX_H), searching, false));
        scroller(scroll).hidden(col().w_full().h(h).scroll_margin(PAD), list)
    };
    col()
        .elevate(p.raised)
        .key(spec.key)
        .role("listbox")
        .label(spec.label)
        .above("composer", 8.0)
        .w(spec.width)
        .radius(10.0)
        .fill(composer_fill(p))
        .clip_soft(0.0)
        .transition(Transition::none())
        .preserve_focus_on_press(true)
        .child(body)
}

pub fn popup<H: MentionsHost + 'static>(
    p: &Pal,
    spec: Spec,
    rows: Vec<Row>,
    active: Option<&str>,
    hover: impl Fn(&mut H, &str, &mut Tx) + 'static,
    pick: impl Fn(&mut H, &str, &mut Tx) + 'static,
) -> El {
    let (hover, pick) = (Rc::new(hover), Rc::new(pick));
    let row_els: Vec<El> = rows
        .into_iter()
        .map(|r| {
            let is_active = active == Some(r.id.as_str());
            let (id_hover, id_press) = (r.id.clone(), r.id.clone());
            let (hover, press) = (hover.clone(), pick.clone());
            build_row_shell(p, r, is_active)
                .on_pointer_move_local(move |s: &mut H, _, tx: &mut Tx| hover(s, &id_hover, tx))
                .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                    focus_composer_if_auto(s, tx);
                    press(s, &id_press, tx);
                })
        })
        .collect();
    build_popup_frame(p, spec, row_els).on_press(|_: &mut H| {})
}