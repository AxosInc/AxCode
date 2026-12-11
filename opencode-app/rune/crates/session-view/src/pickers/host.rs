
use opencode_kit::model::{ModelRef, capitalize};
use rune::{El, Key, KeyEvent, TextEdit, Tx};

use super::{ADD_PROJECT_KEY, Choice, Effort, FAVORITES, FREE, Item, Kind, Model, ModelAction, Pickers, RECENT, Selection, hover, menu, search, speed};
use super::hover::ModelHover;
use crate::composer::ComposerHost;
use crate::palette::Pal;
use crate::popover::{self as pop, Nav, cycle, nav_tx};

pub trait PickerHost: ComposerHost {
    fn model_budget(&self, _key: &str) -> Option<(String, bool)> { None }
    fn model_budget_left(&self, _key: &str) -> Option<f64> { None }
    fn picker_workspace_header(&self) -> Option<super::WorkspaceHeaderInfo> { None }
    fn picker_activate_account(&mut self, _account_id: &str, _label: &str, _tx: &mut Tx) {}
    fn picker_connect_opencode(&mut self, _accounts: bool, _tx: &mut Tx) {}
    fn picker_view_usage(&mut self, _tx: &mut Tx) {}
    fn picker_now_ms(&self) -> i64 { super::wall_ms() }
    fn pickers(&self) -> &Pickers;
    fn pickers_mut(&mut self) -> &mut Pickers;

    fn picker_scope(&self) -> String;
    fn picker_draft(&self) -> bool {
        false
    }
    fn picker_running(&self) -> Option<Selection>;
    fn picker_reverted(&self) -> bool {
        false
    }
    fn picker_fallback_model(&self) -> Option<ModelRef> {
        None
    }
    fn picker_subagent(&self) -> Option<(String, Selection)> {
        None
    }
    fn picker_changed(&mut self, _scope: &str) {}
    fn picker_show_agent(&self) -> bool {
        true
    }
    fn picker_search_key(&mut self, _ev: &KeyEvent, _tx: &mut Tx) -> bool {
        false
    }

    fn picker_model_opening(&mut self, _tx: &mut Tx) {}
    fn picker_agent_opening(&mut self, _tx: &mut Tx) {}

    fn picker_model_actions(&self) -> Vec<ModelAction> {
        vec![ModelAction::Manage]
    }
    fn picker_model_action(&mut self, _action: ModelAction, _tx: &mut Tx) {}
    fn picker_open_unpaid(&mut self, _tx: &mut Tx) -> bool {
        false
    }

    fn picker_provider_mark(&self, _p: &Pal, _provider: &str) -> Option<El> {
        None
    }

    fn picker_projects(&self) -> Vec<Item> {
        Vec::new()
    }
    fn picker_project_current(&self) -> String {
        String::new()
    }
    fn picker_choose_project(&mut self, _key: &str, _tx: &mut Tx) {}
    fn picker_project_lead(&self, _p: &Pal, _key: &str, _label: &str) -> Option<El> {
        None
    }

    fn durable(&self) -> Selection {
        let pk = self.pickers();
        let info = self.picker_running();
        let agent = pk.effective_agent(info.as_ref().map_or("", |i| i.agent.as_str())).to_owned();
        if let Some(model) = info.map(|i| i.model).filter(|m| !m.id.is_empty()) {
            return Selection { model, agent, effort: Effort::Chosen };
        }
        let model = pk.agent_models.get(&agent).cloned().or_else(|| self.picker_fallback_model()).unwrap_or_default();
        self.with_inherited(Selection { model, agent, effort: Effort::Inherited })
    }

    fn selection(&self) -> Selection {
        match self.pickers().selections.get(&self.picker_scope()) {
            Some(pick) => self.with_inherited(pick.clone()),
            None => self.durable(),
        }
    }

    fn with_inherited(&self, pick: Selection) -> Selection {
        self.pickers().resolve_selection(pick, self.picker_draft())
    }

    fn picked_choice(&self) -> (Option<String>, Option<ModelRef>) {
        if let Some((id, info)) = self.picker_subagent() {
            let picked = self.pickers().selections.get(&id);
            let agent = picked.map(|p| p.agent.clone()).unwrap_or(info.agent);
            let model = picked.map(|p| p.model.clone()).unwrap_or(info.model);
            return (Some(agent).filter(|a| !a.is_empty()), Some(model).filter(|m| !m.id.is_empty()));
        }
        let scope = self.picker_scope();
        let draft = self.picker_draft();
        let pk = self.pickers();
        let has_override = pk.selections.get(&scope).is_some();
        let picked = self.selection();
        if draft {
            let agent = (!picked.agent.is_empty()).then(|| picked.agent.clone());
            let model = (!picked.model.id.is_empty()).then(|| picked.model.clone());
            return (agent, model);
        }
        let running = self.picker_running();
        let running_agent = running.as_ref().map(|i| i.agent.as_str()).filter(|a| !a.is_empty());
        let running_model = running.as_ref().map(|i| &i.model).filter(|m| !m.id.is_empty());
        let agent = match running_agent {
            Some(cur) => (picked.agent != cur && !picked.agent.is_empty()).then(|| picked.agent.clone()),
            None => (!picked.agent.is_empty() && (has_override || !pk.agents.is_empty())).then(|| picked.agent.clone()),
        };
        let model_matches = running_model.is_some_and(|cur| super::same_model(cur, &picked.model));
        let lag = pk.last_switched.get(&scope).is_some_and(|last| !super::same_model(last, &picked.model));
        let model = (agent.is_some() || self.picker_reverted() || !model_matches || lag)
            .then(|| picked.model.clone())
            .filter(|m| !m.id.is_empty());
        (agent, model)
    }

    fn picker_items_for(&self, kind: Kind) -> Vec<Item> {
        let selection = self.selection();
        let pk = self.pickers();
        match kind {
            Kind::Model => model_items(pk),
            Kind::Agent => pk.agents.iter().map(|a| Item::new(a.clone(), capitalize(a))).collect(),
            Kind::Effort => {
                let variants = pk.models.iter().find(|m| m.id == selection.model.id && m.provider == selection.model.provider);
                std::iter::once(Item::new("default", opencode_i18n::t!("common.default")))
                    .chain(variants.into_iter().flat_map(|m| &m.variants).map(|v| Item::new(v.clone(), capitalize(v)))).collect()
            }
            Kind::Speed => pk.speeds(&selection.model.key()).into_iter()
                .map(|(id, _)| if id == speed::STANDARD { Item::new(id, capitalize(opencode_i18n::t!("composer.speed.standard"))) } else { Item::new(id.clone(), capitalize(&id)) }).collect(),
            Kind::Project => self.picker_projects(),
        }
    }

    fn picker_items(&self) -> Vec<Item> {
        self.pickers().open().map_or_else(Vec::new, |kind| self.picker_items_for(kind))
    }

    fn model_effort(&self, key: &str) -> Option<String> {
        let pk = self.pickers();
        let m = pk.models.iter().find(|m| m.key == key).filter(|m| !m.variants.is_empty())?;
        let s = self.selection();
        let current = pk.standard_key(&s.model.key()) == key;
        let effort = pk.staged.get(key).cloned()
            .or_else(|| current.then(|| s.model.variant.clone()))
            .unwrap_or_else(|| pk.inherited_effort(&s.agent, &m.key, self.picker_draft()));
        Some(if effort == "default" { String::new() } else { effort })
    }

    fn step_effort(&mut self, key: &str, step: i64) -> bool {
        let Some(now) = self.model_effort(key) else { return false };
        let Some(m) = self.pickers().models.iter().find(|m| m.key == key) else { return false };
        let options: Vec<String> = std::iter::once(String::new()).chain(m.variants.iter().cloned()).collect();
        let at = options.iter().position(|v| *v == now);
        let next = options[cycle(options.len(), at, step)].clone();
        self.pickers_mut().stage_effort(key, &next);
        true
    }

    fn toggle_favorite(&mut self, key: &str, by_pointer: bool) {
        let pk = self.pickers_mut();
        pk.prefs.toggle_favorite(key);
        if by_pointer { pk.point(key.to_owned()) } else { pk.activate(key.to_owned()) }
        pk.search.focused = pk.open() == Some(Kind::Model);
    }

    fn has_effort(&self) -> bool {
        let m = self.selection().model;
        self.pickers().models.iter().find(|x| x.id == m.id && x.provider == m.provider).is_some_and(|x| !x.variants.is_empty())
    }

    fn has_speeds(&self) -> bool {
        !self.pickers().speeds(&self.selection().model.key()).is_empty()
    }

    fn speed_shown(&self) -> bool {
        self.has_speeds() && self.picker_current(Kind::Speed) != speed::STANDARD
    }

    fn picker_current(&self, kind: Kind) -> String {
        let s = self.selection();
        match kind {
            Kind::Model => self.pickers().standard_key(&s.model.key()),
            Kind::Speed => self.pickers().speed_of(&s.model.key()),
            Kind::Agent => s.agent,
            Kind::Effort => if s.model.variant.is_empty() { "default".into() } else { s.model.variant },
            Kind::Project => self.picker_project_current(),
        }
    }

    fn picker_active(&self) -> Option<String> {
        let items = self.picker_items();
        let pk = self.pickers();
        if pk.open() == Some(Kind::Model) {
            pk.active.resolve(items.iter().map(|i| i.key.as_str()))
        } else {
            pk.menu.menu_active().filter(|k| items.iter().any(|i| i.key == *k)).map(str::to_owned)
        }
    }

    fn apply_menu_effect(&mut self, effect: menu::Effect, tx: &mut Tx) {
        match effect {
            menu::Effect::None => {}
            menu::Effect::FocusModelSearch => {
                self.pickers_mut().search.focused = true;
                self.composer_edit_mut().focused = false;
            }
            menu::Effect::Focus { key, ring, scroll_option } => {
                self.composer_edit_mut().focused = false;
                if let Some(opt) = scroll_option {
                    tx.scroll_into_view_in("picker-scroll", format!("option-{opt}"));
                }
                tx.focus(key, ring);
            }
            menu::Effect::ReturnTrigger { key, ring } => {
                self.composer_edit_mut().focused = false;
                tx.return_focus(key, ring);
            }
            menu::Effect::FocusComposer => {
                self.composer_edit_mut().focused = true;
            }
            menu::Effect::LeaveFocus => {
                self.composer_edit_mut().focused = false;
            }
        }
    }

    fn open_picker_with(&mut self, kind: Kind, gesture: menu::Gesture, tx: &mut Tx) {
        let opening_model = kind == Kind::Model && self.pickers().open() != Some(Kind::Model);
        let opening_agent = kind == Kind::Agent && self.pickers().open() != Some(Kind::Agent);
        if opening_model
            && !self.pickers().has_paid_provider()
            && self.pickers().models.iter().any(|m| m.free)
            && self.picker_open_unpaid(tx)
        {
            return;
        }
        if opening_agent {
            self.picker_agent_opening(tx);
        }
        let item_keys: Vec<String> = self.picker_items_for(kind).into_iter().map(|i| i.key).collect();
        let pk = self.pickers_mut();
        let eff = menu::step(&mut pk.menu, menu::Event::Open { kind, gesture, items: &item_keys });
        pk.search = TextEdit::new("");
        pk.search.focused = false;
        pk.staged.clear();
        pk.hover = hover::Hover::fresh();
        pk.header_menu.close();
        if pk.open() == Some(Kind::Model) {
            pk.active.clear();
        }
        self.apply_menu_effect(eff, tx);
        if opening_model {
            self.picker_model_opening(tx);
        }
        if self.pickers().open() == Some(Kind::Model) && let Some(key) = self.picker_active() {
            self.flyout_event(hover::machine::Event::Highlight { id: &key, option: None }, tx);
        }
    }

    fn open_picker(&mut self, kind: Kind) {
        self.open_picker_with(kind, menu::Gesture::Keyboard(menu::EntryFocus::First), &mut Tx::default());
    }

    fn close_picker_with(&mut self, reason: menu::CloseReason, tx: &mut Tx) {
        let pk = self.pickers_mut();
        let eff = menu::step(&mut pk.menu, menu::Event::Close(reason));
        pk.hover = hover::Hover::fresh();
        pk.header_menu.close();
        pk.search.focused = false;
        pk.search.cancel_composition();
        pk.search.break_history_group();
        self.apply_menu_effect(eff, tx);
    }

    fn close_picker(&mut self, restore: bool) {
        let reason = if restore { menu::CloseReason::Escape } else { menu::CloseReason::Replaced };
        self.close_picker_with(reason, &mut Tx::default());
    }

    fn hover_picker_option(&mut self, key: String, tx: &mut Tx) {
        let eff = menu::step(&mut self.pickers_mut().menu, menu::Event::Hover(key));
        self.apply_menu_effect(eff, tx);
    }

    fn apply_selection_for(&mut self, kind: Kind, key: &str) -> bool {
        let mut selected = self.selection();
        let session = self.picker_scope();
        let draft = self.picker_draft();
        if !draft { selected.effort = Effort::Chosen; }
        let fallback = (kind == Kind::Agent).then(|| self.picker_fallback_model()).flatten();
        let pk = self.pickers_mut();
        match kind {
            Kind::Model => {
                let key = &pk.standard_key(key);
                let target = pk.remembered_speed(key);
                let Some(m) = pk.models.iter().find(|m| m.key == target).cloned() else { return false };
                pk.prefs.picked(key);
                let same = pk.standard_key(&selected.model.key()) == *key;
                selected.model.id = m.id.clone();
                selected.model.provider = m.provider.clone();
                let staged = pk.staged.get(key).cloned();
                match staged {
                    Some(staged) => {
                        pk.prefs.set_variant(key, &staged);
                        selected.model.variant = staged;
                        selected.effort = Effort::Chosen;
                    }
                    None if same => {}
                    None => selected.effort = Effort::Inherited,
                }
            }
            Kind::Agent => {
                if selected.agent == key { return true; }
                if !draft {
                    let left = Choice { model: selected.model.clone(), effort: Effort::Chosen };
                    pk.choices.entry(session.clone()).or_default().insert(selected.agent.clone(), left);
                }
                match pk.choices.get(&session).and_then(|c| c.get(key)).cloned() {
                    Some(c) => {
                        selected.model = c.model;
                        selected.effort = if draft { Effort::Inherited } else { c.effort };
                    }
                    None => {
                        if let Some(m) = pk.agent_models.get(key).cloned().or(fallback) {
                            selected.model = m;
                            selected.effort = Effort::Inherited;
                        }
                    }
                }
                selected.agent = key.into();
            }
            Kind::Effort => {
                selected.model.variant = if key == "default" { String::new() } else { key.into() };
                selected.effort = Effort::Chosen;
                let standard = pk.standard_key(&selected.model.key());
                pk.prefs.set_variant(&standard, &selected.model.variant);
            }
            Kind::Speed => {
                let now = selected.model.key();
                let Some((_, target)) = pk.speeds(&now).into_iter().find(|(id, _)| id == key) else { return false };
                let Some(m) = pk.models.iter().find(|m| m.key == target) else { return false };
                selected.model.id = m.id.clone();
                pk.prefs.set_speed(&pk.standard_key(&now), Some(key).filter(|k| *k != speed::STANDARD));
            }
            Kind::Project => return false,
        }
        if selected.effort == Effort::Inherited {
            selected.model.variant = pk.inherited_effort(&selected.agent, &selected.model.key(), draft);
            if !draft { selected.effort = Effort::Chosen; }
        }
        if draft && kind != Kind::Agent { pk.remember_draft_pick(&session, &selected); }
        let live = !self.picker_draft();
        let running = self.picker_running();
        let pk = self.pickers_mut();
        let matches_server = live
            && running.as_ref().is_some_and(|cur| {
                !cur.agent.is_empty()
                    && cur.agent == selected.agent
                    && !cur.model.id.is_empty()
                    && super::same_model(&cur.model, &selected.model)
            })
            && !pk.last_switched.get(&session).is_some_and(|last| !super::same_model(last, &selected.model));
        if matches_server { pk.selections.remove(&session); } else { pk.selections.insert(session.clone(), selected); }
        self.picker_changed(&session);
        true
    }

    fn choose_picker(&mut self, key: &str) {
        self.choose_picker_tx(key, &mut Tx::default());
    }

    fn choose_picker_tx(&mut self, key: &str, tx: &mut Tx) {
        let Some(kind) = self.pickers().open() else { return };
        if !self.picker_items().iter().any(|i| i.key == key) { return; }
        if kind == Kind::Project {
            if key != ADD_PROJECT_KEY { self.close_picker_with(menu::CloseReason::Picked, tx); }
            self.picker_choose_project(key, tx);
            return;
        }
        if !self.apply_selection_for(kind, key) { return; }
        tx.color_motion(rune::Spring::NONE);
        self.close_picker_with(menu::CloseReason::Picked, tx);
    }

    fn picker_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let was = self.pickers().open();
        let used = picker_keys(self, ev, tx);
        if used && self.pickers().open().is_some() {
            let open = self.pickers().open();
            if open == was || open == Some(Kind::Model) { tx.instant(); } else { pop::motion::opening(self.knobs(), tx); }
        } else if used && was.is_some() {
            tx.color_motion(rune::Spring::NONE);
        }
        used
    }

    fn cycle_picker(&mut self, kind: Kind, backwards: bool, tx: &mut Tx) {
        if kind == Kind::Agent {
            self.picker_agent_opening(tx);
        }
        let items = self.picker_items_for(kind);
        if items.is_empty() { return; }
        let cur = self.picker_current(kind);
        let at = items.iter().position(|i| i.key == cur);
        let next = items[cycle(items.len(), at, if backwards { -1 } else { 1 })].key.clone();
        self.apply_selection_for(kind, &next);
    }
}

fn group_by_provider<'a>(models: Vec<&'a Model>) -> Vec<(String, Vec<&'a Model>)> {
    let mut out: Vec<(String, Vec<&'a Model>)> = Vec::new();
    for m in models {
        match out.iter_mut().find(|(p, _)| *p == m.provider) {
            Some((_, list)) => list.push(m),
            None => out.push((m.provider.clone(), vec![m])),
        }
    }
    out
}

fn model_items(pk: &Pickers) -> Vec<Item> {
    let console = super::workspace::console_provider_group(pk);
    let note_name = |m: &Model| -> String {
        match &console {
            Some(g) if g.provider_ids.contains(&m.provider) => g.short_name(&m.group).to_owned(),
            _ => m.group.clone(),
        }
    };
    let item = |m: &Model, group: &str, heading: &str, note: bool| Item {
        key: m.key.clone(), label: m.name.clone(), group: group.to_owned(), heading: heading.to_owned(),
        note: if note { note_name(m) } else { String::new() }, free: m.free, latest: m.latest,
        workspace: None, workspace_badge: None,
    };
    let searching = !pk.search.text.trim().is_empty();
    let (favorites, recent, raw_groups) = if searching {
        let mut hits: Vec<(i64, &Model)> = pk.models.iter()
            .filter(|m| m.speed.is_none() && pk.visible(m))
            .filter_map(|m| {
                let fields = [m.name.as_str(), m.group.as_str(), m.provider.as_str(), m.id.as_str()];
                search::score(&pk.search.text, &fields).map(|score| (score, m))
            })
            .collect();
        hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| rune::text::compare_names(&a.1.name, &b.1.name)));
        (Vec::new(), Vec::new(), group_by_provider(hits.into_iter().map(|(_, m)| m).collect()))
    } else {
        let prefs = &pk.prefs;
        let find = |k: &String| pk.models.iter().find(|m| &m.key == k && m.speed.is_none() && pk.visible(m));
        let once = |keys: &[String]| keys.iter().map(|k| pk.standard_key(k)).fold(Vec::new(), |mut out: Vec<String>, k| { if !out.contains(&k) { out.push(k); } out });
        let (favorites, recent) = (once(&prefs.favorites), once(&prefs.recent));
        let recent: Vec<&Model> = recent.iter().filter(|k| !favorites.contains(k)).filter_map(find).collect();
        let favorites: Vec<&Model> = favorites.iter().filter_map(find).collect();
        let lead = |m: &Model| favorites.iter().chain(&recent).any(|x| x.key == m.key);
        let mut rest: Vec<&Model> = pk.models.iter().filter(|m| m.speed.is_none() && pk.visible(m) && !lead(m)).collect();
        rest.sort_by(|a, b| provider_rank(a).cmp(&provider_rank(b)).then_with(|| rune::text::compare_names(&a.name, &b.name)));
        (favorites, recent, group_by_provider(rest))
    };

    let split = opencode_kit::model::split_free_models(raw_groups);
    let managed = pk.console_provider_ids();
    let first_managed = split.groups.iter().position(|g| managed.contains(&g.category));

    let mut out: Vec<Item> = Vec::new();
    for m in &favorites {
        out.push(item(m, FAVORITES, opencode_i18n::t!("dialog.model.favorites"), true));
    }
    for m in &recent {
        out.push(item(m, RECENT, opencode_i18n::t!("dialog.model.recent"), true));
    }
    for (idx, group) in split.groups.iter().enumerate() {
        if !managed.contains(&group.category) {
            for m in &group.items {
                out.push(item(m, &m.provider, &m.group, false));
            }
            continue;
        }
        if Some(idx) != first_managed {
            continue;
        }
        for mg in split.groups.iter().filter(|g| managed.contains(&g.category)) {
            for m in &mg.items {
                out.push(item(m, &m.provider, &m.group, false));
            }
        }
    }
    if let Some(free) = split.free {
        let heading = opencode_i18n::t!("dialog.model.group.free");
        for m in free.items {
            out.push(item(m, FREE, heading, false));
        }
    }
    super::workspace::apply_workspace_grouping(pk, out)
}

const POPULAR: [&str; 10] = ["opencode-go", "opencode", "google-ai-plan", "openai", "anthropic", "claude-agent", "github-copilot", "google", "openrouter", "vercel"];

pub(super) fn provider_rank(m: &Model) -> (usize, String) {
    match POPULAR.iter().position(|p| *p == m.provider) {
        Some(at) => (at, String::new()),
        None => (POPULAR.len(), m.group.to_lowercase()),
    }
}

fn picker_keys<S: PickerHost>(s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if let Some(open) = s.pickers().open() {
        if open == Kind::Model && super::workspace::header_menu_key(s, ev, tx) { return true; }
        if open == Kind::Model && flyout_key(s, ev, tx) { return true; }
        let is_space = matches!(&ev.key, Key::Text(t) if t == " ") && ev.mods == Default::default();
        match nav_tx(ev, tx) {
            Some(Nav::Close) => s.close_picker_with(menu::CloseReason::Escape, tx),
            Some(Nav::Leave) if open == Kind::Model => return false,
            Some(Nav::Leave) => s.close_picker_with(menu::CloseReason::Tab, tx),
            Some(Nav::Step(step)) => {
                if s.pickers().search.is_composing() { return false; }
                let items = s.picker_items();
                if !items.is_empty() {
                    if open == Kind::Model {
                        let active = s.picker_active();
                        let at = items.iter().position(|i| Some(&i.key) == active.as_ref());
                        let key = items[cycle(items.len(), at, step)].key.clone();
                        s.flyout_event(hover::machine::Event::Highlight { id: &key, option: None }, tx);
                        s.pickers_mut().hover.navigated = true;
                        tx.scroll_into_view_in("picker-scroll", format!("option-{key}"));
                        s.pickers_mut().activate(key);
                    } else {
                        let keys: Vec<String> = items.into_iter().map(|i| i.key).collect();
                        let eff = menu::step(&mut s.pickers_mut().menu, menu::Event::Step { step, items: &keys });
                        s.apply_menu_effect(eff, tx);
                    }
                }
            }
            Some(Nav::Choose) => {
                if s.pickers().search.preedit().is_none() && let Some(key) = s.picker_active() { s.choose_picker_tx(&key, tx); }
            }
            None if is_space && open != Kind::Model => {
                if let Some(key) = s.picker_active() { s.choose_picker_tx(&key, tx); }
            }
            None if matches!(ev.key, Key::Home | Key::End) && ev.mods == Default::default() && open != Kind::Model => {
                let keys: Vec<String> = s.picker_items().into_iter().map(|i| i.key).collect();
                let eff = menu::step(&mut s.pickers_mut().menu, menu::Event::Jump { last: ev.key == Key::End, items: &keys });
                s.apply_menu_effect(eff, tx);
            }
            None if crate::keymap::Bind::Favorite.matches_tx(ev, tx) && open == Kind::Model => {
                if let Some(key) = s.picker_active() { s.toggle_favorite(&key, false); }
                s.model_list_keyed();
            }
            None if matches!(ev.key, Key::Left | Key::Right) && ev.mods == Default::default()
                && open == Kind::Model && (s.pickers().search.text.is_empty() || s.pickers().hover.navigated) => {
                let Some(key) = s.picker_active() else { return false };
                let step = match (ev.key == Key::Right, opencode_i18n::direction()) {
                    (true, opencode_i18n::Direction::Ltr) | (false, opencode_i18n::Direction::Rtl) => 1,
                    (false, opencode_i18n::Direction::Ltr) | (true, opencode_i18n::Direction::Rtl) => -1,
                };
                if step < 0 {
                    if s.step_effort(&key, step) {
                        s.model_list_keyed();
                        return true;
                    }
                    return false;
                }
                s.flyout_event(hover::machine::Event::Highlight { id: &key, option: Some(0) }, tx);
            }
            None if open == Kind::Project && crate::keymap::Bind::OpenProject.matches_tx(ev, tx) => s.picker_choose_project(ADD_PROJECT_KEY, tx),
            None => return open != Kind::Model,
        }
        return true;
    }
    let toolbar_focus = [Kind::Agent, Kind::Model, Kind::Effort, Kind::Speed].into_iter().find(|k| tx.focused() == Some(k.key()));
    if matches!(ev.key, Key::Down | Key::Up) && ev.mods == Default::default()
        && let Some(kind) = toolbar_focus {
        let entry = if ev.key == Key::Up { menu::EntryFocus::Last } else { menu::EntryFocus::First };
        s.open_picker_with(kind, menu::Gesture::Keyboard(entry), tx);
        return true;
    }
    use crate::keymap::Bind;
    if Bind::Model.matches_tx(ev, tx) { s.open_picker_with(Kind::Model, menu::Gesture::Keyboard(menu::EntryFocus::First), tx); return true; }
    let cycle = match () {
        _ if Bind::Agent.matches_tx(ev, tx) => Some((Kind::Agent, false)),
        _ if Bind::AgentBack.matches_tx(ev, tx) => Some((Kind::Agent, true)),
        _ if Bind::Variant.matches_tx(ev, tx) && s.has_effort() => Some((Kind::Effort, false)),
        _ => None,
    };
    if let Some((kind, backwards)) = cycle {
        s.cycle_picker(kind, backwards, tx);
        return true;
    }
    false
}

fn flyout_key<S: PickerHost>(s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
    use super::flyout::EffortFlyout;
    let Some(index) = s.pickers().hover.option() else { return false };
    let Some(id) = s.pickers().hover.flyout_model().map(str::to_owned) else { return false };
    let Some(model) = s.pickers().models.iter().find(|m| m.key == id) else { return false };
    let count = model.variants.len() + 2;
    let backward = if opencode_i18n::direction() == opencode_i18n::Direction::Ltr { Key::Left } else { Key::Right };
    let option = match &ev.key {
        Key::Down => Some((index + 1) % count),
        Key::Up => Some((index + count - 1) % count),
        key if *key == backward || *key == Key::Escape => None,
        Key::Enter => {
            if index == count - 1 { s.toggle_favorite(&id, false); s.model_flyout_dismissed(tx); }
            else {
                let effort = index.checked_sub(1).and_then(|i| model.variants.get(i)).cloned().unwrap_or_default();
                s.choose_effort(&id, &effort, tx);
            }
            return true;
        }
        _ => return false,
    };
    s.flyout_event(hover::machine::Event::Highlight { id: &id, option }, tx);
    true
}