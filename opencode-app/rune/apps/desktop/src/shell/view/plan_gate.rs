use opencode_i18n::t;
use rune::{El, TextStyle, col, el, icon, row, text};
use rune_theme_opencode::icons as ic;

use crate::palette::{Elevate as _, Pal};
use crate::session::plan::{self, Edit, State, Step};
use crate::{App, Route};

const TITLE: TextStyle = TextStyle::new(13.0, 500.0).lh(16.0);
const BODY: TextStyle = TextStyle::new(13.0, 400.0).lh(18.0);
const SMALL: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
const ACTION: TextStyle = TextStyle::new(12.0, 500.0).lh(16.0);

fn current(s: &App) -> Option<String> {
    match &*s.route {
        Route::Session { id, .. } => s.session(id).filter(|i| i.parent.is_none()).map(|i| i.id.clone()),
        _ => None,
    }
}

/// Centered dot + label shown while Auto is planning or building.
pub fn badge(s: &App, p: &Pal) -> Option<El> {
    let id = current(s)?;
    let metadata = &s.session(&id)?.metadata;
    let phase = plan::phase_label(plan::read_mode(metadata), plan::read_state(metadata).as_ref())?;
    let label = match phase {
        "building" => t!("plan.phase.building"),
        _ => t!("plan.phase.planning"),
    };
    Some(
        row()
            .key("plan-phase-badge")
            .w_full()
            .max_w(session_view::style::dock_w())
            .mb(8.0)
            .gap(6.0)
            .center()
            .child(el().size(6.0, 6.0).radius(3.0).fill(p.accent))
            .child(text(label.to_owned()).font(TextStyle::new(12.0, 500.0).lh(16.0)).color(p.muted)),
    )
}

fn action(p: &Pal, key: String, glyph: El, label: String, live: bool) -> El {
    let b = el()
        .key(key)
        .role("button")
        .label(label)
        .size(20.0, 20.0)
        .radius(4.0)
        .center()
        .hover(p.hover)
        .press(p.pressed)
        .child(glyph.color(p.muted));
    if live { b } else { b.opacity(0.3).disabled(true).hit().cursor(rune::Cursor::NotAllowed) }
}

fn field(edit: &rune::TextEdit, p: &Pal, placeholder: String, key: String, single: bool) -> El {
    let mut e = session_view::style::field(edit, BODY)
        .key(key)
        .grow(1.0)
        .min_w(0.0)
        .h(28.0)
        .px(8.0)
        .radius(6.0)
        .color(p.text)
        .placeholder(placeholder, p.faint)
        .caret(p.text, p.selection)
        .selection_style(p.field_selection)
        .spellcheck(false);
    if single {
        e = e.single_line();
    }
    e
}

fn step_row(s: &App, p: &Pal, id: &str, state: &State, index: usize, step: &Step) -> El {
    let total = state.steps.len();
    let sid = step.id.clone();
    let owner = id.to_owned();
    let editable = state.phase == "awaiting-approval" || state.phase == "drafting";
    let renaming = s.plan_ui().renaming.as_deref() == Some(step.id.as_str());
    let noting = s.plan_ui().noting.as_deref() == Some(step.id.as_str());
    let mark = plan::status_mark(&step.status);
    let mark_color = match step.status.as_str() {
        "done" => p.success,
        "blocked" => p.danger,
        "in_progress" => p.warning,
        _ => p.faint,
    };
    let mut head = row().key("title-row").gap(4.0).items_start().w_full();
    if renaming {
        let sid_commit = sid.clone();
        let sid_cancel = sid.clone();
        let rename_owner = owner.clone();
        let input = field(&s.plan_ui().rename, p, t!("plan.gate.renamePlaceholder").to_owned(), format!("plan-rename-{}", step.id), true)
            .on_edit(|s: &mut App| &mut s.plan_ui_mut().rename)
            .on_input_key(move |s: &mut App, ev, tx| {
                if ev.key != rune::Key::Escape {
                    return false;
                }
                s.plan_ui_mut().renaming = None;
                tx.instant();
                true
            });
        let _ = sid_cancel;
        head = head.child(input).child(
            action(
                p,
                format!("plan-rename-save-{}", step.id),
                icon(&ic::CHECK, 12.0),
                t!("plan.gate.saveName").to_owned(),
                true,
            )
            .on_press_tx(move |s: &mut App, tx| {
                let title = s.plan_ui_mut().rename.text.trim().to_owned();
                if !title.is_empty() {
                    s.edit_plan(&rename_owner, Edit::Rename { step_id: sid_commit.clone(), title }, tx);
                }
                s.plan_ui_mut().renaming = None;
                tx.instant();
            }),
        );
    } else {
        let title = step.title.clone();
        let sid_title = sid.clone();
        let button = el()
            .key(format!("plan-title-{}", step.id))
            .role("button")
            .label(title.clone())
            .radius(4.0)
            .hover(p.hover)
            .child(text(title).font(TITLE).color(p.text))
            .on_press_tx(move |s: &mut App, tx| {
                s.plan_ui_mut().renaming = Some(sid_title.clone());
                s.plan_ui_mut().rename = rune::TextEdit::new(s.plan_ui_mut().rename.text.clone());
                tx.instant();
            });
        head = head.child(button);
    }
    if let Some(note) = step.note.as_deref().filter(|n| !n.is_empty()).filter(|_| !noting) {
        head = head.child(text(format!("({note})")).font(TextStyle::new(12.0, 400.0).lh(16.0).italic()).color(p.faint));
    }
    if !renaming && let Some(d) = step.detail.as_deref().filter(|d| !d.is_empty()) {
        head = head.child(text(format!(" \u{2014} {d}")).font(BODY).color(p.muted).grow(1.0).min_w(0.0).truncate());
    }
    let can_up = editable && index > 0;
    let can_down = editable && index + 1 < total;
    let mut acts = row().key("actions").gap(0.0).items_center().center_y();
    let up_id = sid.clone();
    let up_owner = owner.clone();
    acts = acts.child(action(p, format!("plan-up-{}", step.id), icon(&ic::ARROW_UP, 12.0), t!("plan.gate.moveUp").to_owned(), can_up).on_press_tx(move |s: &mut App, tx| {
        s.edit_plan(&up_owner, Edit::Move { step_id: up_id.clone(), to: index.saturating_sub(1) }, tx);
    }));
    let down_id = sid.clone();
    let down_owner = owner.clone();
    acts = acts.child(action(p, format!("plan-down-{}", step.id), icon(&ic::ARROW_UP, 12.0).rotate(std::f32::consts::PI), t!("plan.gate.moveDown").to_owned(), can_down).on_press_tx(move |s: &mut App, tx| {
        s.edit_plan(&down_owner, Edit::Move { step_id: down_id.clone(), to: index + 1 }, tx);
    }));
    let note_id = sid.clone();
    acts = acts.child(action(p, format!("plan-note-{}", step.id), icon(&ic::EDIT, 12.0), t!("plan.gate.editNote").to_owned(), editable).on_press_tx(move |s: &mut App, tx| {
        s.plan_ui_mut().noting = if noting { None } else { Some(note_id.clone()) };
        s.plan_ui_mut().note = rune::TextEdit::new(s.plan_ui_mut().note.text.clone());
        tx.instant();
    }));
    let del_id = sid.clone();
    let del_owner = owner.clone();
    acts = acts.child(action(p, format!("plan-del-{}", step.id), icon(&ic::CLOSE, 12.0), t!("plan.gate.deleteStep").to_owned(), editable).on_press_tx(move |s: &mut App, tx| {
        s.edit_plan(&del_owner, Edit::Remove { step_id: del_id.clone() }, tx);
    }));
    let body = col().key("step-body").grow(1.0).min_w(0.0).gap(0.0).child(head);
    let mut out = row()
        .key(format!("plan-step-{}", step.id))
        .w_full()
        .gap(8.0)
        .items_start()
        .py(4.0)
        .child(text(mark).font(TextStyle::new(12.0, 500.0).lh(18.0)).color(mark_color).w(12.0).center())
        .child(body);
    out = out.child(acts);
    if noting {
        let sid_commit = sid.clone();
        let note_owner = owner.clone();
        let input = field(&s.plan_ui().note, p, t!("plan.gate.notePlaceholder").to_owned(), format!("plan-note-input-{}", step.id), true)
            .on_edit(|s: &mut App| &mut s.plan_ui_mut().note)
            .on_input_key(move |s: &mut App, ev, tx| {
                if ev.key != rune::Key::Escape {
                    return false;
                }
                s.plan_ui_mut().noting = None;
                tx.instant();
                true
            });
        out = col().key(format!("plan-step-wrap-{}", step.id)).w_full().gap(4.0).child(out).child(
            row().key("note-edit").pl(20.0).gap(4.0).center_y().child(input).child(
                action(p, format!("plan-note-save-{}", step.id), icon(&ic::CHECK, 12.0), t!("plan.gate.saveNote").to_owned(), true).on_press_tx(move |s: &mut App, tx| {
                    let note = s.plan_ui_mut().note.text.trim().to_owned();
                    s.edit_plan(&note_owner, Edit::Note { step_id: sid_commit.clone(), note: (!note.is_empty()).then_some(note) }, tx);
                    s.plan_ui_mut().noting = None;
                    tx.instant();
                }),
            ),
        );
    }
    out
}

/// Plan approval card matching Electron PlanGate.
pub fn gate(s: &App, p: &Pal, id: &str, state: &State) -> El {
    let steps = state.steps.len();
    let mut list = col().key("plan-steps").w_full().px(12.0).py(8.0);
    for (i, step) in state.steps.iter().enumerate() {
        list = list.child(step_row(s, p, id, state, i, step));
    }
    let editing = s.plan_ui().editing && state.phase == "awaiting-approval";
    let header = row()
        .key("plan-header")
        .w_full()
        .px(12.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .child(text(t!("plan.gate.title").to_owned()).font(TITLE).color(p.text).grow(1.0))
        .child(text(t!("plan.gate.steps", count = steps)).font(SMALL).color(p.faint));
    let add_btn = el()
        .key("plan-add-step")
        .role("button")
        .label(t!("plan.gate.addStep").to_owned())
        .h(28.0)
        .px(10.0)
        .radius(6.0)
        .center()
        .hover(p.hover)
        .press(p.pressed)
        .child(text(t!("plan.gate.addStep").to_owned()).font(ACTION).color(p.muted));
    let add_input = field(&s.plan_ui().new_step, p, t!("plan.gate.newStepPlaceholder").to_owned(), "plan-new-step".to_owned(), true)
        .on_edit(|s: &mut App| &mut s.plan_ui_mut().new_step);
    let add = row()
        .key("plan-add")
        .w_full()
        .gap(8.0)
        .center_y()
        .px(12.0)
        .py(6.0)
        .child(add_input)
        .child(add_btn.on_press_tx(|s: &mut App, tx| {
            let title = s.plan_ui_mut().new_step.text.trim().to_owned();
            if title.is_empty() {
                return;
            }
            if let Some(id) = current(s) {
                s.edit_plan(&id, Edit::Add { title }, tx);
            }
            s.plan_ui_mut().new_step = rune::TextEdit::new("");
            tx.instant();
        }));
    let cancel = el()
        .key("plan-cancel")
        .role("button")
        .label(t!("plan.gate.cancel").to_owned())
        .h(32.0)
        .px(12.0)
        .radius(6.0)
        .center()
        .hover(p.hover)
        .press(p.pressed)
        .child(text(t!("plan.gate.cancel").to_owned()).font(ACTION).color(p.text))
        .on_press_tx(|s: &mut App, tx| {
            s.plan_ui_mut().editing = false;
            tx.instant();
        });
    let feedback = field(&s.plan_ui().feedback, p, t!("plan.gate.feedbackPlaceholder").to_owned(), "plan-feedback".to_owned(), false)
        .h(64.0)
        .on_edit(|s: &mut App| &mut s.plan_ui_mut().feedback);
    let send = el()
        .key("plan-send-changes")
        .role("button")
        .label(t!("plan.gate.sendChanges").to_owned())
        .h(32.0)
        .px(12.0)
        .radius(6.0)
        .center()
        .fill(p.contrast)
        .hover(p.v2.contrast_hover)
        .press(p.v2.contrast_pressed)
        .child(text(t!("plan.gate.sendChanges").to_owned()).font(ACTION).color(p.v2.text_inverse))
        .on_press_tx(|s: &mut App, tx| {
            let Some(id) = current(s) else { return };
            let text = s.plan_ui_mut().feedback.text.clone();
            s.request_plan_changes(&id, &text, tx);
        });
    let request = el()
        .key("plan-request-changes")
        .role("button")
        .label(t!("plan.gate.requestChanges").to_owned())
        .h(32.0)
        .px(12.0)
        .radius(6.0)
        .center()
        .hover(p.hover)
        .press(p.pressed)
        .child(text(t!("plan.gate.requestChanges").to_owned()).font(ACTION).color(p.text))
        .on_press_tx(|s: &mut App, tx| {
            s.plan_ui_mut().editing = true;
            tx.instant();
            tx.focus("plan-feedback", false);
        });
    let approve = el()
        .key("plan-approve")
        .role("button")
        .label(t!("plan.gate.approve").to_owned())
        .h(32.0)
        .px(12.0)
        .radius(6.0)
        .center()
        .fill(p.contrast)
        .hover(p.v2.contrast_hover)
        .press(p.v2.contrast_pressed)
        .child(text(t!("plan.gate.approve").to_owned()).font(ACTION).color(p.v2.text_inverse))
        .on_press_tx(|s: &mut App, tx| {
            let Some(id) = current(s) else { return };
            s.approve_plan(&id, tx);
        });
    let footer = row()
        .key("plan-footer")
        .w_full()
        .px(12.0)
        .py(6.0)
        .gap(8.0)
        .justify_end()
        .items_center()
        .children(if editing {
            vec![cancel, text(t!("plan.gate.feedbackLabel").to_owned()).font(SMALL).color(p.faint).grow(1.0).key("sp"), send]
        } else {
            vec![request, approve]
        });
    let mut card = col()
        .key("plan-gate")
        .w_full()
        .max_w(session_view::style::dock_w())
        .mb(8.0)
        .radius(12.0)
        .fill(p.bg_base)
        .box_shadow(Pal::ring_out(p.border))
        .elevate(p.raised)
        .child(header)
        .child(el().key("plan-sep").w_full().h(1.0).fill(p.border_muted));
    if editing {
        card = card.child(col().key("plan-feedback-section").w_full().px(12.0).py(8.0).gap(8.0).child(feedback));
    } else {
        card = card.child(list).child(el().key("plan-sep2").w_full().h(1.0).fill(p.border_muted)).child(add);
    }
    card.child(el().key("plan-sep3").w_full().h(1.0).fill(p.border_muted)).child(footer)
}
