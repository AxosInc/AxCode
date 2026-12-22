
use crate::focus::FocusExt;
use opencode_kit::model::capitalize;
use rune::{Align, Color, El, Side, Spring, Tx, col, el, icon, row, text};
use rune_theme_opencode::icons as ic;

use super::{ADD_PROJECT_KEY, Kind, PickerHost};
use crate::palette::Pal;
use crate::popover::{self as pop, MENU, Opt};
use crate::style::UI;

pub fn layer<S: PickerHost>(s: &S, p: &Pal) -> Vec<El> {
    if crate::style::narrow() && s.pickers().open().is_some_and(|k| k != Kind::Project) {
        let win_h = rune::memo::layout_with("zoom", |r| r[3]).unwrap_or(800.0);
        return super::drawer::layer(s, p, win_h);
    }
    match s.pickers().open() {
        None => super::manage::layer(s, p),
        Some(Kind::Model) => super::dialog::layer(s, p),
        Some(_) => vec![
            pop::scrim::<S>("picker-dismiss", |s: &mut S, tx| s.close_picker_with(super::menu::CloseReason::Outside, tx))
                .press_on_down()
                .press_focuses_below(),
            picker(s, p),
        ],
    }
}

const BUTTON: rune::TextStyle = UI.features("\"tnum\"");
pub const TRIGGER_BADGE: rune::TextStyle = rune::TextStyle::new(11.0, 530.0).lh(11.0).tracking(0.05).features("\"tnum\"");

fn format_trigger_money(value: f64) -> String {
    if value > 0.0 && value < 0.01 {
        return format!("< {}", opencode_i18n::usd(0.01, 2)).replacen("< ", "<", 1);
    }
    let whole = (value - value.trunc()).abs() < 1e-9;
    opencode_i18n::usd(value, if whole { 0 } else { 2 })
}

pub fn model_trigger_badge<S: PickerHost>(s: &S, model_key: &str) -> Option<(String, bool)> {
    let pk = s.pickers();
    let model = pk.models.iter().find(|m| m.key == model_key)?;
    if model.free {
        return Some((opencode_i18n::t!("model.tag.free").into(), false));
    }
    let left = s.model_budget_left(model_key)?;
    if left <= 0.0 {
        return None;
    }
    let context = pk.limits.get(model_key).copied().unwrap_or(0) as f64;
    let input_cost = pk.input_costs.get(model_key).copied().unwrap_or(0.0);
    let request = (context / 1_000_000.0) * input_cost;
    if left < request {
        Some((opencode_i18n::t!("usage.budget.left", amount = format_trigger_money(left)), true))
    } else if left < request * 3.0 {
        Some((opencode_i18n::t!("usage.budget.left", amount = format_trigger_money(left)), false))
    } else {
        None
    }
}

pub fn trigger<S: PickerHost>(s: &S, p: &Pal, kind: Kind, label: &str, color: Color, chevron: bool) -> El {
    let open = s.pickers().open() == Some(kind);
    let label = text(label.to_owned()).font(BUTTON).color(if open { p.text } else { color }).truncate_fade();
    wrap(s, p, kind, crate::composer::ghost_with(p, kind.key(), label, chevron, open))
}

pub fn model_trigger<S: PickerHost>(s: &S, p: &Pal, provider: Option<&str>, model: &str, badge: Option<(&str, bool)>, chevron: bool) -> El {
    let name = text(model.to_owned()).key("model-name").font(BUTTON).color(p.muted).shrink().truncate_fade();
    let label = row().key("model-label").shrink().min_w(0.0).center_y().children(provider.map(|provider| {
        text(provider.to_owned()).key("model-provider").font(BUTTON).color(p.faint).shrink().truncate_fade()
    }));
    let label = if provider.is_some() { label.child(crate::composer::slash(p, 6.0)) } else { label };
    let label = label.child(name);
    let body = match badge {
        Some((words, danger)) => {
            let (fill, border, ink) = if danger { (p.danger_bg, p.danger_border, p.danger) } else { (p.layer2, p.border, p.muted) };
            let tag = row()
                .key("model-trigger-badge")
                .role("status")
                .label(words.to_owned())
                .h(16.0)
                .px(4.0)
                .center()
                .radius(2.0)
                .fill(fill)
                .border(0.5, border)
                .child(text(words.to_owned()).font(TRIGGER_BADGE).color(ink).a11y_hidden());
            row().shrink().min_w(0.0).gap(4.0).center_y().child(label).child(tag)
        }
        None => label,
    };
    wrap(s, p, Kind::Model, crate::composer::ghost_with(p, Kind::Model.key(), body, chevron, false))
}

fn wrap<S: PickerHost>(s: &S, p: &Pal, kind: Kind, button: El) -> El {
    let open_here = s.pickers().open() == Some(kind);
    let mut button = button.label(kind.choose_label()).motion(Spring::NONE);
    if kind != Kind::Model {
        button = button.expanded(open_here);
    }
    if open_here && kind != Kind::Model {
        button = button.fill(p.pressed).hover(Color::TRANSPARENT);
    }
    if !open_here && !(crate::style::narrow() && kind != Kind::Project) {
        button = button.help(kind.choose_label()).help_above();
        if let Some(bind) = match kind {
            Kind::Agent => Some(opencode_ui::keymap::Bind::Agent),
            Kind::Model => Some(opencode_ui::keymap::Bind::Model),
            Kind::Effort => Some(opencode_ui::keymap::Bind::Variant),
            Kind::Speed | Kind::Project => None,
        } {
            button = button.help_keys(bind.keycaps());
        }
        if kind == Kind::Speed {
            use opencode_ui::keymap::{overrides, sequence};
            let strokes = sequence::first(super::speed::CYCLE_COMMAND)
                .unwrap_or_else(|| overrides::command(super::speed::CYCLE_COMMAND).and_then(|k| k.chords().first().copied()).into_iter().collect());
            if !strokes.is_empty() {
                button = button.help_keys(sequence::caps(&strokes));
            }
        }
    }
    let button = button.on_press_tx(move |s: &mut S, tx: &mut Tx| open::<S>(s, kind, tx));
    if kind == Kind::Model { button } else { button.press_on_down() }
}

pub fn agent_icon<S: PickerHost>(s: &S, p: &Pal, name: &str) -> El {
    let open_here = s.pickers().open() == Some(Kind::Agent);
    let b = el()
        .key(Kind::Agent.key())
        .role("button")
        .label_static(opencode_i18n::t!("ui.promptInput.chooseAgent"))
        .expanded(open_here)
        .size(28.0, 28.0)
        .radius(6.0)
        .center()
        .motion(Spring::NONE)
        .focus_inset(p)
        .child(icon(&ic::BRAIN, 16.0).color(if open_here { p.icon } else { p.icon_muted }))
        .on_press_tx(|s: &mut S, tx: &mut Tx| open::<S>(s, Kind::Agent, tx))
        .press_on_down();
    if open_here {
        b.fill(p.pressed)
    } else {
        b.help(format!("{} ({name})", opencode_i18n::t!("ui.promptInput.chooseAgent")))
            .help_above()
            .hover(p.hover)
            .press(p.pressed)
    }
}

fn open<S: PickerHost>(s: &mut S, kind: Kind, tx: &mut Tx) {
    let pointer = !tx.by_keys() && !tx.focus_visible() && tx.focused() == Some(kind.key());
    let gesture = if pointer {
        super::menu::Gesture::Pointer
    } else {
        super::menu::Gesture::Keyboard(super::menu::EntryFocus::First)
    };
    s.open_picker_with(kind, gesture, tx);
    match s.pickers().open() {
        Some(Kind::Model) => tx.instant(),
        Some(_) => pop::motion::opening(s.knobs(), tx),
        None => {}
    }
}

pub fn triggers<S: PickerHost>(s: &S, p: &Pal) -> Vec<El> {
    let selected = s.selection();
    let model = selected.model;
    let mut out = Vec::new();
    if s.picker_show_agent() {
        out.push(trigger(s, p, Kind::Agent, &capitalize(&selected.agent), p.muted, true));
    }
    let name = s.pickers().composer_model_name(&model);
    let provider = s.pickers().provider_label(&model);
    let badge = model_trigger_badge(s, &model.key());
    out.push(model_trigger(s, p, provider.as_deref(), &name, badge.as_ref().map(|(l, d)| (l.as_str(), *d)), true).shrink().min_w(0.0));
    if s.has_effort() {
        out.push(effort_trigger(s, p, &model.variant, true));
    }
    if s.speed_shown() {
        out.push(speed_trigger(s, p, true));
    }
    out
}

pub fn speed_trigger<S: PickerHost>(s: &S, p: &Pal, chevron: bool) -> El {
    trigger(s, p, Kind::Speed, &capitalize(&s.picker_current(Kind::Speed)), p.muted, chevron)
}

pub fn effort_trigger<S: PickerHost>(s: &S, p: &Pal, variant: &str, chevron: bool) -> El {
    let default = variant.is_empty() || variant == "default";
    let label = if default { opencode_i18n::t!("common.default").to_owned() } else { capitalize(variant) };
    let button = trigger(s, p, Kind::Effort, &label, p.muted, chevron);
    let shown = crate::style::hover_none() || !default || s.pickers().open() == Some(Kind::Effort) || s.pickers().composer_hovered;
    let button = if shown { button } else { button.group_opacity(0.0, 1.0) };
    el().key("effort-slot").hover_group_focus().hover_motion(rune::Anim::INSTANT, rune::Anim::INSTANT).child(button)
}

pub fn picker<S: PickerHost>(s: &S, p: &Pal) -> El {
    let Some(kind) = s.pickers().open() else { return el() };
    let active = s.picker_active();
    let selected = s.picker_current(kind);
    let items = s.picker_items();
    let hug = |gap: f32| {
        let label = items.iter().map(|i| rune::text::measure(&i.label, &[], crate::style::UI, None).0).fold(0.0, f32::max);
        label + gap + pop::SLOT + MENU.pad_l + MENU.pad_r + 2.0 * MENU.inset
    };
    let width = match kind {
        Kind::Project => 240.0,
        Kind::Agent => hug(24.0),
        Kind::Effort | Kind::Speed | Kind::Model => hug(MENU.gap).max(160.0),
    };
    let mut menu = pop::surface::<S>(p, MENU, format!("picker-{}", kind.key()), kind.choose_label())
        .w(width)
        .focusable(true)
        .tab_index(-1)
        .no_focus_ring()
        .on_key(|s: &mut S, ev, tx| s.picker_key(ev, tx));
    let mut list = pop::List::new("picker-options", MENU);
    let mut footer: Option<El> = None;
    let mut group = "";
    for item in &items {
        let is_add = kind == Kind::Project && item.key == ADD_PROJECT_KEY;
        if !is_add && !item.group.is_empty() && item.group != group {
            let heading = if item.heading.is_empty() { item.group.as_str() } else { item.heading.as_str() };
            list.header(p, format!("group-{}", item.group), heading);
            group = &item.group;
        }
        let key = item.key.clone();
        let is_active = active.as_deref() == Some(key.as_str());
        let mut o = Opt::new(format!("option-{key}"), item.label.clone()).active(is_active).checked(!is_add && item.key == selected);
        if is_add {
            o = o.role("menuitem").lead(icon(&ic::PLUS, 16.0).color(p.icon_muted)).trailing(pop::hint(p, &crate::keymap::Bind::OpenProject.label()));
        } else {
            o = o.slides();
            if kind == Kind::Project && let Some(lead) = s.picker_project_lead(p, &item.key, &item.label) {
                o = o.lead(lead);
            }
        }
        let hover_key = key.clone();
        let row = pop::option_tx(
            p,
            MENU,
            o,
            move |s: &mut S, tx: &mut Tx| s.hover_picker_option(hover_key.clone(), tx),
            move |s: &mut S, tx: &mut Tx| s.choose_picker_tx(&key, tx),
        )
        .focusable(true)
        .tab_index(-1)
        .no_focus_ring();
        if is_add {
            footer = Some(row);
        } else {
            list.option(row, is_active);
        }
    }
    list.slide(s.knobs(), p, &s.pickers().search.text);
    let listed = !list.is_empty();
    if listed {
        menu = menu.child(list.build("picker-scroll", 240.0));
    }
    if let Some(add_row) = footer {
        if listed {
            menu = menu.child(pop::divider(p, "picker-add-divider"));
        }
        menu = menu.child(col().key("picker-footer").w_full().padding(MENU.inset).child(add_row));
    }
    pop::place(s.knobs(), menu, kind.key(), Side::Top, Align::Start, 6.0)
}