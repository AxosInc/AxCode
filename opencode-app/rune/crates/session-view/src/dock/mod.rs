
use opencode_kit::model::Pending;
use rune::{Anim, Color, El, KeyEvent, Shadow, SpringPair, TextStyle, Transition, Tx, row, text};

use crate::composer::ComposerHost;
use crate::focus::FocusExt;
use crate::palette::{Elevate as _, Pal};

pub mod knobs;
pub mod permission;
pub mod question;

pub use question::Dock;

pub(crate) const BUTTON: TextStyle = TextStyle::new(13.0, 530.0).lh(20.0).tracking(-0.04).features("\"tnum\"");

pub trait DockHost: ComposerHost {
    fn dock(&self) -> &Dock;
    fn dock_mut(&mut self) -> &mut Dock;
    fn dock_pending(&self, id: &str) -> Vec<Pending>;
    fn dock_parent(&self, id: &str) -> Option<String>;
    fn dock_auto_accept(&self) -> bool {
        false
    }
    fn dock_question_composer(&self) -> bool {
        false
    }
    fn dock_question_submit(&self) -> question::SubmitKey {
        question::SubmitKey::Enter
    }
    fn dock_reply_permission(&mut self, id: &str, decision: &str);
    fn dock_submit_form(&mut self, id: &str);
    fn dock_dismiss_form(&mut self, id: &str);
    fn dock_waiting(&self, id: &str) -> bool;
    fn dock_busy(&self, _id: &str) -> bool {
        false
    }
    fn dock_refocus(&self) -> bool {
        true
    }
    fn dock_shortcut(&mut self, _ev: &KeyEvent, _tx: &mut Tx) -> bool {
        false
    }
    fn dock_pane_h(&self) -> Option<f32> {
        ["story-session", "panel"].into_iter().find_map(|k| rune::memo::layout_with(k, |r| r[3]))
    }
}

pub fn face<S: DockHost>(s: &S, p: &Pal) -> Option<Vec<El>> {
    question::face(s, p).or_else(|| permission::face(s, p))
}

pub fn bare<S: DockHost>(s: &S) -> bool {
    question::id(s).is_some() || permission::asked(s).is_some()
}

pub use opencode_ui::palette::flat;

pub fn shown<S: DockHost>(s: &S) -> Option<String> {
    question::id(s).or_else(|| permission::asked(s).map(|p| p.id().to_owned()))
}

pub fn morph<S: DockHost>(s: &mut S, tx: &mut Tx) {
    tx.motion_curve(knobs::morph(s.knobs()));
    tx.follow_edge();
    if shown(s).is_none() {
        if s.dock_refocus() {
            s.composer_edit_mut().focused = true;
        }
    } else {
        s.composer_edit_mut().focused = false;
    }
}

pub fn face_transition(k: &rune_knobs::Knobs) -> Transition {
    Transition::asymmetric(Transition::offset(0.0, k.get(&knobs::FACE_RISE)).combined(Transition::opacity()), Transition::opacity())
        .springs(SpringPair { enter: knobs::spring(k, &knobs::FACE_IN), exit: knobs::spring(k, &knobs::FADE_OUT) })
}

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    Ghost,
    GhostMuted,
    Neutral,
    Submit,
    Contrast,
}

pub fn button(p: &Pal, key: &str, label: &str, variant: Variant, hint: Option<&str>, live: bool) -> El {
    let (fill, fg) = match variant {
        Variant::Ghost => (Color::TRANSPARENT, p.text),
        Variant::GhostMuted => (Color::TRANSPARENT, p.muted),
        Variant::Neutral if p.dark && p.theme == 0 => (flat(Color::WHITE.alpha(0.06), p.layer1), p.text),
        Variant::Neutral => (p.q.neutral, p.text),
        Variant::Submit => (p.q.submit, p.q.submit_text),
        Variant::Contrast => (p.contrast, p.q.contrast_text),
    };
    let mut b = row()
        .key(key)
        .role("button")
        .label(label.to_owned())
        .h(32.0)
        .px(15.0)
        .gap(6.0)
        .center_y()
        .radius(6.0)
        .fill(fill)
        .hover_motion(Anim::INSTANT, Anim::INSTANT)
        .child(text(label.to_owned()).font(BUTTON).color(fg))
        .children(hint.map(|h| text(h.to_owned()).key("hint").font(BUTTON).color(fg).opacity(0.6)));
    let dim = if matches!(variant, Variant::Submit | Variant::Contrast) { 0.4 } else { 0.5 };
    let (hover, pressed) = match variant {
        Variant::Submit if p.dark => (Color::BLACK.alpha(0x14 as f32 / 255.0), p.v2.contrast_pressed),
        Variant::Submit | Variant::Contrast => (p.v2.contrast_hover, p.v2.contrast_pressed),
        Variant::Ghost | Variant::GhostMuted | Variant::Neutral => (p.hover, p.pressed),
    };
    b = if live { b.focus_default(p).hover(hover).press(pressed) } else { b.opacity(dim).disabled(true).focusable(false).hit().cursor(rune::Cursor::NotAllowed) };
    match variant {
        Variant::Ghost | Variant::GhostMuted => {}
        Variant::Neutral => b = b.elevate(opencode_ui::toast::neutral_lift(p)),
        Variant::Submit | Variant::Contrast => {
            let lit = if variant == Variant::Submit && p.dark { 0.6 } else { 0.2 };
            let (y, blur, drop) = if p.dark { (1.0, 2.0, 0.4) } else { (1.0, 1.5, 0.2) };
            b = b.gradient(Color::WHITE.alpha(lit), Color::WHITE.alpha(0.0)).box_shadow(Pal::ring_out(p.q.submit_ring)).shadow(y, blur, Color::BLACK.alpha(drop));
            let inset = |y: f32, color: Color| Shadow { y, blur: 2.0, color, inset: true, ..Shadow::default() };
            b = if p.dark {
                b.box_shadow(Shadow { y: -0.5, color: Color::WHITE.alpha(0x4d as f32 / 255.0), ..Shadow::default() })
            } else {
                b.box_shadow(inset(1.0, Color::WHITE.alpha(0x24 as f32 / 255.0))).box_shadow(inset(-1.0, Color::BLACK.alpha(0x0f as f32 / 255.0)))
            };
        }
    }
    b
}