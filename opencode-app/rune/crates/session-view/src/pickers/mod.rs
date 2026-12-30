
pub mod choices;
pub mod dialog;
pub mod drawer;
pub mod effort;
pub mod flyout;
pub mod go_meter;
mod host;
pub mod hover;
pub mod manage;
pub use opencode_ui::provider_mark as mark;
pub mod menu;
pub mod prefs;
pub mod speed;
pub use opencode_search::model_search as search;
pub mod view;
pub mod workspace;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub use opencode_kit::model::{AttachmentInput, Model};
use opencode_kit::model::ModelRef;
use rune::TextEdit;
use serde_json::Value;

use crate::popover::Highlight;

pub use choices::{Choice, DRAFT};
pub use effort::Effort;
pub use flyout::EffortFlyout;
pub use go_meter::{GoMeterStatus, GoRow, GoUsage, GoWindow, GoWindowKind};
pub use host::PickerHost;
pub use hover::ModelHover;
pub use prefs::ModelPrefs;
pub use workspace::{CONSOLE_INTEGRATION, WorkspaceAccount, WorkspaceHeaderInfo, WorkspaceRole};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Agent, Model, Effort, Speed, Project }

pub const ADD_PROJECT_KEY: &str = "+add";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelAction {
    Connect,
    Manage,
}

impl ModelAction {
    pub fn label(self) -> &'static str {
        match self { Self::Connect => opencode_i18n::t!("command.provider.connect"), Self::Manage => opencode_i18n::t!("dialog.model.manage") }
    }
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self { Self::Agent => "agent", Self::Model => "model", Self::Effort => "effort", Self::Speed => "speed", Self::Project => "project" }
    }

    pub fn choose_label(self) -> &'static str {
        match self {
            Self::Agent => opencode_i18n::t!("ui.promptInput.chooseAgent"),
            Self::Model => opencode_i18n::t!("ui.promptInput.chooseModel"),
            Self::Effort => opencode_i18n::t!("ui.promptInput.chooseVariant"),
            Self::Speed => opencode_i18n::t!("ui.promptInput.chooseSpeed"),
            Self::Project => opencode_i18n::t!("session.new.project.trigger.tooltip"),
        }
    }
}

pub fn normalized_variant(variant: &str) -> &str {
    if variant == "default" { "" } else { variant }
}

pub fn same_model(a: &ModelRef, b: &ModelRef) -> bool {
    a.id == b.id && a.provider == b.provider && normalized_variant(&a.variant) == normalized_variant(&b.variant)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Selection { pub model: ModelRef, pub agent: String, pub effort: Effort }

#[derive(Default)]
pub struct Selections(HashMap<String, Arc<Selection>>);

impl Selections {
    pub fn insert(&mut self, scope: String, pick: Selection) {
        self.0.insert(scope, Arc::new(pick));
    }

    pub fn get(&self, scope: &str) -> Option<&Selection> {
        self.0.get(scope).map(Arc::as_ref)
    }

    pub fn remove(&mut self, scope: &str) {
        self.0.remove(scope);
    }

    pub fn submitted(&self, scope: &str, agent: Option<&str>, model: Option<&ModelRef>) -> Option<Arc<Selection>> {
        let pick = self.0.get(scope)?;
        let holds = |m: &ModelRef| {
            m.id == pick.model.id
                && m.provider == pick.model.provider
                && (pick.effort == Effort::Inherited || normalized_variant(&m.variant) == normalized_variant(&pick.model.variant))
        };
        ((agent.is_some() || model.is_some())
            && agent.is_none_or(|a| a == pick.agent)
            && model.is_none_or(holds))
            .then(|| Arc::clone(pick))
    }

    pub fn admitted(&mut self, scope: &str, edit: &Arc<Selection>) -> bool {
        if !self.0.get(scope).is_some_and(|held| Arc::ptr_eq(held, edit)) {
            return false;
        }
        self.0.remove(scope);
        true
    }
}

#[derive(Clone, Default)]
pub struct Item {
    pub key: String,
    pub label: String,
    pub group: String,
    pub heading: String,
    pub note: String,
    pub free: bool,
    pub latest: bool,
    pub workspace: Option<WorkspaceRole>,
    pub workspace_badge: Option<String>,
}

impl Item {
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Item {
        Item { key: key.into(), label: label.into(), ..Item::default() }
    }
}

pub const FAVORITES: &str = "Favorites";
pub const RECENT: &str = "Recent";
pub const FREE: &str = "Free";

#[derive(Default)]
pub struct Pickers {
    pub models: Vec<Model>,
    pub providers: HashMap<String, String>,
    pub provider_order: Vec<String>,
    pub provider_integrations: HashMap<String, String>,
    pub header_menu: workspace::HeaderMenu,
    pub configured: Option<ModelRef>,
    pub limits: HashMap<String, u64>,
    pub input_costs: HashMap<String, f64>,
    pub paid: HashSet<String>,
    pub agents: Vec<String>,
    pub agent_models: HashMap<String, ModelRef>,
    pub menu: menu::State,
    pub search: TextEdit,
    pub(crate) active: Highlight,
    pub selections: Selections,
    pub(crate) last_switched: HashMap<String, ModelRef>,
    pub(crate) choices: HashMap<String, HashMap<String, Choice>>,

    pub(crate) staged: HashMap<String, String>,
    pub hover: hover::Hover,
    pub prefs: ModelPrefs,
    pub manage: Option<manage::Manage>,
    manage_scratch: TextEdit,
    pub composer_hovered: bool,
}

fn wall_ms() -> i64 {
    #[allow(clippy::disallowed_methods)]
    rune::time::SystemTime::now().duration_since(rune::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

impl Pickers {
    pub fn swap_server_catalog(&mut self, other: &mut Self) {
        use std::mem::swap;
        swap(&mut self.models, &mut other.models);
        swap(&mut self.providers, &mut other.providers);
        swap(&mut self.provider_order, &mut other.provider_order);
        swap(&mut self.provider_integrations, &mut other.provider_integrations);
        swap(&mut self.configured, &mut other.configured);
        swap(&mut self.limits, &mut other.limits);
        swap(&mut self.input_costs, &mut other.input_costs);
        swap(&mut self.paid, &mut other.paid);
        swap(&mut self.agents, &mut other.agents);
        swap(&mut self.agent_models, &mut other.agent_models);
    }

    pub fn note_switched(&mut self, session: &str, model: ModelRef) {
        self.last_switched.insert(session.to_owned(), model);
    }

    pub fn confirm_switched(&mut self, session: &str, model: &ModelRef) {
        if self.last_switched.get(session).is_some_and(|last| same_model(last, model)) {
            self.last_switched.remove(session);
        }
    }

    pub fn resolve_selection(&self, mut pick: Selection, draft: bool) -> Selection {
        if pick.effort == Effort::Inherited {
            pick.model.variant = self.inherited_effort(&pick.agent, &pick.model.key(), draft);
        }
        pick
    }

    pub fn effective_agent<'a>(&'a self, agent: &'a str) -> &'a str {
        if !agent.is_empty() {
            return agent;
        }
        if self.agents.iter().any(|a| a == "build") {
            return "build";
        }
        self.agents.first().map_or("build", String::as_str)
    }

    pub(crate) fn manage_search_mut(&mut self) -> &mut TextEdit {
        match &mut self.manage {
            Some(m) => &mut m.search,
            None => &mut self.manage_scratch,
        }
    }

    pub fn open(&self) -> Option<Kind> {
        self.menu.kind()
    }

    pub fn load(&mut self, fixture: &Value) {
        self.models = fixture["models"].as_array().into_iter().flatten().map(|v| {
            let s = |key: &str| v[key].as_str().unwrap_or("").to_owned();
            Model { key: format!("{}:{}", s("provider"), s("id")), id: s("id"), provider: s("provider"),
                group: s("group"), name: s("name"), variants: v["variants"].as_array().into_iter().flatten()
                    .filter_map(Value::as_str).map(str::to_owned).collect(), hidden: false, free: v["free"].as_bool().unwrap_or(false), latest: false,
                inputs: inputs(v), tools: v["capabilities"]["tools"].as_bool().unwrap_or(false), speed: speed::parse(&v["speed"]) }
        }).collect();
        speed::settle(&mut self.models);
        self.load_limits(&fixture["models"]);
        self.load_providers(&fixture["providers"]);
        self.agents = fixture["agents"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    }

    pub fn load_providers(&mut self, providers: &Value) {
        self.provider_order = providers.as_array().into_iter().flatten().filter_map(|p| p["id"].as_str()).map(str::to_owned).collect();
        self.providers = providers.as_array().into_iter().flatten().filter_map(|p| {
            let (id, name) = (p["id"].as_str()?, p["name"].as_str()?);
            (!name.is_empty() && name != id).then(|| (id.to_owned(), name.to_owned()))
        }).collect();
        self.provider_integrations = providers.as_array().into_iter().flatten().filter_map(|p| {
            let (id, integration) = (p["id"].as_str()?, p["integrationID"].as_str()?);
            (!integration.is_empty()).then(|| (id.to_owned(), integration.to_owned()))
        }).collect();
        if self.providers.is_empty() {
            return;
        }
        for m in &mut self.models {
            m.group = self.providers.get(&m.provider).cloned().unwrap_or_else(|| m.provider.clone());
        }
    }

    pub(crate) fn console_provider_ids(&self) -> HashSet<String> {
        let mut by_id: HashMap<&str, &str> = HashMap::new();
        for m in self.models.iter().filter(|m| m.speed.is_none()) {
            by_id.entry(m.provider.as_str()).or_insert(m.group.as_str());
        }
        let Some(root_name) = by_id.get("opencode").copied() else {
            return HashSet::new();
        };
        if self.provider_integrations.get("opencode").map(String::as_str) != Some("opencode") {
            return HashSet::new();
        }
        let Some(workspace) = root_name.strip_suffix(" / OpenCode").map(str::trim).filter(|w| !w.is_empty()) else {
            return HashSet::new();
        };
        let prefix = format!("{workspace} / ");
        by_id
            .into_iter()
            .filter(|(id, name)| {
                self.provider_integrations.get(*id).map(String::as_str) == Some("opencode")
                    && name.starts_with(&prefix)
            })
            .map(|(id, _)| id.to_owned())
            .collect()
    }

    pub fn load_live(&mut self, models: &Value, agents: &Value) {
        self.load_models(models);
        self.load_agents(agents);
    }

    pub fn load_models(&mut self, models: &Value) {
        let now = wall_ms();
        let s = |v: &Value, key: &str| v[key].as_str().unwrap_or("").to_owned();
        let listed: Vec<&Value> = models.as_array().into_iter().flatten()
            .filter(|v| v["enabled"].as_bool().unwrap_or(true) && v["status"].as_str() != Some("deprecated")).collect();
        let shown = shown_models(&listed, now);
        let names = self.providers.clone();
        self.models = listed.iter().map(|v| {
            let (id, provider) = (s(v, "id"), s(v, "providerID"));
            let key = format!("{provider}:{id}");
            let name = s(v, "name");
            Model { speed: speed::parse(&v["experimental"]["speed"]), hidden: !shown.contains(&key), free: is_free(v), latest: name.contains("(latest)"), inputs: inputs(v), tools: v["capabilities"]["tools"].as_bool().unwrap_or(false),
                key, id, group: names.get(&provider).cloned().unwrap_or_else(|| provider.clone()), provider, name: name.replace("(latest)", "").trim().to_owned(),
                variants: v["variants"].as_array().into_iter().flatten().filter_map(|x| x["id"].as_str().or(x.as_str())).map(str::to_owned).collect() }
        }).collect();
        speed::settle(&mut self.models);
        self.load_limits(models);
    }

    pub fn load_agents(&mut self, agents: &Value) {
        let s = |v: &Value, key: &str| v[key].as_str().unwrap_or("").to_owned();
        let agents: Vec<&Value> = agents.as_array().into_iter().flatten()
            .filter(|a| a["mode"].as_str() != Some("subagent") && !a["hidden"].as_bool().unwrap_or(false)).collect();
        self.agents = agents.iter().filter_map(|a| a["id"].as_str()).map(str::to_owned).collect();
        self.agent_models = agents.iter().filter_map(|a| {
            let m = &a["model"];
            let model = ModelRef { id: s(m, "id"), provider: s(m, "providerID"), variant: s(m, "variant") };
            (!model.id.is_empty()).then(|| (s(a, "id"), model))
        }).collect();
    }

    pub fn load_config(&mut self, config: &Value) {
        let list = config.as_array().or_else(|| config["data"].as_array());
        let last = list.into_iter().flatten().rfind(|e| e["type"] == "document" && !e["info"]["model"].is_null());
        self.configured = last.map(|e| &e["info"]["model"]).and_then(|m| match m.as_str() {
            Some(s) => s.split_once('/').map(|(provider, id)| ModelRef { id: id.to_owned(), provider: provider.to_owned(), variant: String::new() }),
            None => Some(ModelRef {
                id: m["model"].as_str().unwrap_or("").to_owned(),
                provider: m["providerID"].as_str().unwrap_or("").to_owned(),
                variant: m["variant"].as_str().unwrap_or("").to_owned(),
            }),
        });
    }

    pub fn has_paid_provider(&self) -> bool {
        let connected = |id: &str| self.provider_order.is_empty() || self.provider_order.iter().any(|p| p == id);
        self.provider_order.iter().any(|id| id != "opencode")
            || self.models.iter().any(|m| connected(&m.provider) && (m.provider != "opencode" || !m.free))
    }

    pub fn fallback_model(&self) -> Option<ModelRef> {
        let connected = |provider: &str| self.provider_order.is_empty() || self.provider_order.iter().any(|p| p == provider);
        let find = |provider: &str, id: &str| self.models.iter().find(|m| m.provider == provider && m.id == id && connected(provider));
        let pick = |m: &Model| ModelRef { id: m.id.clone(), provider: m.provider.clone(), variant: String::new() };
        let configured = self.configured.clone().filter(|c| find(&c.provider, &c.id).is_some());
        configured
            .or_else(|| self.prefs.recent.iter().find_map(|k| k.split_once(':').and_then(|(p, id)| find(p, id))).map(pick))
            .or_else(|| match self.provider_order.is_empty() {
                true => self.models.first().map(pick),
                false => self.provider_order.iter().find_map(|p| self.models.iter().find(|m| m.provider == *p)).map(pick),
            })
    }

    pub fn load_limits(&mut self, models: &Value) {
        for m in models.as_array().into_iter().flatten() {
            let provider = m["providerID"].as_str().or(m["provider"].as_str()).unwrap_or("");
            if let (Some(id), Some(n)) = (m["id"].as_str(), m["limit"]["context"].as_u64()) {
                self.limits.insert(format!("{provider}:{id}"), n);
            }
            let costs = m["cost"].as_array().cloned().unwrap_or_else(|| vec![m["cost"].clone()]);
            if let (Some(id), Some(input)) = (m["id"].as_str(), costs.iter().find(|c| c.get("tier").is_none()).or(costs.first()).and_then(|c| c["input"].as_f64())) {
                self.input_costs.insert(format!("{provider}:{id}"), input);
            }
            let paid = costs.iter().any(|c| [&c["input"], &c["output"], &c["cache"]["read"], &c["cache"]["write"]].iter().any(|v| v.as_f64().is_some_and(|x| x > 0.0)));
            if let (Some(id), true) = (m["id"].as_str(), paid) {
                self.paid.insert(format!("{provider}:{id}"));
            }
        }
    }

    pub fn activate(&mut self, key: String) {
        self.active.set(key);
    }

    pub fn point(&mut self, key: String) {
        self.active.step(crate::popover::HighlightEvent::Pointer(key));
    }

    pub fn query_changed(&mut self) {
        self.active.step(crate::popover::HighlightEvent::QueryChanged);
    }

    pub fn stage_effort(&mut self, key: &str, effort: &str) {
        self.staged.insert(key.to_owned(), effort.to_owned());
    }

    pub fn visible(&self, m: &Model) -> bool {
        self.prefs.visibility(&m.key).unwrap_or(!m.hidden)
    }

    pub fn attachment_input(&self, m: &ModelRef) -> AttachmentInput {
        let has = |kind: &str| self.models.iter().any(|x| x.id == m.id && x.provider == m.provider && x.inputs.iter().any(|i| i == kind));
        AttachmentInput { image: has("image"), pdf: has("pdf") }
    }

    pub fn model_name(&self, m: &ModelRef) -> String {
        self.models.iter().find(|x| x.id == m.id && x.provider == m.provider).map_or_else(|| m.display(), |x| x.name.clone())
    }

    pub fn provider_label(&self, m: &ModelRef) -> Option<String> {
        if m.provider.is_empty() || m.provider == "opencode" {
            return None;
        }
        Some(self.providers.get(&m.provider).cloned().unwrap_or_else(|| m.provider.clone()))
    }
}

fn inputs(m: &Value) -> Vec<String> {
    let input = &m["capabilities"]["input"];
    let has = |kind: &str| input.as_array().map_or_else(|| input[kind].as_bool().unwrap_or(false), |list| list.iter().any(|v| v == kind));
    ["text", "image", "pdf", "audio", "video"].into_iter().filter(|k| has(k)).map(str::to_owned).collect()
}

fn is_free(m: &Value) -> bool {
    m["providerID"] == "opencode" && m["cost"].as_array().and_then(|c| c.iter().find(|c| c.get("tier").is_none()).or(c.first())).is_none_or(|c| c["input"].as_f64() == Some(0.0))
}

fn shown_models(models: &[&Value], now_ms: i64) -> HashSet<String> {
    const SIX_MONTHS: f64 = 6.0 * 30.436875 * 24.0 * 3600.0 * 1000.0;
    let key = |m: &Value| format!("{}:{}", m["providerID"].as_str().unwrap_or(""), m["id"].as_str().unwrap_or(""));
    let free = |m: &Value| is_free(m);
    let mut out = HashSet::new();
    let mut newest: HashMap<String, (i64, String)> = HashMap::new();
    for m in models {
        let Some(released) = m["time"]["released"].as_f64().filter(|r| *r != 0.0) else { out.insert(key(m)); continue };
        if free(m) { out.insert(key(m)); }
        if (now_ms as f64 - released).abs() >= SIX_MONTHS { continue; }
        let family = format!("{}/{}/{}", m["providerID"].as_str().unwrap_or(""), m["family"].as_str().unwrap_or(""), free(m));
        if newest.get(&family).is_none_or(|(t, _)| released as i64 > *t) {
            newest.insert(family, (released as i64, key(m)));
        }
    }
    out.extend(newest.into_values().map(|(_, k)| k));
    out
}