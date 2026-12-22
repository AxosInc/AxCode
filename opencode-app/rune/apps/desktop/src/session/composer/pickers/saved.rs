
use serde_json::{Value, json};

use crate::App;

const GLOBAL: &str = "opencode.global.dat";
const KEY: &str = "rune.model-selection";
const LIMIT: usize = 64;

pub(crate) fn restore(s: &mut App) {
    let Some(Value::Object(saved)) = crate::storage::json(GLOBAL, KEY) else { return };
    for (session, entry) in &saved {
        s.composer_ext.pickers.restore(session, entry);
    }
}

pub(crate) fn save(s: &App, scope: &str) {
    if !s.persists() {
        return;
    }
    let entry = s.composer_ext.pickers.stored(scope);
    let at = *s.now_ms;
    crate::storage::update(GLOBAL, KEY, |saved| {
        let Some(mut entry) = entry else {
            saved.remove(scope);
            return;
        };
        entry["at"] = json!(at);
        saved.insert(scope.to_owned(), entry);
        while saved.len() > LIMIT {
            let Some(oldest) = saved.iter().min_by_key(|(_, e)| e["at"].as_i64().unwrap_or(0)).map(|(k, _)| k.clone()) else { break };
            saved.remove(&oldest);
        }
    });
}

pub(crate) fn forget(s: &mut App, session: &str) {
    s.composer_ext.pickers.forget_session(session);
    save(s, session);
}