use opencode_kit::client::PathAttachment;
use opencode_kit::model::Attachment;
use rune::{KeyEvent, TextEdit, Transition};
pub use session_view::composer::ComposerHost;

use super::narrow::{self, Agent};
use super::*;
use opencode_i18n::t;

pub(super) mod touch;


fn plan_fingerprint(s: &App) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let id = s.session_route_id();
    let updated = id.as_deref().and_then(|i| s.session(i)).and_then(|i| crate::session::plan::read_state(&i.metadata)).map(|st| st.updated_at.to_bits());
    updated.hash(&mut h);
    s.plan_mode_for(id.as_deref()).name().hash(&mut h);
    s.plan_ui().editing.hash(&mut h);
    s.plan_ui().renaming.hash(&mut h);
    s.plan_ui().noting.hash(&mut h);
    s.plan_ui().draft_mode.map(|m| m.name()).hash(&mut h);
    h.finish()
}

pub(super) fn composer_dock(s: &App, p: &Pal) -> El {
    let (session_ver, is_child, compact_state) = match &*s.route {
        Route::Session { id, .. } => {
            let root = s.open_root_session();
            let t_info = root.as_deref().and_then(|rid| s.transcripts.get(rid)).map(|t| {
                let has_user = t.messages.iter().any(|m| matches!(m, opencode_kit::model::Message::User { .. }));
                let compacting = t.messages.iter().any(|m| {
                    matches!(m, opencode_kit::model::Message::Compaction(c) if c.status == opencode_kit::model::CompactionStatus::Running)
                });
                (has_user, compacting)
            });
            (
                Some(crate::plugin_host::services::session_version(s, id)),
                s.session(id).is_some_and(|i| i.parent.is_some()),
                (root.is_some(), t_info),
            )
        }
        _ => (None, false, (false, None)),
    };
    let touch = cfg!(target_arch = "wasm32") && session_view::style::touch_controls();
    let touch_server_ver = touch.then(|| (crate::servers::runtime::version(), crate::servers::health::version()));
    let inputs = (
        (p.theme, p.generation, p.dark),
        opencode_i18n::locale().id(),
        session_view::style::dock_w().to_bits(),
        (touch, session_view::style::hover_none(), touch_server_ver),
        (s.narrow(), s.layout.narrow.sm()),
        session_view::scroller::device_scale().to_bits(),
        crate::keymap::overrides::version(),
        crate::speech::listening(s),
        crate::plugin_host::surfaces_version(s),
        (
            crate::plugin_host::ui::tooltip::slot_version_any(s, &["pill:"]),
            crate::plugin_host::services::composer_state::ghost_version(s),
        ),
        (
            (session_ver, is_child, compact_state),
            crate::surfaces::infinite::composer_ui_key(s),
        ),
        (rune::Tracked::untracked(&s.composer), plan_fingerprint(s)),
    );
    rune::region_with("composer-dock", inputs, || {
        if let Route::Session { id, .. } = &*s.route
            && s.session(id).is_some_and(|i| i.parent.is_some())
        {
            let dock = session_view::composer::request_dock(s, p).map(|el| el.mb(8.0));
            let status = crate::subagents::reply::status_line(s, p, id);
            return col()
                .key("composer-dock")
                .w_full()
                .center()
                .px(crate::view::DOCK_SIDE)
                .pb(crate::view::DOCK_SIDE)
                .children(dock)
                .children(status);
        }
        let missing = crate::location_missing::replaces_composer(s);
        let recovery = (!missing).then(|| crate::surfaces::infinite::recovery_banner(s, p)).flatten();
        let queue = match &*s.route {
            Route::Session { id, .. } => {
                (!missing).then(|| col().key("queue-room").w_full().items_center().child(crate::queue::panel(s, p, id, s.busy(id))))
            }
            _ => None,
        };
        let body = if missing {
            crate::location_missing::panel(s, p)
        } else if crate::free_limit::replaces_composer(s) {
            crate::free_limit::panel(s, p)
        } else {
            composer(s, p)
        };
        let band = crate::surfaces::ambience::band(s, p);
        let plan_card = match &*s.route {
            Route::Session { id, .. } if !missing => s
                .session(id)
                .filter(|i| i.parent.is_none())
                .and_then(|i| { let st = crate::session::plan::read_state(&i.metadata)?; (st.phase == "awaiting-approval").then_some((id.clone(), st)) })
                .map(|(id, st)| super::plan_gate::gate(s, p, &id, &st)),
            _ => None,
        };
        let plan_badge = (!missing).then(|| super::plan_gate::badge(s, p)).flatten();
        col()
            .key("composer-dock")
            .w_full()
            .center()
            .px(crate::view::DOCK_SIDE)
            .pb(crate::view::DOCK_SIDE)
            .children(recovery)
            .children(queue)
            .children(band)
            .children(plan_card)
            .children(plan_badge)
            .child(body)
    })
}

pub(super) fn composer(s: &App, p: &Pal) -> El {
    let base = session_view::composer::composer(s, p)
        .on_drop_files(crate::dropzone::drop)
        .accepts_files(session_view::images::drag::is_own)
        .on_drop_hover(crate::dropzone::hover);
    let base = match crate::surfaces::infinite::composer_border(s) {
        Some(c) => base.outline(2.0, 0.0, c),
        None => base,
    };
    match crate::surfaces::infinite::composer_fill_override(s, session_view::composer::composer_fill(p)) {
        Some(c) => base.fill(c),
        None => base,
    }
}

pub(crate) fn composer_in(s: &App, p: &Pal, scope: &str) -> El {
    session_view::composer::composer_in(s, p, scope)
}

impl session_view::dock::DockHost for App {
    fn dock(&self) -> &session_view::dock::Dock {
        self.kernel.slots.get(&crate::question::QUESTION)
    }
    fn dock_mut(&mut self) -> &mut session_view::dock::Dock {
        self.kernel.slots.get_mut(&crate::question::QUESTION)
    }
    fn dock_pending(&self, id: &str) -> Vec<opencode_kit::model::Pending> {
        self.pending_for(id).into_iter().cloned().collect()
    }
    fn dock_parent(&self, id: &str) -> Option<String> {
        self.session(id).and_then(|i| i.parent.clone())
    }
    fn dock_auto_accept(&self) -> bool {
        self.settings.auto_accept
    }
    fn dock_question_composer(&self) -> bool {
        self.settings.question_composer_with_default(self.live())
    }
    fn dock_question_submit(&self) -> session_view::dock::question::SubmitKey {
        match self.settings.question_submit {
            crate::settings::QuestionSubmitKey::Enter => session_view::dock::question::SubmitKey::Enter,
            crate::settings::QuestionSubmitKey::ModEnter => session_view::dock::question::SubmitKey::ModEnter,
        }
    }
    fn dock_reply_permission(&mut self, id: &str, decision: &str) {
        self.reply_permission(id, decision);
    }
    fn dock_submit_form(&mut self, id: &str) {
        self.submit_form(id);
    }
    fn dock_dismiss_form(&mut self, id: &str) {
        self.dismiss_form(id);
    }
    fn dock_waiting(&self, id: &str) -> bool {
        self.pending.iter().any(|p| p.id() == id)
    }
    fn dock_busy(&self, id: &str) -> bool {
        self.kernel.slots.get(&crate::permission::PERMISSION_SENT).busy(id)
    }
    fn dock_refocus(&self) -> bool {
        self.subagent_page().is_none()
    }
    fn dock_shortcut(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        self.shortcut(ev, tx)
    }
}

impl ComposerHost for App {
    fn composer_focus_ring(&self) -> bool { self.settings.composer_focus_ring }
    fn composer_docked_actions(&self) -> bool { touch::mounted(self) }
    fn composer_active_option(&self) -> Option<String> {
        self.mention_active().map(|k| format!("mention-{k}")).or_else(|| self.slash_active().map(|id| format!("command-{id}")))
    }
    fn composer_edit(&self) -> &TextEdit {
        rune::Tracked::untracked(&self.composer)
    }
    fn composer_edit_mut(&mut self) -> &mut TextEdit {
        &mut self.composer
    }
    fn composer_busy(&self) -> bool {
        matches!(&*self.route, Route::Session { id, .. } if self.busy(id))
    }
    fn composer_send(&mut self, tx: &mut Tx) {
        self.send(tx);
    }
    fn composer_send_in_place(&mut self, tx: &mut Tx) {
        self.submit_mode(crate::send::SubmitMode::InPlace, tx);
    }
    fn composer_shift_held(&self) -> bool {
        *self.kernel.slots.get(&crate::attachments::SHIFT_HELD)
    }
    fn composer_stop(&mut self, tx: &mut Tx) {
        crate::stop::press(self, tx);
    }
    fn composer_attachments(&self) -> &[Attachment] {
        &self.composer_ext.attach.files
    }
    fn composer_remove_attachment(&mut self, id: &str) {
        self.composer_ext.attach.files.retain(|f| crate::attachments::identity(f) != id);
        self.suggest_edited();
    }
    fn composer_paste_attachment(&mut self, a: Attachment) -> bool {
        if !self.composer_ext.attach.add(a) {
            crate::status_toast::say(self, t!("prompt.toast.attachmentDuplicate.title"), "");
        }
        self.suggest_edited();
        true
    }
    fn composer_paste_files(&mut self, files: &[std::path::PathBuf]) -> bool {
        for path in files {
            self.attach_path(path);
        }
        true
    }
    fn composer_pick_attachment(&mut self, tx: &mut Tx) {
        self.pick_attachment(tx);
    }
    fn composer_path_attachments(&self) -> &[PathAttachment] {
        &self.composer_ext.attach.paths
    }
    fn composer_remove_path_attachment(&mut self, path: &str) {
        self.composer_ext.attach.paths.retain(|f| f.path != path);
        self.suggest_edited();
    }
    fn composer_uploading(&self) -> Vec<(String, String, u32)> {
        self.composer_ext.attach.uploads.list().iter().map(|u| (u.id.clone(), u.name.clone(), u.percent())).collect()
    }
    fn composer_cancel_upload(&mut self, id: &str) {
        self.cancel_upload(id);
    }
    fn composer_quote_chips(&self, p: &Pal) -> Vec<El> {
        crate::quote_cards::chips(self, p).into_iter().chain(crate::add_selection::chips(self, p)).collect()
    }
    fn composer_has_extra_payload(&self) -> bool {
        self.kernel.slots.get(&crate::quote::QUOTE).any()
    }
    fn composer_placeholder(&self) -> String {
        let queued = matches!(&*self.route, Route::Session { id, .. } if self.inbox_for(id).is_some_and(|i| i.queued().next().is_some()));
        if self.kernel.slots.get(&crate::add_menu::ADD_MENU).shell() {
            t!("prompt.placeholder.shell", example = "git status")
        } else if self.composer_busy() || queued {
            t!("ui.promptInput.placeholder.followUp", slash = "/", at = "@")
        } else {
            t!("ui.promptInput.placeholder.normal", slash = "/", at = "@")
        }
    }
    fn composer_ghost_text(&self) -> Option<(&str, &str)> {
        crate::plugin_host::services::composer_state::active_ghost_text(self)
    }
    fn composer_shell_mode(&self) -> bool {
        self.kernel.slots.get(&crate::add_menu::ADD_MENU).shell()
    }
    fn composer_spellcheck(&self) -> bool {
        self.settings.spellcheck
    }
    fn composer_dictating(&self) -> bool {
        crate::dictation::is_active(self)
    }
    fn composer_border_underlay(&self) -> bool {
        matches!(*self.route, Route::Session { .. })
    }
    fn composer_editing(&self) -> bool {
        self.queue_editing().is_some()
    }
    fn composer_face(&self, p: &Pal) -> Option<Vec<El>> {
        session_view::dock::face(self, p)
    }
    fn composer_face_transition(&self) -> Transition {
        crate::question::face_transition(self)
    }
    fn composer_face_bare(&self) -> bool {
        session_view::dock::bare(self)
    }
    fn composer_toolbar_items(&self, p: &Pal, scope: &str, queues: bool) -> Vec<El> {
        if scope.is_empty() && self.composer_docked_actions() {
            return session_view::pickers::view::triggers(self, p);
        }
        toolbar_items(self, p, scope, queues)
    }
    fn composer_below_toolbar(&self, p: &Pal) -> Option<El> {
        crate::dictation::status(self, p)
    }
    fn composer_held_height(&self) -> Option<f32> {
        self.kernel.slots.get(&crate::suggestions::SUGGEST).state.held_height()
    }
    fn composer_on_change(&mut self, tx: &mut Tx) {
        crate::plugin_host::services::composer_state::on_composer_edit(self);
        crate::tab_hints::cancel(self, tx);
        if self.composer_typed() {
            tx.animated();
            return;
        }
        crate::quote::typed(self, tx);
        self.suggest_input(tx);
    }
    fn composer_set_hovered(&mut self, hovered: bool) {
        if self.composer_ext.pickers.composer_hovered != hovered {
            self.composer_ext.pickers.composer_hovered = hovered;
        }
    }
    fn composer_on_pill_secondary(&mut self, id: &str, press: rune::PointerPress, tx: &mut Tx) -> bool {
        let Some(sid) = id.strip_prefix("session:") else { return false };
        if !crate::mentions::wire::session_id_ok(sid) {
            return false;
        }
        crate::mentions::refs::open_session_chip_menu(self, sid, press, tx);
        true
    }
    fn composer_on_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        crate::tab_hints::key_down(self, ev, tx);
        if ev.key == Key::Enter && self.composer_docked_actions() && !self.composer.is_composing() {
            if ev.mods.cmd || ev.mods.ctrl {
                if !tx.key_repeat() { self.send(tx); }
            } else {
                self.composer.insert("\n");
                self.composer_on_change(tx);
            }
            return true;
        }
        if crate::popup::key(self, ev, tx)
            || crate::plugin_host::popover_key(self, ev, tx)
            || crate::plugin_host::dialog_key(self, ev, tx)
            || self.fork_key(ev, tx)
            || self.jump_key(ev, tx)
            || self.suggest_key(ev, tx)
            || self.add_key(ev, tx)
            || self.draft_location_key(ev, tx)
            || crate::subagents::reply::esc(self, ev, tx)
            || self.queue_edit_key(ev, tx)
            || crate::stop::key(self, ev, tx)
        {
            return true;
        }
        if ev.key == Key::Escape && !self.route_busy() && crate::status_toast::key(self, ev, tx) {
            return true;
        }
        if ev.key == Key::Escape && crate::dictation::is_active(self) && crate::dictation::key(self, ev, tx) {
            return true;
        }
        if ev.key == Key::Escape {
            crate::escape::key(self, ev, tx);
            return true;
        }
        if crate::keys::global(self, ev, tx) {
            return true;
        }
        if crate::keymap::Bind::SubmitFirst.matches_tx(ev, tx) {
            if !tx.key_repeat() {
                self.submit_mode(crate::send::SubmitMode::QueueFirst, tx);
            }
            return true;
        }
        if crate::keymap::Bind::SubmitInPlace.matches_tx(ev, tx) {
            if !tx.key_repeat() {
                self.submit_mode(crate::send::SubmitMode::InPlace, tx);
            }
            return true;
        }
        if crate::keymap::Bind::SubmitAlternate.matches_tx(ev, tx) {
            if !tx.key_repeat() {
                self.submit_mode(crate::send::SubmitMode::Alternate, tx);
            }
            return true;
        }
        self.shortcut(ev, tx) || self.picker_key(ev, tx) || self.history_key(ev, tx)
    }
}

fn toolbar_items(s: &App, p: &Pal, scope: &str, queues: bool) -> Vec<El> {
    let selected = s.selection();
    let model = selected.model;
    let effort = if model.variant.is_empty() {
        t!("common.default").into()
    } else {
        model::capitalize(&model.variant)
    };
    let agent = (s.settings.show_agent || s.subagent_page().is_some()).then(|| model::capitalize(&selected.agent));
    let model_name = s.composer_ext.pickers.composer_model_name(&model);
    let provider = s.composer_ext.pickers.provider_label(&model);
    let model_label = match &provider {
        Some(provider) => format!("{provider} / {model_name}"),
        None => model_name.clone(),
    };
    let draft = matches!(*s.route, Route::Draft(_));
    let mic = if crate::headless() {
        None
    } else {
        crate::dictation::toolbar(s, p).or_else(|| {
            crate::surfaces::infinite::dictate_button(s, p, |s: &mut App, tx: &mut Tx| {
                let end = s.composer.text.len();
                s.composer.set_selection(end, end);
                s.composer.focused = true;
                tx.focus("prompt", false);
            })
        })
    };
    let dictating = crate::dictation::is_active(s);
    let default_effort = model.variant.is_empty() || model.variant == "default";
    let speed = s.speed_shown().then(|| model::capitalize(&s.picker_current(Kind::Speed)));
    let badge = session_view::pickers::view::model_trigger_badge(s, &model.key());
    let badge_text = badge.as_ref().map(|(l, _)| l.as_str());
    let fold_with = |effort: Option<&str>| folds(s, scope, agent.as_deref(), &model_label, badge_text, [effort, speed.as_deref()], mic.is_some(), dictating);
    let fold = fold_with(s.has_effort().then_some(effort.as_str()).filter(|_| !default_effort));
    let effort_shows = s.has_effort() && fold.effort && (!default_effort || fold_with(Some(effort.as_str())) == fold);
    let agent = agent.and_then(|name| match fold.agent {
        Agent::Name => Some(picker_trigger(s, p, Kind::Agent, &name, p.muted, fold.chevrons)),
        Agent::Icon => Some(agent_icon(s, p, &name)),
        Agent::Gone => None,
    });
    let hidden = |el: El| crate::add_menu::shell_hidden(s, el);
    let mut out = vec![crate::add_menu::trigger(s, p)];
    let plan_id = s.session_route_id();
    if draft {
        // A new-session draft has no plan mode control in packages/app/src/new-session/view.tsx; the agent trigger reads Build.
        if let Some(agent) = agent {
            out.push(agent);
        }
    } else {
        out.push(opencode_ui::mode_switch::switch::<App>(p, "composer-mode", s.plan_mode_for(plan_id.as_deref()), |s, m, tx| {
            let id = s.session_route_id();
            s.set_plan_mode(id.as_deref(), m, tx);
        }));
    }
    out.push(hidden(session_view::pickers::view::model_trigger(s, p, provider.as_deref(), &model_name, badge.as_ref().map(|(l, d)| (l.as_str(), *d)), fold.chevrons).shrink().min_w(0.0)));
    let has_user_msg = s.open_root_session().and_then(|id| s.transcripts.get(&id)).is_some_and(|t| t.messages.iter().any(|m| matches!(m, opencode_kit::model::Message::User { .. })));
    if fold.compact && has_user_msg {
        out.push(hidden(quick_compact_button(s, p, !model.key().is_empty())));
    }
    if effort_shows {
        out.push(hidden(session_view::pickers::view::effort_trigger(s, p, &model.variant, fold.chevrons)));
    }
    if speed.is_some() && fold.effort {
        out.push(hidden(session_view::pickers::view::speed_trigger(s, p, fold.chevrons)));
    }
    let actions = if s.kernel.slots.get(&crate::add_menu::ADD_MENU).shell() {
        Some(crate::add_menu::exit_shell_button(p, s.layout.narrow.sm()))
    } else {
        let editing = s.queue_editing().is_some() && session_view::composer::ready(s);
        let steer = editing || s.settings.follow_up == crate::settings::FollowUp::Queue;
        let has_queue = !editing
            && matches!(&*s.route, Route::Session { id, .. } if !crate::queue::rows(s, id).is_empty());
        (queues || editing)
            .then(|| {
                let room = rune::memo::layout_size("room").map_or(f32::INFINITY, |[w, _]| w);
                crate::queue::alternate_hint::<App>(p, room, s.layout.narrow.sm(), steer, has_queue)
            })
            .flatten()
    };
    out.push(spacer().key("room").h(28.0).min_w(0.0).justify_end().center_y().children(actions));
    out.extend(mic.filter(|_| (fold.mic && !s.kernel.slots.get(&crate::add_menu::ADD_MENU).shell()) || dictating).map(|m| m.transition(rune::Transition::none())));
    out
}

#[allow(clippy::too_many_arguments)]
fn folds(
    s: &App,
    scope: &str,
    agent: Option<&str>,
    model: &str,
    badge: Option<&str>,
    after: [Option<&str>; 2],
    mic: bool,
    dictating: bool,
) -> narrow::Toolbar {
    let room = rune::memo::layout_with(&super::header::scoped(scope, "composer"), |r| r[2] - 16.0);
    let label = |text: &str, chevron: bool| 11.0 + narrow::text_w(text, UI) + if chevron { 27.0 } else { 11.0 };
    let need = |k: usize| {
        let t = narrow::Toolbar::after(k);
        let mut items = vec![30.0, 0.0, 28.0];
        if s.kernel.slots.get(&crate::add_menu::ADD_MENU).shell() {
            let keys = if s.layout.narrow.sm() { 6.0 + narrow::text_w(t!("common.key.esc"), UI_SMALL) + 8.0 } else { 0.0 };
            items.push(narrow::text_w(t!("ui.promptInput.exitShell"), UI_MED) + keys + 12.0 + 10.0);
        }
        if mic && (t.mic || dictating) {
            items.push(28.0);
        }
        match (agent, t.agent) {
            (Some(name), Agent::Name) => items.push(label(name, t.chevrons)),
            (Some(_), Agent::Icon) => items.push(28.0),
            _ => {}
        }
        let badge_w = badge.map_or(0.0, |b| 4.0 + 8.0 + narrow::text_w(b, session_view::pickers::view::TRIGGER_BADGE));
        let whole = label(model, t.chevrons) + if model.contains(" / ") { 4.0 } else { 0.0 } + badge_w;
        items.push(if t.model_whole { whole } else { whole.min(narrow::MODEL_FLOOR) });
        if t.compact && !s.kernel.slots.get(&crate::add_menu::ADD_MENU).shell() {
            let compact_title = t!("command.session.compact");
            items.push(8.0 + 16.0 + 6.0 + narrow::text_w(&compact_title, UI.features("\"tnum\"")) + 8.0);
        }
        if t.effort {
            items.extend(after.iter().flatten().map(|name| label(name, t.chevrons)));
        }
        items.iter().sum::<f32>() + 2.0 * (items.len() - 1) as f32
    };
    narrow::Toolbar::after(narrow::steps(room, narrow::Toolbar::FOLDS, need))
}

fn quick_compact_button(s: &App, p: &Pal, has_model: bool) -> El {
    #[cfg(not(target_arch = "wasm32"))]
    let recovering = {
        use opencode_feature_infinite::InfiniteHost as _;
        s.infinite().recovering
    };
    #[cfg(target_arch = "wasm32")]
    let recovering = false;

    let root = s.open_root_session();
    let t_opt = root.as_deref().and_then(|id| s.transcripts.get(id));
    let has_user_msg = t_opt.is_some_and(|t| {
        t.messages
            .iter()
            .any(|m| matches!(m, opencode_kit::model::Message::User { .. }))
    });
    let compacting = t_opt.is_some_and(|t| {
        t.messages.iter().any(|m| {
            matches!(
                m,
                opencode_kit::model::Message::Compaction(c)
                    if c.status == opencode_kit::model::CompactionStatus::Running
            )
        })
    });
    let can_compact = root.is_some() && has_user_msg && has_model && !compacting;
    let disabled = !can_compact || recovering;

    let title: String = t!("command.session.compact").into();
    let description: String = t!("command.session.compact.description").into();
    let glyph = if compacting {
        rune_kit::Loader::new().size(14.0).build(crate::palette::kit(p))
    } else {
        icon(&ic::COLLAPSE, 16.0).color(p.icon_muted)
    };
    let btn = row()
        .key("composer-quick-compact")
        .role("button")
        .label(title.clone())
        .help(format!("{title}\n{description}"))
        .help_above()
        .h(28.0)
        .px(8.0)
        .gap(6.0)
        .radius(6.0)
        .center_y()
        .child(glyph)
        .child(text(title).font(UI.features("\"tnum\"")).color(p.muted));
    if disabled {
        btn.opacity(0.45).disabled(true).focusable(false)
    } else {
        btn.hover(p.hover)
            .press(p.pressed)
            .focus_inset(p)
            .preserve_focus_on_press(true)
            .on_press_tx(|s: &mut App, tx: &mut Tx| {
                tx.instant();
                crate::shell::commands::compact(s, tx);
            })
    }
}

fn agent_icon(s: &App, p: &Pal, name: &str) -> El {
    session_view::pickers::view::agent_icon(s, p, name)
}

pub(super) fn picker_trigger(s: &App, p: &Pal, kind: Kind, label: &str, color: Color, chevron: bool) -> El {
    session_view::pickers::view::trigger(s, p, kind, label, color, chevron)
}

pub(super) fn status_bar(s: &App, p: &Pal, info: Option<&SessionInfo>) -> El {
    let dir = info.map_or(String::new(), |i| s.tilde(crate::servers::runtime::active(s), &i.directory));
    let live = s.live();
    row()
        .key("status")
        .h(28.0)
        .px(16.0)
        .gap(12.0)
        .center_y()
        .child(icon(&ic::FOLDER, 14.0).color(p.icon_faint))
        .child(text(dir).font(UI_SMALL).color(p.faint).truncate_fade())
        .child(spacer())
        .child(el().size(6.0, 6.0).radius(3.0).fill(if live { p.success } else { p.icon_faint }))
        .child(text((*s.diag.status).clone()).font(UI_SMALL).color(p.faint))
}

mod badge_scenes {
    use std::collections::HashMap;
    use serde_json::json;
    use crate::App;
    use crate::pickers::PickerHost as _;

    fn seed(s: &mut App, free: bool, left: Option<f64>) {
        crate::scenes::open_scene(s);
        s.finish_stream();
        let cost = if free { 0.0 } else { 5.0 };
        let id = if free { "big-pickle" } else { "claude-opus-5" };
        let name = if free { "Big Pickle" } else { "Claude Opus 5" };
        let key = format!("opencode:{id}");
        s.composer_ext.pickers.load_providers(&json!([{ "id": "opencode", "name": "OpenCode" }]));
        s.composer_ext.pickers.load_models(&json!([
            { "id": id, "providerID": "opencode", "name": name, "cost": [{ "input": cost }], "limit": { "context": 200000 } }
        ]));
        s.open_picker(crate::pickers::Kind::Model);
        s.choose_picker(&key);
        if let Some(left) = left {
            let label = opencode_i18n::t!("usage.budget.left", amount = opencode_i18n::usd(left, 2));
            let mut badges = HashMap::new();
            badges.insert(key, (label, left <= 0.0, Some(left)));
            s.plugins.set_model_badges("scene", 0, badges);
        } else {
            s.plugins.clear_model_badges("scene", None);
        }
    }

    rune_register::register!(crate::scenes::SCENE_LIST: crate::scenes::Scene = [
        ("composer-badge-free", |s| seed(s, true, None)),
        ("composer-badge-low", |s| seed(s, false, Some(2.5))),
        ("composer-badge-out", |s| seed(s, false, Some(0.5))),
    ]);
}