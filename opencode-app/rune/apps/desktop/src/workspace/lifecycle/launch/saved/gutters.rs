
use serde_json::{Value, json};

use crate::App;

const GLOBAL: &str = "opencode.global.dat";
const KEY: &str = "rune.launch.gutters";
const MOST: usize = 32;

pub(crate) fn restore(s: &App) {
    if !s.persists() {
        return;
    }
    let Some(saved) = crate::storage::json(GLOBAL, KEY) else { return };
    let keys = saved.as_array().into_iter().flatten().filter_map(Value::as_str).take(MOST).map(str::to_owned);
    session_view::scroller::expect_overflow(keys);
}

pub(crate) fn save(s: &App) {
    if !s.persists() {
        return;
    }
    let keys: Vec<String> = session_view::scroller::overflowing_keys().into_iter().filter(|key| !key.contains("ses_")).take(MOST).collect();
    crate::storage::set_json(GLOBAL, KEY, &json!(keys));
}