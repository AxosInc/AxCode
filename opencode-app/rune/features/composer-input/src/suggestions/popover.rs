
use rune::{Color, Cx, El, KeyEvent, TextEdit, TextStyle, Transition, Tx, col, row, text};
use serde_json::Value;
use session_view::composer::composer_fill;
use session_view::palette::{Elevate as _, Pal};
use session_view::popover::search_field;
use session_view::scroller::scroller;
use session_view::style::UI;

use super::SuggestionsHost;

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

pub fn data_list(v: &Value) -> impl Iterator<Item = &Value> {
    v.get("data").unwrap_or(v).as_array().into_iter().flatten()
}

fn suggest_search_shell(p: &Pal, edit: &TextEdit, label: &str, placeholder: &str) -> El {
    search_field(p, "suggest-search-input", edit, placeholder).label(label.to_owned()).spellcheck(false)
}

fn suggest_search_row(field: El) -> El {
    row().key("suggest-search").h(SEARCH_H).w_full().px(8.0).center_y().child(field)
}

fn on_suggest_query(host: &mut dyn SuggestionsHost, tx: &mut Tx) {
    super::suggest_query(host, tx);
}

fn on_suggest_key(host: &mut dyn SuggestionsHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    super::suggest_key(host, ev, tx)
}

pub fn suggest_search<H: SuggestionsHost + 'static>(p: &Pal, edit: &TextEdit, label: &str, placeholder: &str) -> El {
    suggest_search_row(
        suggest_search_shell(p, edit, label, placeholder)
            .on_edit(|s: &mut H| &mut s.suggest_mut().search)
            .on_input_change(|s: &mut H, tx: &mut Tx| on_suggest_query(s, tx))
            .on_input_key(|s: &mut H, ev, tx| on_suggest_key(s, ev, tx)),
    )
}

pub struct PopoverSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub empty: &'static str,
    pub width: f32,
    pub boundary: Option<f32>,
    pub search: Option<El>,
}

pub struct PopoverRow {
    pub id: String,
    pub key: String,
    pub label: String,
    pub lead: Option<El>,
    pub description: String,
    pub trail: Option<String>,
}

fn focus_composer_if_auto(host: &mut dyn SuggestionsHost, tx: &Tx) {
    if host.auto_focus_composer(tx) {
        host.composer_mut().focused = true;
    }
}

fn on_popup_pointed(host: &mut dyn SuggestionsHost, id: &str, tx: &mut Tx) {
    super::suggest_pointed(host, id, tx);
}

fn on_popup_pick(host: &mut dyn SuggestionsHost, id: &str, tx: &mut Tx) {
    focus_composer_if_auto(host, tx);
    super::suggest_pick(host, id, tx);
}

fn build_row_shell(p: &Pal, r: PopoverRow, is_active: bool) -> El {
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

fn build_popup_frame(p: &Pal, spec: PopoverSpec, row_els: Vec<El>) -> El {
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

pub fn popup<H: SuggestionsHost + 'static>(p: &Pal, spec: PopoverSpec, rows: Vec<PopoverRow>, active: Option<&str>) -> El {
    let row_els: Vec<El> = rows
        .into_iter()
        .map(|r| {
            let is_active = active == Some(r.id.as_str());
            let (id_hover, id_press) = (r.id.clone(), r.id.clone());
            build_row_shell(p, r, is_active)
                .on_pointer_move_local(move |s: &mut H, _, tx: &mut Tx| on_popup_pointed(s, &id_hover, tx))
                .on_press_tx(move |s: &mut H, tx: &mut Tx| on_popup_pick(s, &id_press, tx))
        })
        .collect();
    build_popup_frame(p, spec, row_els).on_press(|_: &mut H| {})
}