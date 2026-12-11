
use opencode_kit::model::capitalize;
use rune::{El, Icon, Span, Spring, Transition, Tx, col, el, icon, rich, row, text};
use rune_theme_opencode::icons as ic;

use super::{FAVORITES, FREE, Item, Kind, ModelAction, PickerHost, WorkspaceRole, flyout, hover, workspace};
use crate::palette::{Elevate as _, Pal};
use crate::popover::{self as pop, LIST};
use crate::style::UI;

const SIZE: crate::dialog::DialogSize = crate::dialog::DialogSize::Large;
const EMPTY_H: f32 = 120.0;
const VARIANT_W: f32 = 120.0;
const STAR: f32 = 12.0;

static STAR_FILLED: Icon = Icon {
    name: "star-filled",
    view: 16.0,
    body: r#"<path d="M8 2.25L9.85 6L13.98 6.6L10.99 9.52L11.69 13.63L8 11.69L4.31 13.63L5.01 9.52L2.02 6.6L6.15 6Z" fill="currentColor" stroke="currentColor" stroke-linejoin="round"/>"#,
};

pub(super) fn favorite_star(p: &Pal) -> El {
    icon(&STAR_FILLED, STAR).key("favorite").color(p.icon_muted)
}

pub fn layer<S: PickerHost>(s: &S, p: &Pal) -> Vec<El> {
    let scrim = col().key("picker-model-scrim").absolute(0.0, 0.0).w_full().h_full().px(16.0).py(48.0).center()
        .fill(p.scrim)
        .transition(Transition::none())
        .focusable(false)
        .on_press_tx(|s: &mut S, tx: &mut Tx| {
            tx.instant();
            s.close_picker(true);
        })
        .modal_tx(true, |s: &mut S, tx: &mut Tx| {
            tx.instant();
            if s.pickers().header_menu.is_open() {
                workspace::dispatch_header_menu(s, workspace::HeaderMenuEvent::Close, tx);
            } else {
                s.close_picker(true);
            }
        })
        .child(col().key("picker-model-box").w_full().max_w(SIZE.width(f32::INFINITY)).h(SIZE.height(f32::INFINITY)).shrink().min_h(0.0).child(dialog(s, p)));
    let mut out = vec![hover::watch::<S>(scrim)];
    out.extend(flyout::view(s, p));
    out.extend(workspace::header_menu_layer(s, p));
    out
}

fn dialog<S: PickerHost>(s: &S, p: &Pal) -> El {
    let pk = s.pickers();
    let active_desc = flyout::active_option_key(s)
        .or_else(|| s.picker_active().map(|k| format!("option-{k}")));
    let field = pop::search_field(p, "picker-search", &pk.search, opencode_i18n::t!("dialog.model.search.placeholder"))
        .label_static(opencode_i18n::t!("dialog.model.search.placeholder"))
        .active_descendant(active_desc.unwrap_or_default())
        .on_edit(|s: &mut S| &mut s.pickers_mut().search)
        .on_input_change(|s: &mut S, _: &mut Tx| s.pickers_mut().query_changed())
        .on_input_key(|s: &mut S, ev, tx| s.picker_key(ev, tx) || s.picker_search_key(ev, tx));
    let trailing: Vec<El> = s.picker_model_actions().into_iter().map(|a| model_action::<S>(p, a)).collect();
    col()
        .key("picker-model")
        .role("dialog")
        .label_static(opencode_i18n::t!("dialog.model.select.title"))
        .w_full()
        .shrink()
        .min_h(0.0)
        .radius(LIST.radius())
        .fill(p.bg_base)
        .elevate(p.overlay)
        .clip_soft(0.0)
        .transition(Transition::none())
        .motion(Spring::NONE)
        .instant_changes()
        .on_press(|_: &mut S| {})
        .on_key(|s: &mut S, ev, tx| workspace::header_menu_key(s, ev, tx))
        .child(pop::search_row(p, "picker-search-row", field, trailing))
        .child(list(s, p))
}

fn list<S: PickerHost>(s: &S, p: &Pal) -> El {
    let pk = s.pickers();
    let items = s.picker_items();
    let active = s.picker_active();
    let selected = s.picker_current(Kind::Model);
    let mut list = pop::List::new("picker-options", LIST).stuck_headers(p);
    let ws_header = s.picker_workspace_header();
    let mut group = "";
    for item in &items {
        if item.group != group {
            let heading = if item.heading.is_empty() { item.group.as_str() } else { item.heading.as_str() };
            let key = format!("group-{}", item.group);
            if item.workspace == Some(WorkspaceRole::Lead)
                && let Some(info) = ws_header.as_ref()
            {
                let first_row_key = Some(format!("option-{}", item.key));
                let h = workspace::lead_header_height(item);
                list.custom_header(p, key, workspace::lead_header(s, p, info, item, first_row_key), h);
            } else if let Some(ws) = item.workspace_badge.as_deref() {
                list.custom_header(p, key, workspace::badged_header(p, heading, ws), pop::HEADER_H);
            } else {
                list.header(p, key, heading);
            }
            group = &item.group;
        }
        let lit = active.as_deref() == Some(item.key.as_str());
        list.option(model_row(s, p, item, lit, item.key == selected, &pk.search.text), lit);
    }
    if items.is_empty() {
        list.other(el().key("picker-empty").w_full().h(EMPTY_H).center().transition(Transition::none())
            .child(text(opencode_i18n::t!("dialog.model.empty")).font(UI).color(p.muted)), EMPTY_H);
    }
    list.slide(s.knobs(), p, &pk.search.text);
    hover::scroll::<S>(list.build("picker-scroll", f32::MAX).shrink().min_h(0.0))
}

fn model_row<S: PickerHost>(s: &S, p: &Pal, item: &Item, lit: bool, selected: bool, query: &str) -> El {
    let key = item.key.clone();
    let pick = key.clone();
    let name = match search_match(&item.label, query) {
        Some(r) => rich(item.label.clone(), vec![Span::new(r.start, r.end).color(p.accent)]),
        None => text(item.label.clone()),
    };
    let starred = item.group != FAVORITES && s.pickers().prefs.is_favorite(&key);
    let show_free_badge = item.free && item.group != FREE;
    let words = row().key("name").grow(1.0).shrink().min_w(0.0).gap(6.0).center_y()
        .child(name.key("label").font(UI).color(p.text).shrink().truncate())
        .children(starred.then(|| favorite_star(p)))
        .children((!item.note.is_empty()).then(|| text(item.note.clone()).key("note").font(UI).color(p.faint).shrink().truncate()))
        .children(show_free_badge.then(|| pop::badge(p, opencode_i18n::t!("model.tag.free"))))
        .children(item.latest.then(|| pop::badge(p, opencode_i18n::t!("model.tag.latest"))));
    let budget = s.model_budget(&key);
    let effort_label = lit.then(|| {
        let effort = s.model_effort(&key).unwrap_or_default();
        if effort.is_empty() { opencode_i18n::t!("common.default").to_owned() } else { capitalize(&effort) }
    });
    let variant = effort_label.as_ref().map(|label| {
        row().key("variant").shrink().min_w(0.0).max_w(VARIANT_W).center_y()
            .child(text(label.clone()).font(UI).color(p.muted).shrink().truncate())
            .child(icon(&ic::CHEVRON_RIGHT, pop::SLOT).mirror_in_rtl().color(p.icon_muted).offset(0.0, 0.5))
    });
    let mut desc_parts: Vec<&str> = Vec::new();
    if starred {
        desc_parts.push(opencode_i18n::t!("rune.model.favorited"));
    }
    if !item.note.is_empty() {
        desc_parts.push(&item.note);
    }
    if show_free_badge {
        desc_parts.push(opencode_i18n::t!("model.tag.free"));
    }
    if item.latest {
        desc_parts.push(opencode_i18n::t!("model.tag.latest"));
    }
    if let Some(label) = effort_label.as_deref() {
        desc_parts.push(label);
    }
    if let Some((label, _)) = budget.as_ref() {
        desc_parts.push(label.as_str());
    }
    let mut r = row()
        .key(format!("option-{key}"))
        .role("option")
        .label(item.label.clone())
        .checked(selected)
        .transition(Transition::none())
        .h(LIST.row_h)
        .w_full()
        .pl(LIST.pad_l)
        .pr(LIST.pad_r)
        .gap(LIST.gap)
        .center_y()
        .radius(LIST.row_radius)
        .on_press_tx(move |s: &mut S, tx: &mut Tx| s.choose_picker_tx(&pick, tx))
        .child(row().key("check").size(pop::SLOT, pop::SLOT).center().children(selected.then(|| icon(&ic::CHECK, pop::SLOT).color(p.icon))))
        .child(words)
        .children((!lit).then_some(budget.as_ref()).flatten().map(|(label, reached)|
            text(label.clone()).font(UI).color(if *reached { p.v2.danger.fg } else { p.faint })))
        .children(variant);
    if !desc_parts.is_empty() {
        r = r.description(desc_parts.join(", "));
    }
    hover::row::<S>(r, &key).children(flyout::anchor(s, &key))
}

fn search_match(name: &str, query: &str) -> Option<std::ops::Range<usize>> {
    let needle = query.trim().to_lowercase();
    let hay = name.to_lowercase();
    if needle.is_empty() || hay.len() != name.len() {
        return None;
    }
    hay.find(&needle).map(|at| at..at + needle.len())
}

fn model_action<S: PickerHost>(p: &Pal, action: ModelAction) -> El {
    let (key, glyph) = match action {
        ModelAction::Connect => ("picker-connect", &ic::PLUS),
        ModelAction::Manage => ("picker-manage", &ic::OUTLINE_SLIDERS),
    };
    pop::search_button::<S>(p, key, glyph, action.label(), move |s: &mut S, tx: &mut Tx| {
        tx.instant();
        s.close_picker(false);
        match action {
            ModelAction::Manage => s.pickers_mut().open_manage(),
            ModelAction::Connect => s.picker_model_action(action, tx),
        }
    })
    .help_above()
}