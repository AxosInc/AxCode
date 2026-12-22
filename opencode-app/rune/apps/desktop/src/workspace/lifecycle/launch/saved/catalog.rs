
use opencode_kit::model::ModelRef;
use serde_json::{Value, json};

use crate::App;

const GLOBAL: &str = "opencode.global.dat";
const KEY: &str = "rune.launch.catalog";
const VERSION: u64 = 1;
const MODELS: usize = 16;

pub(crate) fn restore(s: &mut App) {
    if !s.persists() || !crate::servers::runtime::active(s).is_sidecar() || !s.composer_ext.pickers.models.is_empty() {
        return;
    }
    let Some(saved) = crate::storage::json(GLOBAL, KEY).filter(|v| v["v"].as_u64() == Some(VERSION)) else { return };
    rune::marks::mark("state.catalog");
    let pickers = &mut s.composer_ext.pickers;
    pickers.load_providers(&saved["providers"]);
    pickers.load_config(&saved["config"]);
    crate::plugin_host::services::app_meta::update_from_config(&saved["config"]);
    pickers.load_models(&saved["models"]);
    pickers.load_agents(&saved["agents"]);
}

pub(crate) fn save(s: &App) {
    let own = crate::servers::runtime::active(s);
    let pickers = &s.composer_ext.pickers;
    if !s.persists() || !own.is_sidecar() || s.launch.saved_list.is_some() || !matches!(s.launch.phase(own.as_str()), Some(super::super::Phase::Connected)) || pickers.models.is_empty() {
        return;
    }
    let mut wanted: Vec<ModelRef> = Vec::new();
    let mut want = |m: ModelRef| {
        if !m.id.is_empty() && !wanted.iter().any(|w| w.id == m.id && w.provider == m.provider) {
            wanted.push(m);
        }
    };
    want(crate::pickers::PickerHost::selection(s).model);
    for tab in s.tabs.iter().filter(|t| !t.is_draft()) {
        if let Some(info) = s.sessions.iter().find(|x| x.id == tab.id) {
            want(info.model.clone());
        }
    }
    pickers.fallback_model().into_iter().for_each(&mut want);
    pickers.configured.iter().cloned().for_each(&mut want);
    let mut agents: Vec<&String> = pickers.agent_models.keys().collect();
    agents.sort();
    agents.into_iter().filter_map(|a| pickers.agent_models.get(a)).cloned().for_each(&mut want);
    let paid = |m: &opencode_kit::model::Model| pickers.paid.contains(&m.key);
    let models: Vec<Value> = wanted
        .iter()
        .take(MODELS)
        .filter_map(|m| pickers.models.iter().find(|x| x.id == m.id && x.provider == m.provider))
        .map(|m| {
            let mut v = json!({
                "id": m.id,
                "providerID": m.provider,
                "name": if m.latest { format!("{} (latest)", m.name) } else { m.name.clone() },
                "variants": m.variants.iter().map(|id| json!({ "id": id })).collect::<Vec<_>>(),
                "cost": [{ "input": if paid(m) && !m.free { 1.0 } else { 0.0 }, "output": if paid(m) { 1.0 } else { 0.0 } }],
            });
            if let Some(context) = pickers.limits.get(&m.key) {
                v["limit"] = json!({ "context": context });
            }
            v
        })
        .collect();
    if models.is_empty() {
        return;
    }
    let providers: Vec<Value> = pickers.provider_order.iter().map(|id| json!({ "id": id, "name": pickers.providers.get(id).unwrap_or(id) })).collect();
    let agents: Vec<Value> = pickers
        .agents
        .iter()
        .map(|id| match pickers.agent_models.get(id) {
            Some(m) => json!({ "id": id, "model": { "id": m.id, "providerID": m.provider, "variant": m.variant } }),
            None => json!({ "id": id }),
        })
        .collect();
    let config: Vec<Value> = pickers
        .configured
        .iter()
        .map(|m| json!({ "type": "document", "info": { "model": { "providerID": m.provider, "model": m.id, "variant": m.variant } } }))
        .collect();
    let value = json!({ "v": VERSION, "providers": providers, "config": config, "models": models, "agents": agents });
    crate::storage::set_json(GLOBAL, KEY, &value);
}