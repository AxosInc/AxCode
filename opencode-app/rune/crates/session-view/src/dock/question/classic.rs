
use std::f32::consts::PI;

use rune::{Anim, Color, Curve, Easing, El, Key, KeyEvent, Shadow, Spring, TextEdit, TextStyle, Tx, col, el, icon, row, spacer, text};
use rune_theme_opencode::icons as ic;

use super::*;
use crate::dock::{BUTTON, Variant, button, face_transition};
use crate::focus::FocusExt;
use crate::palette::{Elevate as _, Pal};
use crate::style::readable;

const HEAD: TextStyle = TextStyle::new(13.0, 440.0).lh(16.0);
pub(super) const QUESTION: TextStyle = TextStyle::new(13.0, 530.0).lh(16.0);
const HINT: TextStyle = TextStyle::new(13.0, 440.0).lh(20.0);
pub(super) const LABEL: TextStyle = TextStyle::new(13.0, 440.0).lh(20.0).tracking(-0.04);
pub(super) const DESC: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0).tracking(0.05);
pub(super) const INPUT: TextStyle = TextStyle::new(13.0, 440.0).lh(18.0);
const KEY: TextStyle = TextStyle::new(10.0, 400.0).lh(11.0).tracking(0.05).features("\"tnum\", \"lnum\"");
fn custom_label() -> &'static str {
    opencode_i18n::t!("ui.question.custom.answerPlaceholder")
}
const TRAY_H: f32 = 57.0;
const TUCK: f32 = 9.0;
pub(super) const PANE_GAP: f32 = 8.0;
pub(super) const MIN_H: f32 = 240.0;
const FOLD: Spring = Spring::new(0.3, 0.0);
const MAC: bool = cfg!(target_os = "macos");

pub fn face<S: DockHost>(s: &S, p: &Pal) -> Option<Vec<El>> {
    let f = asking(s)?;
    let (tab, focus) = place(s, &f);
    let field = &f.fields[tab];
    let multi = f.multi(tab);
    let k = f.key(tab);
    let editing = editing(s, &f, tab);
    let list = rows(field);
    let picks = s.dock().picks.get(&k).cloned().unwrap_or_default();
    let total = f.fields.len();
    let d = s.dock();
    let minimized = d.minimized;
    let ring = d.keyboard && !editing;
    let fade = || face_transition(s.knobs());
    let max = s.dock_pane_h().map(|h| (h - PANE_GAP).max(MIN_H));
    let live = !super::busy(s, &f);

    let title = if total == 1 { opencode_i18n::t!("session.question.title").to_owned() } else { opencode_i18n::t!("session.question.progress", current = tab + 1, total = total) };
    let top = row()
        .key("q-top")
        .w_full()
        .min_h(28.0)
        .gap(12.0)
        .center_y()
        .child(text(title).key("q-title").font(HEAD).color(p.muted).wrap_anywhere().shrink())
        .child(spacer())
        .child(row().key("q-header-actions").gap(8.0).center_y().children((total > 1).then(|| progress(s, p, &f, tab, live))).child(chevron::<S>(p, minimized, live)));
    let text_of = if field.description.is_empty() { &field.title } else { &field.description };
    let question = text(text_of.clone()).key("q-text").font(QUESTION).color(p.text).wrap_anywhere();
    let question = readable(p, if minimized { question.max_lines(3) } else { question });
    let hint = if multi { opencode_i18n::t!("ui.question.classic.multiHint") } else { opencode_i18n::t!("ui.question.singleHint") };
    let text_and_hint = col().w_full().gap(8.0).child(question).children((!minimized).then(|| text(hint).key("q-hint").font(HINT).color(p.faint).wrap()));
    let details = crate::scroller::scroller(format!("q-details-{tab}")).hidden(col().w_full().shrink().min_h(0.0), text_and_hint);
    let details = match max {
        Some(m) => details.max_h(((m - 120.0) * 0.45).max(48.0)),
        None => details,
    };
    let header = col().key("q-header").w_full().gap(4.0).child(top).child(details);

    let folded = minimized.then(|| el().key("q-folded").w_full().h(0.0));
    let options = (!minimized).then(|| {
        let mut answers = col()
            .key(format!("q-options-{tab}"))
            .w_full()
            .gap(6.0)
            .role(if multi { "group" } else { "radiogroup" })
            .on_key(|s: &mut S, ev, tx| super::key(s, ev, tx));
        for (i, (value, label, desc)) in list.iter().enumerate() {
            let picked = picks.contains(value);
            let card = card(p, picked, ring && focus == i, d.keyboard)
                .key(format!("q-opt-{i}"))
                .role(if multi { "checkbox" } else { "radio" })
                .label(label.clone())
                .checked(picked)
                .no_focus_ring()
                .items_start()
                .padding(10.0)
                .child(mark(p, multi, picked, d.keyboard))
                .child(
                    col()
                        .key("main")
                        .grow(1.0)
                        .shrink()
                        .gap(4.0)
                        .child(text(label.clone()).key("label").dir(rune::Direction::Auto).font(LABEL).color(p.text).wrap_anywhere())
                        .children((!desc.is_empty()).then(|| text(desc.clone()).key("description").dir(rune::Direction::Auto).font(DESC).color(p.muted).wrap_anywhere())),
                )
                .children((i < 9).then(|| shortcut(p, i + 1, picked, d.keyboard)));
            let card = if live {
                card.on_press_tx(move |s: &mut S, tx: &mut Tx| {
                    let Some(f) = asking(s) else { return };
                    let (tab, _) = place(s, &f);
                    select(s, &f, tab, i);
                    let d = dock(s, &f);
                    (d.focus, d.keyboard) = (i, tx.focus_visible());
                })
            } else {
                card.disabled(true).focusable(false)
            };
            answers = answers.child(card);
        }
        if has_custom(field) {
            answers = answers.child(custom(s, p, &f, tab, multi, editing, ring && focus >= list.len()));
        }
        crate::scroller::scroller(format!("q-scroll-{tab}")).hidden(col().w_full().shrink().min_h(0.0).mx(-4.0).my(-4.0).transition(fade()), answers.padding(4.0))
    });

    let body = col()
        .key("question")
        .w_full()
        .pt(8.0)
        .px(12.0)
        .pb(12.0)
        .gap(16.0)
        .radius(10.0)
        .fill(p.bg_base)
        .transition(fade())
        .child(header)
        .children(options)
        .children(folded);
    let body = body.elevate(p.raised);
    let body = match max {
        Some(m) => body.max_h((m - (TRAY_H - TUCK)).max(0.0)),
        None => body,
    };

    let last = f.last(tab);
    let advance_w = [opencode_i18n::t!("ui.common.next"), opencode_i18n::t!("ui.common.submit")].map(|l| rune::text::measure(l, &[], BUTTON, None).0).into_iter().fold(0.0, f32::max) + 30.0;
    let submit = submit_hint(s.dock_question_submit());
    let back = if MAC { "⌘[".to_owned() } else { format!("{}+←", opencode_i18n::t!("common.key.alt")) };
    let footer = row()
        .key("question-footer")
        .w_full()
        .mt(-TUCK)
        .pt(16.0)
        .pb(8.0)
        .px(8.0)
        .corners([0.0, 0.0, 10.0, 10.0])
        .fill(p.layer1)
        .border_sides([0.5, 0.5, 0.5, 0.5], p.border)
        .border_layout()
        .paint_order(-1)
        .center_y()
        .transition(fade())
        .child({
            let b = button(p, "q-dismiss", opencode_i18n::t!("ui.common.dismiss"), Variant::GhostMuted, None, live).help(format!("{} Esc", opencode_i18n::t!("ui.common.dismiss"))).help_above();
            if live { b.on_press_tx(|s: &mut S, tx: &mut Tx| if let Some(f) = asking(s) { dismiss(s, &f, tx) }) } else { b }
        })
        .child(spacer())
        .child(
            row()
                .key("q-actions")
                .gap(8.0)
                .children((tab > 0).then(|| {
                    let b = button(p, "q-back", opencode_i18n::t!("ui.common.back"), Variant::Neutral, None, live).help(format!("{} {back}", opencode_i18n::t!("ui.common.back"))).help_above();
                    if live {
                        b.on_press_tx(|s: &mut S, tx: &mut Tx| {
                            let Some(f) = asking(s) else { return };
                            let (tab, _) = place(s, &f);
                            jump(s, &f, tab.saturating_sub(1), tx);
                        })
                    } else {
                        b
                    }
                }))
                .child({
                    let label = if last { opencode_i18n::t!("ui.common.submit") } else { opencode_i18n::t!("ui.common.next") };
                    let b = button(p, "q-next", label, if last { Variant::Contrast } else { Variant::Neutral }, None, live)
                        .w(advance_w)
                        .justify_center()
                        .help(format!("{label} {submit}"))
                        .help_above();
                    if live { b.on_press_tx(|s: &mut S, tx: &mut Tx| if let Some(f) = asking(s) { next(s, &f, tx) }) } else { b }
                }),
        );
    Some(vec![body, footer])
}

pub(super) fn feedback(keyboard: bool) -> Anim {
    if keyboard { Anim::INSTANT } else { Anim::new(Curve::tween(0.12, Easing::EASE)) }
}

fn card(p: &Pal, picked: bool, ring: bool, keyboard: bool) -> El {
    let ease = feedback(keyboard);
    let wash = p.layer2;
    let c = row().w_full().gap(8.0).radius(6.0).fill(p.bg_base).motion(Spring::NONE).hover_motion(ease, ease);
    let c = if picked {
        let [far, near, edge_ring, edge] = p.raised;
        c.box_shadow(edge).box_shadow(edge_ring).box_shadow(near).box_shadow(far)
    } else {
        c.hover(p.layer1).box_shadow(Shadow { spread: 0.5, color: p.border, inset: true, ..Shadow::default() })
    };
    let c = if ring { c.box_shadow(Shadow { spread: if p.forced { 3.0 } else { crate::focus::WIDTH }, color: p.q.focus, inset: true, ..Shadow::default() }) } else { c };
    c.child(el().key("wash").absolute(0.0, 0.0).w_full().h_full().radius(6.0).fill(wash).opacity(if picked { 1.0 } else { 0.0 }).opacity_motion(ease))
}

pub(super) fn progress<S: DockHost>(s: &S, p: &Pal, f: &Form, tab: usize, live: bool) -> El {
    row().key("q-progress").gap(2.0).center_y().children((0..f.fields.len()).map(|i| {
        let color = if i == tab { p.icon_muted } else if answered(s, f, i) { p.bg_accent } else { p.q.layer4 };
        let seg = el()
            .key(format!("q-seg-{i}"))
            .role("button")
            .label(opencode_i18n::t!("ui.tool.questions.numbered", number = i + 1))
            .size(20.0, 20.0)
            .radius(4.0)
            .focus_inset(p)
            .center()
            .child(el().key("bar").size(14.0, 2.0).fill(color));
        if live {
            seg.hover(p.hover).on_press_tx(move |s: &mut S, tx: &mut Tx| {
                if let Some(f) = asking(s) {
                    jump(s, &f, i, tx)
                }
            })
        } else {
            seg.disabled(true).focusable(false).hit().cursor(rune::Cursor::NotAllowed)
        }
    }))
}

fn chevron<S: DockHost>(p: &Pal, minimized: bool, live: bool) -> El {
    let label = if minimized { opencode_i18n::t!("session.question.restore") } else { opencode_i18n::t!("session.question.minimize") };
    let b = el()
        .key("q-minimize")
        .role("button")
        .label(label)
        .expanded(!minimized)
        .size(28.0, 28.0)
        .radius(6.0)
        .center()
        .child(icon(&ic::CHEVRON_DOWN, 16.0).color(p.icon_muted).rotate(if minimized { PI } else { 0.0 }).rotate_motion(FOLD));
    if live {
        b.focus_default(p).help(label).help_above().hover(p.hover).press(p.pressed).on_press_tx(|s: &mut S, tx: &mut Tx| {
            let Some(f) = asking(s) else { return };
            tx.motion_curve(FOLD);
            let (tab, _) = place(s, &f);
            stop_typing(s, &f, tab);
            let focus = pick_focus(s, &f, tab);
            let d = dock(s, &f);
            d.minimized = !d.minimized;
            d.focus = focus;
            d.keyboard = false;
        })
    } else {
        b.opacity(0.5).disabled(true).focusable(false)
    }
}

pub(super) fn mark(p: &Pal, multi: bool, picked: bool, keyboard: bool) -> El {
    let b = el().key("box").size(16.0, 16.0).center().radius(if multi { 4.0 } else { 8.0 }).motion(Spring::NONE);
    let b = if picked {
        b.fill(p.bg_accent).gradient(Color::WHITE.alpha(0.2), Color::WHITE.alpha(0.0))
    } else {
        b.fill(p.bg_base).gradient(Color::WHITE.alpha(0.06), Color::WHITE.alpha(0.0))
    };
    let b = if picked && !multi { b } else { b.box_shadow(Shadow { spread: 0.5, color: p.q.border_strong, inset: true, ..Shadow::default() }) };
    let inner = if multi {
        icon(&ic::CHECK, 16.0).key("check").color(p.icon_contrast)
    } else {
        el().key("dot").size(6.0, 6.0).radius(3.0).fill(p.q.dot).box_shadow(Shadow { y: 0.5, blur: 0.5, color: Color::BLACK.alpha(0.4), ..Shadow::default() })
    };
    el().key("mark").size(16.0, 20.0).center().child(b.child(inner.opacity(if picked { 1.0 } else { 0.0 }).opacity_motion(feedback(keyboard))))
}

pub(super) fn shortcut(p: &Pal, n: usize, picked: bool, keyboard: bool) -> El {
    let ease = feedback(keyboard);
    let layer = |key: &'static str, on: bool| el().key(key).absolute(0.0, 0.0).w_full().h_full().radius(2.0).opacity(if on { 1.0 } else { 0.0 }).opacity_motion(ease);
    let fill = layer("fill", !picked).fill(p.layer3);
    let ring = layer("ring", picked).box_shadow(Shadow { spread: 1.0, color: p.q.border_strong, inset: true, ..Shadow::default() });
    let cap = row().key("cap").h(14.0).min_w(14.0).px(4.0).center().radius(2.0).child(fill).child(ring);
    row().key("shortcut").h(20.0).self_center().center_y().child(cap.child(text(n.to_string()).font(KEY).color(p.muted)))
}

fn custom<S: DockHost>(s: &S, p: &Pal, f: &Form, tab: usize, multi: bool, editing: bool, ring: bool) -> El {
    let live = !super::busy(s, f);
    let field = &f.fields[tab];
    let k = f.key(tab);
    let i = rows(field).len();
    let on = s.dock().custom_on(&k);
    let edit = s.dock().typed.get(&k).cloned().unwrap_or_else(|| TextEdit::new(""));
    let (id, field_key) = (f.id.clone(), field.key.clone());
    let mut input = crate::style::field(&edit, INPUT)
        .key("q-input")
        .spellcheck(s.composer_spellcheck())
        .label(custom_label())
        .dir(rune::Direction::Auto)
        .w_full()
        .color(p.text)
        .placeholder(custom_label(), if editing { p.faint } else { p.text })
        .caret(p.text, p.selection).selection_style(p.field_selection);
    if live {
        input = input
            .on_edit(move |s: &mut S| s.dock_mut().typed_mut(&id, &field_key))
            .on_focus_change(|s: &mut S, focused: bool, _tx: &mut Tx| {
                if focused {
                    s.composer_edit_mut().focused = false;
                    if let Some(f) = asking(s) {
                        let (tab, _) = place(s, &f);
                        let d = dock(s, &f);
                        d.focus = rows(&f.fields[tab]).len();
                        d.keyboard = false;
                    }
                }
            })
            .on_input_change(|s: &mut S, _| {
                let Some(f) = asking(s) else { return };
                let (tab, _) = place(s, &f);
                let k = f.key(tab);
                let d = dock(s, &f);
                d.custom.insert(k.clone());
                if !f.multi(tab) {
                    d.picks.remove(&k);
                }
            })
            .on_input_key(|s: &mut S, ev, tx| typed_key(s, ev, tx));
    } else {
        input = input.disabled(true).focusable(false);
    }
    let input = crate::scroller::scroller(format!("q-input-scroll-{tab}")).build::<S>(p, col().grow(1.0).min_w(0.0).max_h(FIELD_MAX_H), input);
    let input = if editing {
        let lit = Color::WHITE.alpha(0.02);
        row()
            .key("q-field")
            .grow(1.0)
            .min_w(0.0)
            .min_h(28.0)
            .px(8.0)
            .pt(5.0)
            .pb(5.0)
            .radius(6.0)
            .fill(p.bg_base)
            .gradient(lit, Color::WHITE.alpha(0.0))
            .box_shadow(Shadow { spread: 1.0, color: p.q.focus, inset: true, ..Shadow::default() })
            .child(input)
    } else {
        row().key("q-field").grow(1.0).min_w(0.0).min_h(28.0).pt(5.0).pb(5.0).child(input)
    };
    let keyboard = s.dock().keyboard;
    let mark_el = mark(p, multi, on, keyboard).key("q-custom-mark").mt(4.0).role(if multi { "checkbox" } else { "radio" }).label(custom_label());
    let mark_el = if live {
        mark_el.cursor(rune::Cursor::Pointer).on_press_tx(|s: &mut S, _: &mut Tx| {
            let Some(f) = asking(s) else { return };
            let (tab, _) = place(s, &f);
            toggle_custom(s, &f, tab);
            dock(s, &f).keyboard = false;
        })
    } else {
        mark_el.disabled(true).focusable(false)
    };
    let row_card = card(p, on, ring, keyboard)
        .key("q-custom")
        .role(if multi { "checkbox" } else { "radio" })
        .label(custom_label())
        .checked(on)
        .no_focus_ring()
        .min_h(40.0)
        .px(10.0)
        .pt(6.0)
        .pb(6.0)
        .items_start()
        .child(mark_el)
        .child(input)
        .children((i < 9).then(|| shortcut(p, i + 1, on, keyboard)));
    if live {
        row_card.on_press_tx(|s: &mut S, _: &mut Tx| {
            let Some(f) = asking(s) else { return };
            let (tab, _) = place(s, &f);
            start_typing(s, &f, tab);
            dock(s, &f).keyboard = false;
        })
    } else {
        row_card.disabled(true).focusable(false)
    }
}

pub(super) fn back(ev: &KeyEvent) -> bool {
    let m = ev.mods;
    if MAC {
        return matches!(ev.key, Key::Command('[')) && !m.ctrl && !m.alt;
    }
    ev.key == Key::Left && m.alt && !m.ctrl && !m.cmd
}

pub(super) fn advance(ev: &KeyEvent) -> bool {
    ev.key == Key::Enter && (ev.mods.cmd || ev.mods.ctrl) && !ev.mods.alt
}

pub fn key<S: DockHost>(s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(f) = asking(s) else { return false };
    if !super::focus_in_dock(tx.focused()) {
        return false;
    }
    let (tab, focus) = place(s, &f);
    let field = &f.fields[tab];
    let n = rows(field).len();
    let focus = focused_option(tx.focused(), n, has_custom(field)).unwrap_or(focus);
    let count = count(field);
    let minimized = s.dock().minimized;
    if super::busy(s, &f) {
        return ev.key == Key::Escape || back(ev) || advance(ev);
    }
    if ev.key == Key::Escape {
        dock(s, &f).keyboard = true;
        dismiss(s, &f, tx);
        return true;
    }
    if back(ev) {
        dock(s, &f).keyboard = true;
        if tab > 0 {
            jump(s, &f, tab - 1, tx);
        }
        return true;
    }
    if advance(ev) {
        dock(s, &f).keyboard = true;
        next(s, &f, tx);
        return true;
    }
    let m = ev.mods;
    if editing(s, &f, tab) || tx.focused() == Some("q-input") || m.alt || m.ctrl || m.cmd || matches!(ev.key, Key::Command(_)) {
        return false;
    }
    let digit = match &ev.key {
        Key::Text(t) if t.chars().count() == 1 => t.chars().next().and_then(|c| c.to_digit(10)).filter(|d| *d >= 1).map(|d| d as usize - 1),
        _ => None,
    };
    if let Some(i) = digit {
        if minimized || i >= count {
            return false;
        }
        dock(s, &f).keyboard = true;
        if i == n {
            toggle_custom(s, &f, tab);
        } else {
            select(s, &f, tab, i);
            dock(s, &f).focus = i;
        }
        reveal(s, tx);
        return true;
    }
    if minimized || !focus_in_options(tx.focused()) {
        return false;
    }
    let rtl = opencode_i18n::direction() == opencode_i18n::Direction::Rtl;
    let to = match &ev.key {
        Key::Left if rtl => Some((focus + 1).min(count - 1)),
        Key::Right if rtl => Some(focus.saturating_sub(1)),
        Key::Down | Key::Right => Some((focus + 1).min(count - 1)),
        Key::Up | Key::Left => Some(focus.saturating_sub(1)),
        Key::Home => Some(0),
        Key::End => Some(count - 1),
        _ => None,
    };
    if let Some(to) = to {
        tx.instant();
        let d = dock(s, &f);
        (d.focus, d.keyboard) = (to, true);
        if to >= n && ev.key != Key::Home {
            enter_field(s, &f, tab);
        }
        reveal(s, tx);
        return true;
    }
    let space = matches!(&ev.key, Key::Text(t) if t == " ");
    let enter = enter(ev, s.dock_question_submit());
    if !space && enter.is_none() {
        return false;
    }
    if tx.key_repeat() {
        return true;
    }
    dock(s, &f).keyboard = true;
    match enter {
        Some(Enter::Submit) if focus < n => {
            if !f.multi(tab) {
                select(s, &f, tab, focus);
            }
            next(s, &f, tx);
        }
        Some(Enter::Submit) if f.multi(tab) => next(s, &f, tx),
        Some(Enter::Submit) if s.dock().typed.get(&f.key(tab)).is_none_or(|t| t.text.trim().is_empty()) => toggle_custom(s, &f, tab),
        Some(Enter::Submit) => {
            let k = f.key(tab);
            let d = s.dock_mut();
            d.custom.insert(k.clone());
            d.picks.remove(&k);
            next(s, &f, tx);
        }
        _ if focus >= n => toggle_custom(s, &f, tab),
        _ => select(s, &f, tab, focus),
    }
    true
}

pub(super) fn enter_field<S: DockHost>(s: &mut S, f: &Form, tab: usize) {
    s.composer_edit_mut().focused = false;
    s.dock_mut().typed_mut(&f.id, &f.fields[tab].key).focused = true;
}

fn typed_key<S: DockHost>(s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(f) = asking(s) else { return false };
    let (tab, _) = place(s, &f);
    if super::busy(s, &f) {
        return ev.key == Key::Escape || back(ev) || advance(ev);
    }
    let n = rows(&f.fields[tab]).len();
    let m = ev.mods;
    if ev.key == Key::Escape {
        stop_typing(s, &f, tab);
        let d = dock(s, &f);
        (d.focus, d.keyboard) = (n, true);
        reveal(s, tx);
        return true;
    }
    if advance(ev) || back(ev) {
        stop_typing(s, &f, tab);
        return key(s, ev, tx);
    }
    let at_start = s.dock().typed.get(&f.key(tab)).is_none_or(|t| !t.is_composing() && t.focus == 0 && t.anchor == 0);
    if ev.key == Key::Up && n > 0 && at_start && !m.shift && !m.alt && !m.cmd && !m.ctrl {
        tx.instant();
        stop_typing(s, &f, tab);
        let d = dock(s, &f);
        (d.focus, d.keyboard) = (n - 1, true);
        reveal(s, tx);
        return true;
    }
    if !m.cmd && !m.ctrl {
        match enter(ev, s.dock_question_submit()) {
            Some(Enter::Submit) => {
                if !tx.key_repeat() {
                    dock(s, &f).keyboard = true;
                    next(s, &f, tx);
                }
                return true;
            }
            Some(Enter::Select) if !m.shift => {
                insert_typed_newline(s, &f, tab);
                return true;
            }
            _ => {}
        }
    }
    s.dock_shortcut(ev, tx)
}

fn reveal<S: DockHost>(s: &S, tx: &mut Tx) {
    let Some(f) = asking(s) else { return };
    let (tab, focus) = place(s, &f);
    let field = &f.fields[tab];
    let key = if focus >= rows(field).len() && has_custom(field) { "q-custom".to_owned() } else { format!("q-opt-{focus}") };
    tx.focus(key.clone(), true);
    tx.scroll_into_view_in(format!("q-scroll-{tab}"), key);
}