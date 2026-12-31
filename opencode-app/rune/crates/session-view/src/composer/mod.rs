
pub mod attachments;
pub use opencode_runtime::composer_mode as mode;
pub use opencode_ui::prompt_history as history;

use opencode_kit::client::PathAttachment;
use opencode_kit::model::Attachment;
use rune::{
    Color, El, KeyEvent, MotionIntent, Shadow, Spring, SpringPair, TextEdit, TextStyle,
    Transition, Tx, col, el, icon, row, spacer, text,
};
use rune_theme_opencode::icons as ic;

use crate::TimelineHost;
use crate::focus::FocusExt;
use crate::palette::{Elevate as _, Pal};
use crate::style::{DOCK_SIDE, UI};
use crate::user_parts::mention_pill_style;

pub const COMPOSER_MAX_H: f32 = 180.0;
pub const PROMPT: TextStyle = TextStyle::new(13.0, 440.0).lh(20.0);
pub const SHELL_PROMPT: TextStyle = TextStyle::new(13.0, 440.0).mono().lh(20.0).tracking(-0.04);

pub fn land<S: TimelineHost>(s: &mut S, session: &str, local: &str, from: &str, tx: &mut Tx) {
    if s.ends().at_end(session) {
        tx.motion(opencode_ui::roll::SLIDE);
        if s.smooth_timeline() {
            tx.unclipped_flights();
        }
        let gate = s.working_state().fades.pending_gate.clone();
        tx.launch_gated(from, format!("u-{local}/bubble"), gate);
    } else {
        s.ends_mut().set_at_end(session, true);
        tx.scroll_to_bottom_instant(format!("scroll-{session}"));
    }
}

pub fn land_in_place<S: TimelineHost>(s: &mut S, session: &str, local: &str, from: &str, tx: &mut Tx) {
    if s.ends().at_end(session) {
        tx.motion(opencode_ui::roll::SLIDE);
        if s.smooth_timeline() {
            tx.unclipped_flights();
        }
        let gate = s.working_state().fades.pending_gate.clone();
        tx.launch_gated(from, format!("u-{local}/bubble"), gate);
    }
}

pub use opencode_ui::style::COMPOSER_RADIUS as RADIUS;

pub fn dock<S: ComposerHost>(s: &S, p: &Pal) -> El {
    col()
        .key("dock")
        .w_full()
        .center()
        .px(DOCK_SIDE)
        .pb(DOCK_SIDE)
        .child(composer(s, p))
}

pub use opencode_ui::style::composer_fill;

pub fn stop_glyph_swap() -> Transition {
    Transition::scale(0.5)
        .allow_small_scale()
        .springs(SpringPair::new(Spring::new(0.2, 0.0), Spring::new(0.14, 0.0)))
}

pub fn is_stop_shortcut(ev: &KeyEvent) -> bool {
    crate::keymap::Bind::Stop.matches(ev)
}

pub fn is_stop_shortcut_tx(ev: &KeyEvent, tx: &Tx) -> bool {
    crate::keymap::Bind::Stop.matches_tx(ev, tx)
}

pub fn ghost(p: &Pal, key: &str, label: &str, chevron: bool, color: Color) -> El {
    ghost_with(p, key, text(label.to_owned()).font(UI).color(color).truncate_fade(), chevron, false)
}

pub fn ghost_with(p: &Pal, key: &str, label: El, chevron: bool, open: bool) -> El {
    row()
        .key(key)
        .role("button")
        .h(28.0)
        .pl(11.0)
        .pr(if chevron { 7.0 } else { 11.0 })
        .gap(4.0)
        .center_y()
        .radius(6.0)
        .hover(p.hover)
        .press(p.pressed)
        .focus_inset(p)
        .child(label)
        .children(chevron.then(|| icon(&ic::CHEVRON_DOWN, 16.0).key("chevron").color(if open { p.icon } else { p.icon_muted })))
}

pub fn slash(p: &Pal, gap: f32) -> El {
    text("/").font(SLASH).color(p.icon_faint).ml((gap - 0.5).max(0.0) - 0.25).mr((gap - 0.5).max(0.0) - 0.34)
}

const SLASH: TextStyle = TextStyle::new(13.0, 440.0).lh(16.0).tracking(-0.04);

pub fn attach_button<S: ComposerHost>(p: &Pal) -> El {
    el()
        .key("add")
        .role("button")
        .label_static(opencode_i18n::t!("ui.promptInput.add"))
        .help(format!("{} {}", opencode_i18n::t!("ui.promptInput.add"), crate::keymap::Bind::Attach.label()))
        .size(28.0, 28.0)
        .mr(2.0)
        .radius(6.0)
        .center()
        .hover(p.hover)
        .press(p.pressed)
        .focus_inset(p)
        .on_press_tx(S::composer_pick_attachment)
        .child(icon(&ic::PLUS, 16.0).color(p.icon_muted))
}

#[derive(Clone, Debug, Default)]
pub struct ComposerState {
    pub files: std::collections::HashMap<String, Vec<Attachment>>,
    pub paths: std::collections::HashMap<String, Vec<PathAttachment>>,
    pub uploading: std::collections::HashMap<String, Vec<String>>,
    pub history: history::PromptHistory<String>,
    pub stopped: std::collections::HashSet<String>,
}

impl ComposerState {
    pub fn files(&self, session: &str) -> &[Attachment] {
        self.files.get(session).map_or(&[], Vec::as_slice)
    }

    pub fn paths(&self, session: &str) -> &[PathAttachment] {
        self.paths.get(session).map_or(&[], Vec::as_slice)
    }

    pub fn uploading(&self, session: &str) -> &[String] {
        self.uploading.get(session).map_or(&[], Vec::as_slice)
    }

    pub fn add_file(&mut self, session: &str, a: Attachment) {
        attachments::push_unique(self.files.entry(session.to_owned()).or_default(), a);
    }

    pub fn remove_file(&mut self, session: &str, id: &str) {
        if let Some(list) = self.files.get_mut(session) {
            list.retain(|f| crate::images::identity(f) != id);
        }
    }

    pub fn add_path(&mut self, session: &str, p: PathAttachment) {
        let list = self.paths.entry(session.to_owned()).or_default();
        if !list.iter().any(|x| x.path == p.path) {
            list.push(p);
        }
    }

    pub fn remove_path(&mut self, session: &str, path: &str) {
        if let Some(list) = self.paths.get_mut(session) {
            list.retain(|f| f.path != path);
        }
    }

    pub fn take(&mut self, session: &str) -> (Vec<Attachment>, Vec<PathAttachment>) {
        (
            self.files.remove(session).unwrap_or_default(),
            self.paths.remove(session).unwrap_or_default(),
        )
    }

    pub fn restore(&mut self, session: &str, files: Vec<Attachment>, paths: Vec<PathAttachment>) {
        for a in files {
            self.add_file(session, a);
        }
        for p in paths {
            self.add_path(session, p);
        }
    }
}

fn named_prompt<S: ComposerHost>(s: &S, prompt: El) -> El {
    if !s.assistive() {
        return prompt;
    }
    prompt.label_static(opencode_i18n::t!("ui.promptInput.label")).active_descendant(s.composer_active_option().unwrap_or_default())
}
pub trait ComposerHost: TimelineHost {
    fn composer_edit(&self) -> &TextEdit;
    fn composer_edit_mut(&mut self) -> &mut TextEdit;

    fn composer_busy(&self) -> bool {
        self.active_session_id().is_some_and(|id| self.is_session_live(id))
    }
    fn composer_send(&mut self, tx: &mut Tx);
    fn composer_send_in_place(&mut self, tx: &mut Tx) {
        self.composer_send(tx);
    }
    fn composer_shift_held(&self) -> bool {
        false
    }
    fn composer_stop(&mut self, tx: &mut Tx);

    fn composer_attachments(&self) -> &[Attachment] {
        &[]
    }
    fn composer_remove_attachment(&mut self, _identity: &str) {}
    fn composer_paste_attachment(&mut self, _attachment: Attachment) -> bool {
        false
    }
    fn composer_paste_files(&mut self, _files: &[std::path::PathBuf]) -> bool {
        false
    }
    fn composer_pick_attachment(&mut self, _tx: &mut Tx) {}

    fn composer_path_attachments(&self) -> &[PathAttachment] {
        &[]
    }
    fn composer_remove_path_attachment(&mut self, _path: &str) {}
    fn composer_uploading(&self) -> Vec<(String, String, u32)> {
        Vec::new()
    }
    fn composer_cancel_upload(&mut self, _id: &str) {}
    fn composer_quote_chips(&self, _p: &Pal) -> Vec<El> {
        Vec::new()
    }
    fn composer_has_extra_payload(&self) -> bool {
        false
    }

    fn composer_active_option(&self) -> Option<String> {
        None
    }
    fn composer_placeholder(&self) -> String {
        opencode_i18n::t!("ui.promptInput.placeholder.normal", slash = "/", at = "@")
    }
    fn composer_ghost_text(&self) -> Option<(&str, &str)> {
        None
    }
    fn composer_shell_mode(&self) -> bool {
        false
    }
    fn composer_focus_ring(&self) -> bool {
        false
    }
    fn composer_docked_actions(&self) -> bool { false }
    fn composer_spellcheck(&self) -> bool {
        false
    }
    fn composer_dictating(&self) -> bool {
        false
    }
    fn composer_border_underlay(&self) -> bool {
        false
    }
    fn composer_editing(&self) -> bool {
        false
    }
    fn composer_face(&self, _p: &Pal) -> Option<Vec<El>> {
        None
    }
    fn composer_face_transition(&self) -> Transition {
        Transition::none()
    }
    fn composer_face_bare(&self) -> bool {
        false
    }
    fn composer_toolbar_items(&self, p: &Pal, _scope: &str, _queues: bool) -> Vec<El> {
        vec![
            attach_button::<Self>(p),
            spacer().key("room").h(28.0).min_w(0.0),
        ]
    }
    fn composer_below_toolbar(&self, _p: &Pal) -> Option<El> {
        None
    }
    fn composer_held_height(&self) -> Option<f32> {
        None
    }
    fn composer_on_change(&mut self, _tx: &mut Tx) {}
    fn composer_set_hovered(&mut self, _hovered: bool) {}
    fn composer_on_key(&mut self, _ev: &KeyEvent, _tx: &mut Tx) -> bool {
        false
    }
    fn composer_on_pill_secondary(&mut self, _id: &str, _press: rune::PointerPress, _tx: &mut Tx) -> bool {
        false
    }
}

pub fn ready<S: ComposerHost>(s: &S) -> bool {
    let has_extra = !s.composer_attachments().is_empty()
        || !s.composer_path_attachments().is_empty()
        || s.composer_has_extra_payload();
    !s.composer_edit().text.trim().is_empty() || (has_extra && !s.composer_shell_mode())
}

pub fn stopping<S: ComposerHost>(s: &S) -> bool {
    s.composer_busy() && !ready(s) && !s.composer_dictating()
}

pub const STOP_AFTER_SEND_SECS: f64 = 0.4;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum StopGuardState {
    #[default]
    Ready,
    Cooldown { until: f64 },
}

enum StopGuardEvent {
    SendClicked { now: f64 },
    StopClicked { now: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StopGuardEffect {
    None,
    AllowStop,
}

impl StopGuardState {
    fn step(&mut self, event: StopGuardEvent) -> StopGuardEffect {
        match event {
            StopGuardEvent::SendClicked { now } => {
                *self = StopGuardState::Cooldown { until: now + STOP_AFTER_SEND_SECS };
                StopGuardEffect::None
            }
            StopGuardEvent::StopClicked { now } => match *self {
                StopGuardState::Cooldown { until } if now < until => StopGuardEffect::None,
                _ => {
                    *self = StopGuardState::Ready;
                    StopGuardEffect::AllowStop
                }
            },
        }
    }
}

thread_local! {
    static SUBMIT_STOP_GUARD: std::cell::Cell<StopGuardState> = const { std::cell::Cell::new(StopGuardState::Ready) };
}

pub fn record_send_click<S: ComposerHost>(s: &S) {
    let now = s.clock();
    SUBMIT_STOP_GUARD.with(|cell| {
        let mut st = cell.get();
        let _ = st.step(StopGuardEvent::SendClicked { now });
        cell.set(st);
    });
}

pub fn stop_from_click<S: ComposerHost>(s: &mut S, tx: &mut Tx) {
    let now = s.clock();
    let allow = SUBMIT_STOP_GUARD.with(|cell| {
        let mut st = cell.get();
        let eff = st.step(StopGuardEvent::StopClicked { now });
        cell.set(st);
        eff == StopGuardEffect::AllowStop
    });
    if allow {
        s.composer_stop(tx);
    }
}

pub fn submit_button(p: &Pal, live: bool) -> El {
    submit_surface(el().key("submit").role("button").size(28.0, 28.0).radius(6.0).center(), p, live)
}

pub fn submit_surface(base: El, p: &Pal, live: bool) -> El {
    let shadow = |y: f32, blur: f32, spread: f32, color: Color, inset: bool| Shadow { y, blur, spread, color, inset, ..Shadow::default() };
    let (white, black) = (Color::WHITE, Color::BLACK);
    let elevation = if p.dark {
        vec![
            shadow(1.0, 2.0, 0.0, black.alpha(0.4), false),
            shadow(0.0, 0.0, 0.5, p.q.submit_ring, false),
            shadow(-0.5, 0.0, 0.0, white.alpha(0.3), false),
        ]
    } else {
        vec![
            shadow(1.0, 1.5, 0.0, black.alpha(0.2), false),
            shadow(0.0, 0.0, 0.5, p.q.submit_ring, false),
            shadow(1.0, 2.0, 0.0, white.alpha(0.14), true),
            shadow(-1.0, 2.0, 0.0, black.alpha(0.06), true),
        ]
    };
    let b = elevation
        .into_iter()
        .fold(base.fill(p.q.submit), El::box_shadow)
        .gradient(white.alpha(if p.dark { 0.6 } else { 0.2 }), white.alpha(0.0))
        .motion(Spring::NONE)
        .motion_intent(MotionIntent::CUT);
    if !live {
        return b.opacity(0.4).disabled(true).focusable(false).hit().cursor(rune::Cursor::NotAllowed);
    }
    let (hover, pressed) = if p.dark { (black.alpha(0.08), black.alpha(0.4)) } else { (white.alpha(0.12), white.alpha(0.24)) };
    b.hover(hover).press(pressed).focus_default(p)
}

const SCROLLBAR: f32 = 8.0;

fn prompt_dir(field: El, shell: bool) -> El {
    if shell { field.dir(rune::Direction::Ltr) } else { field.dir(rune::Direction::Auto).dir_by_paragraph() }
}

pub fn request_dock<S: ComposerHost>(s: &S, p: &Pal) -> Option<El> {
    let face = s.composer_face(p)?;
    let box_el = col()
        .key("composer")
        .role("form")
        .w_full()
        .max_w(crate::style::dock_w())
        .corners([RADIUS; 4]);
    let box_el = if s.composer_face_bare() {
        box_el
    } else {
        let underlay = if s.composer_border_underlay() { box_el.box_shadow(Pal::ring_out(p.bg_base)) } else { box_el };
        underlay.fill(composer_fill(p)).elevate(p.raised).clip_soft(0.0)
    };
    Some(box_el.children(face))
}

pub fn composer<S: ComposerHost>(s: &S, p: &Pal) -> El {
    composer_in(s, p, "")
}

pub fn composer_in<S: ComposerHost>(s: &S, p: &Pal, scope: &str) -> El {
    let docked = s.composer_docked_actions() && scope.is_empty();

    let ready = ready(s);
    let busy = s.composer_busy();
    let stop = stopping(s);
    let glyph = match (stop, s.composer_shell_mode()) {
        (true, _) => icon(&ic::STOP, 16.0).key("stop-glyph"),
        (false, true) => icon(&ic::ARROW_UNDO_DOWN, 16.0).key("send-glyph"),
        (false, false) => icon(&ic::ARROW_UP, 16.0).key("send-glyph"),
    };
    let submit = (!docked).then(|| {
        let live = ready || stop || s.composer_dictating();
        let label = if stop { opencode_i18n::t!("ui.promptInput.stop") } else { opencode_i18n::t!("ui.promptInput.send") };
        let b = submit_button(p, live).label(label).child(glyph.color(p.q.submit_text).transition(stop_glyph_swap()));
        if live {
            let b = if s.composer_shell_mode() { b.tab_index(-1) } else { b };
            b.help(label).help_above().on_press_tx(move |s: &mut S, tx: &mut Tx| {
                if stop {
                    stop_from_click(s, tx);
                } else {
                    record_send_click(s);
                    if s.composer_shift_held() {
                        s.composer_send_in_place(tx);
                    } else {
                        s.composer_send(tx);
                    }
                }
            })
        } else {
            b
        }
    });
    let key = if scope.is_empty() {
        "composer".to_owned()
    } else {
        format!("{scope}-composer")
    };
    let face = s.composer_face(p);
    let box_el = col()
        .key(key)
        .role("form")
        .w_full()
        .max_w(crate::style::dock_w())
        .min_h(if docked && s.composer_shell_mode() { 44.0 } else { 88.0 })
        .corners([RADIUS; 4])
        .on_hover_change(|s: &mut S, inside, tx: &mut Tx| {
            s.composer_set_hovered(inside);
            tx.instant();
        });
    let box_el = if face.is_some() && s.composer_face_bare() {
        box_el
    } else {
        let underlay = if s.composer_border_underlay() { box_el.box_shadow(Pal::ring_out(p.bg_base)) } else { box_el };
        underlay.fill(composer_fill(p)).elevate(p.raised).clip_soft(0.0)
    };
    let held = s.composer_held_height();
    let box_el = match held {
        Some(h) => box_el.h(h),
        None => box_el,
    };
    match face {
        Some(face) => box_el.children(face),
        None => box_el
            .preserve_focus_on_press(true)
            .press_on_down()
            .on_press_tx(|s: &mut S, tx: &mut Tx| {
                if !s.composer_edit().focused {
                    let end = s.composer_edit().text.len();
                    let e = s.composer_edit_mut();
                    e.set_selection(end, end);
                    e.focused = true;
                }
                tx.focus("prompt", false);
            })
            .children(if s.composer_shell_mode() { None } else { attachments::chips(s, p) })
            .child(
                col()
                    .key("editor")
                    .transition(s.composer_face_transition())
                    .w_full()
                    .shrink()
                    .grow(if held.is_some() { 1.0 } else { 0.0 })
                    .child(crate::scroller::scroller("editor-scroll").bar(crate::scroller::Bar::Styled(crate::scroller::native_bar(p))).build::<S>(
                        p,
                        {
                            let vp = col()
                                .w_full()
                                .shrink()
                                .clip_fade_linear(0.0, 16.0, 0.0, 0.0)
                                .scroll_fade(rune::ScrollFade::feather(16.0).end_only())
                                .scroll_margin(16.0);
                            if held.is_some() { vp.grow(1.0) } else { vp.max_h(COMPOSER_MAX_H) }
                        },
                                {
                                    let ghost = (!s.composer_edit().is_composing() && !s.composer_shell_mode())
                                        .then(|| s.composer_ghost_text())
                                        .flatten();
                                    let ghost_color = |kind: &str| if kind == "status" { p.muted } else { p.faint };
                                    let (placeholder_text, placeholder_color) = match ghost {
                                        Some((gt, kind)) if s.composer_edit().text.is_empty() => (gt.to_owned(), ghost_color(kind)),
                                        _ => (s.composer_placeholder(), p.faint),
                                    };
                                    let ghost_overlay = ghost.filter(|_| !s.composer_edit().text.is_empty()).map(|(gt, kind)| {
                                        el().key("composer-ghost-text")
                                            .inert()
                                            .pin(None, None, Some(12.0), Some(4.0))
                                            .max_w(320.0)
                                            .px(4.0)
                                            .radius(4.0)
                                            .fill(composer_fill(p).alpha(0.92))
                                            .child(text(gt.to_owned()).font(TextStyle::new(12.0, 440.0).lh(18.0)).color(ghost_color(kind)).truncate())
                                    });
                                    let prompt_input = crate::style::field(
                                        s.composer_edit(),
                                        if s.composer_shell_mode() { SHELL_PROMPT } else { PROMPT },
                                    );
                                    let prompt_input = if s.composer_focus_ring() { prompt_input } else { prompt_input.no_focus_ring() };
                                    col().key("editor-pad").w_full().pr(SCROLLBAR).child(
                                        named_prompt(s, prompt_dir(prompt_input, s.composer_shell_mode())
                                        .key("prompt"))
                                        .pl(16.0)
                                        .pr(12.0 - SCROLLBAR)
                                        .pt(16.0)
                                        .pb(8.0)
                                        .color(p.text)
                                        .w_full()
                                        .min_h(20.0 + 16.0 + 8.0)
                                        .animate_edit_layout()
                                        .placeholder(placeholder_text, placeholder_color)
                                        .caret(p.text, p.selection).selection_style(p.field_selection)
                                        .spellcheck(s.composer_spellcheck() && !s.composer_shell_mode())
                                        .on_edit(S::composer_edit_mut)
                                        .pill_style(mention_pill_style(p))
                                        .on_pill_secondary(S::composer_on_pill_secondary)
                                        .on_input_change(S::composer_on_change)
                                        .on_input_key(S::composer_on_key)
                                        .on_input_paste(attachments::paste::<S>)
                                        .on_submit(|s: &mut S, tx: &mut Tx| {
                                            if !tx.key_repeat() {
                                                s.composer_send(tx);
                                            }
                                        }),
                                    )
                                    .children(ghost_overlay)
                                },
                    )),
            )
            .children((!docked || !s.composer_shell_mode()).then(||
                row()
                    .key("toolbar")
                    .transition(s.composer_face_transition())
                    .h(44.0)
                    .px(8.0)
                    .gap(2.0)
                    .center_y()
                    .children(s.composer_toolbar_items(p, scope, busy && ready))
                    .children(submit.map(|b| el().key("submit-slot").size(28.0, 28.0).child(b)))
            ))
            .children(s.composer_below_toolbar(p)),
    }
}