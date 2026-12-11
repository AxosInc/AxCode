use std::collections::HashMap;
use std::sync::Arc;

use opencode_kernel::Slot;
use opencode_kit::client::Prompt;
use rune::{El, KeyEvent, Tx};
use serde_json::Value;

use crate::palette::Pal;
use crate::send_failed::State;
use crate::{App, Route};
use opencode_kit::model::ModelRef;

pub use session_view::pickers::*;

impl PickerHost for App {
    fn pickers(&self) -> &Pickers {
        &self.composer_ext.pickers
    }
    fn pickers_mut(&mut self) -> &mut Pickers {
        &mut self.composer_ext.pickers
    }
    fn picker_provider_mark(&self, p: &crate::palette::Pal, provider: &str) -> Option<rune::El> {
        Some(crate::widgets::provider_mark(provider, p.icon))
    }
    fn picker_scope(&self) -> String {
        match &*self.route { Route::Session { id, .. } | Route::Draft(id) => id.clone(), _ => DRAFT.into() }
    }
    fn picker_draft(&self) -> bool {
        !matches!(*self.route, Route::Session { .. })
    }
    fn picker_running(&self) -> Option<Selection> {
        let Route::Session { id, .. } = &*self.route else { return None };
        self.session(id).map(|i| Selection { model: i.model.clone(), agent: i.agent.clone(), effort: Effort::Chosen })
    }
    fn picker_reverted(&self) -> bool {
        let Route::Session { id, .. } = &*self.route else { return false };
        self.session(id).and_then(|i| i.revert.as_ref()).is_some()
    }
    fn picker_fallback_model(&self) -> Option<ModelRef> {
        self.composer_ext.pickers.fallback_model()
    }
    fn picker_subagent(&self) -> Option<(String, Selection)> {
        self.subagent_page().map(|i| (i.id.clone(), Selection { model: i.model.clone(), agent: i.agent.clone(), effort: Effort::Chosen }))
    }
    fn picker_changed(&mut self, scope: &str) {
        saved::save(self, scope);
    }
    fn picker_show_agent(&self) -> bool {
        self.settings.show_agent || self.subagent_page().is_some()
    }
    fn picker_search_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        self.shortcut(ev, tx)
    }
    fn picker_model_opening(&mut self, tx: &mut Tx) {
        crate::plugin_host::notify_picker_opening(self, Kind::Model, tx);
        let dir = match &*self.route {
            Route::Session { id, .. } => self.session(id).map(|s| s.directory.clone()).filter(|d| !d.is_empty()),
            _ => Some(self.draft_dir().to_owned()).filter(|d| !d.is_empty()),
        };
        if self.live() && self.integrations(dir.as_deref()).is_none() {
            self.sync_catalogs(dir);
        }
        let selected = self.selection().model;
        if self.live() && (self.composer_ext.pickers.models.is_empty() || (!selected.id.is_empty()
            && !self.composer_ext.pickers.models.iter().any(|m| m.id == selected.id && m.provider == selected.provider))) {
            crate::connect::picker_reads::refresh(self);
        } else {
            crate::connect::picker_reads::ensure_active(
                self,
                &[
                    crate::connect::PickerList::Providers,
                    crate::connect::PickerList::Config,
                    crate::connect::PickerList::Models,
                ],
                true,
                tx,
            );
        }
    }
    fn picker_agent_opening(&mut self, tx: &mut Tx) {
        crate::connect::picker_reads::ensure_active_agents(self, true, tx);
    }
    fn model_budget(&self, key: &str) -> Option<(String, bool)> {
        self.plugins.model_badge(key)
    }
    fn model_budget_left(&self, key: &str) -> Option<f64> {
        self.plugins.model_budget_left(key)
    }
    fn picker_workspace_header(&self) -> Option<WorkspaceHeaderInfo> {
        let group = session_view::pickers::workspace::console_provider_group(&self.composer_ext.pickers)?;
        let dir = match &*self.route {
            Route::Session { id, .. } => self.session(id).map(|s| s.directory.as_str()).filter(|d| !d.is_empty()),
            _ => Some(self.draft_dir()).filter(|d| !d.is_empty()),
        };
        let accounts = self
            .integrations(dir)
            .and_then(|list| list.iter().find(|i| i.id == CONSOLE_INTEGRATION))
            .map(|i| {
                let creds = i.accounts();
                if creds.first().is_some_and(|c| c.method == "oauth") {
                    creds
                        .into_iter()
                        .filter(|c| c.method == "oauth")
                        .map(|c| WorkspaceAccount { id: c.id.clone(), label: c.label.clone() })
                        .collect()
                } else {
                    Vec::new()
                }
            })
            .unwrap_or_default();
        Some(WorkspaceHeaderInfo {
            workspace: group.workspace.clone(),
            accounts,
            has_go: group.has_go(),
            go_usage: self.plugins.go_usage(),
        })
    }
    fn picker_activate_account(&mut self, account_id: &str, label: &str, _tx: &mut Tx) {
        self.activate_provider_account(opencode_i18n::t!("provider.connect.opencode.name"), account_id, label);
    }
    fn picker_connect_opencode(&mut self, accounts: bool, tx: &mut Tx) {
        self.close_picker(false);
        if accounts {
            self.open_connect_accounts(CONSOLE_INTEGRATION, false, tx);
        } else {
            self.open_connect(Some(CONSOLE_INTEGRATION), false, tx);
        }
    }
    fn picker_view_usage(&mut self, tx: &mut Tx) {
        self.close_picker(false);
        crate::plugin_host::run_command(self, "usage.view", tx);
    }
    fn picker_now_ms(&self) -> i64 {
        *self.now_ms
    }

    fn picker_model_actions(&self) -> Vec<ModelAction> {
        vec![ModelAction::Connect, ModelAction::Manage]
    }
    fn picker_model_action(&mut self, action: ModelAction, tx: &mut Tx) {
        if action == ModelAction::Connect {
            self.open_connect(None, false, tx);
        }
    }
    fn picker_open_unpaid(&mut self, tx: &mut Tx) -> bool {
        crate::connect::unpaid::open(self, tx);
        true
    }
    fn picker_projects(&self) -> Vec<Item> {
        self.projects.iter().map(|p| Item::new(p.id.clone(), p.name.clone()))
            .chain(std::iter::once(Item::new(ADD_PROJECT_KEY, opencode_i18n::t!("session.new.project.add"))))
            .collect()
    }
    fn picker_project_current(&self) -> String {
        self.draft_project().map_or_else(String::new, |p| p.id.clone())
    }
    fn picker_choose_project(&mut self, key: &str, tx: &mut Tx) {
        if key == ADD_PROJECT_KEY {
            self.open_project_dialog(tx);
            return;
        }
        if let Some(p) = self.projects.iter().find(|p| p.id == key).cloned() {
            self.set_draft_dir(p.directory);
            self.touch_project(&p.id);
        }
    }
    fn picker_project_lead(&self, p: &Pal, key: &str, label: &str) -> Option<El> {
        Some(crate::icons::badge(self, p, self.project(key), label))
    }
}

#[derive(Default)]
struct SentPicks(HashMap<String, (String, Arc<Selection>)>);

static SENT_PICKS: Slot<SentPicks> = Slot::new();

impl SentPicks {
    fn record(&mut self, id: &str, scope: &str, pick: Option<Arc<Selection>>) {
        match pick {
            Some(pick) => self.0.insert(id.to_owned(), (scope.to_owned(), pick)),
            None => self.0.remove(id),
        };
    }

    fn release(&mut self, id: &str) -> Option<(String, Arc<Selection>)> {
        self.0.remove(id)
    }

    fn forget(&mut self, id: &str) {
        self.0.remove(id);
    }
}

impl App {
    pub fn apply_selected(&mut self, ty: &str, data: &Value, sid: &str) -> Option<Box<Selection>> {
        if !matches!(ty, "session.agent.selected" | "session.model.selected") { return None; }
        let info = self.sessions.iter_mut().find(|s| s.id == sid)?;
        if ty == "session.agent.selected" {
            info.agent = data["agent"].as_str().unwrap_or("").to_owned();
        } else {
            let m = &data["model"];
            let s = |v: &Value| v.as_str().unwrap_or("").to_owned();
            info.model = ModelRef { id: s(&m["id"]), provider: s(&m["providerID"]), variant: s(&m["variant"]) };
        }
        Some(Box::new(Selection { model: info.model.clone(), agent: info.agent.clone(), effort: Effort::Chosen }))
    }

    pub fn selected_landed(&mut self, sid: &str, confirmed: &Selection) {
        if !confirmed.model.id.is_empty() {
            self.composer_ext.pickers.confirm_switched(sid, &confirmed.model);
        }
        let pickers = &self.composer_ext.pickers;
        let agent = pickers.effective_agent(&confirmed.agent);
        let landed = pickers.selections.get(sid).is_some_and(|held| {
            let resolved = pickers.resolve_selection(held.clone(), false);
            resolved.agent == agent && same_model(&resolved.model, &confirmed.model)
        });
        if landed {
            self.composer_ext.pickers.selections.remove(sid);
            saved::save(self, sid);
        }
    }

    pub(crate) fn note_pick(&mut self, id: &str, prompt: &Prompt) {
        let scope = self.picker_scope();
        let pick = self.composer_ext.pickers.selections.submitted(&scope, prompt.agent.as_deref(), prompt.model.as_ref());
        self.kernel.slots.get_or_default(&SENT_PICKS).record(id, &scope, pick);
        self.note_switched(&scope, prompt);
    }

    pub(crate) fn note_switched(&mut self, session: &str, prompt: &Prompt) {
        if prompt.delivery == Some(opencode_kit::model::Delivery::Queue) {
            return;
        }
        if let Some(model) = &prompt.model
            && matches!(*self.route, Route::Session { .. })
        {
            self.composer_ext.pickers.note_switched(session, model.clone());
        }
    }

    pub(crate) fn settle_picks(&mut self) -> bool {
        let waiting: Vec<String> = match self.kernel.slots.try_untracked(&SENT_PICKS) {
            Some(picks) if !picks.0.is_empty() => picks.0.keys().cloned().collect(),
            _ => return false,
        };
        let mut landed = false;
        for id in waiting {
            match self.unsent.get(&id).map(|sent| sent.state()) {
                Some(State::Accepted) => {
                    let released = self.kernel.slots.get_or_default(&SENT_PICKS).release(&id);
                    if let Some((scope, pick)) = released
                        && self.composer_ext.pickers.selections.admitted(&scope, &pick)
                    {
                        saved::save(self, &scope);
                        landed = true;
                    }
                }
                None => self.kernel.slots.get_or_default(&SENT_PICKS).forget(&id),
                Some(_) => {}
            }
        }
        landed
    }

    pub fn serve_choice(&mut self, session: &str, prompt: &opencode_kit::client::Prompt, at: f64) {
        if let Some(agent) = &prompt.agent {
            self.schedule(at, "session.agent.selected", serde_json::json!({ "sessionID": session, "agent": agent }));
        }
        if let Some(m) = &prompt.model {
            let model = serde_json::json!({ "id": m.id, "providerID": m.provider, "variant": m.variant });
            self.schedule(at, "session.model.selected", serde_json::json!({ "sessionID": session, "model": model }));
        }
    }

    pub fn draft_project(&self) -> Option<&opencode_kit::model::Project> {
        self.project_at(self.draft_dir())
    }
}

pub(crate) mod saved;
mod stories;