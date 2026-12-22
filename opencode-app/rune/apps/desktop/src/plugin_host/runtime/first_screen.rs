
use opencode_kit::servers::ServerKey;
use opencode_storage::Lookup;

use crate::App;
use crate::panels::SessionPane;
use crate::route::Route;

use super::sources;

pub fn plugins(app: &App, record: impl Fn(&str) -> Option<opencode_plugin_runtime::dormant::Record>) -> Vec<&'static str> {
    let has = |id: &str, kinds: &[&str]| sources::contributions(id).iter().any(|k| kinds.contains(k));
    let mut out: Vec<&'static str> = sources::builtin_ids().filter(|id| has(id, &["ServerSource"]) && crate::plugin_host::server_sources::remembers(id)).collect();
    if debug_bar_shown() {
        out.push("debug");
    }
    if let Some(open) = &app.plugins.dialog
        && let Some(id) = sources::builtin_ids().find(|id| *id == &*open.plugin)
    {
        out.push(id);
    }
    let Route::Session { id: session, .. } = &*app.route else { return out };
    let saved = app.launch.cold_transcript.as_ref().map(|cold| crate::storage::boot_preview(ServerKey::sidecar().as_str(), &cold.id).map(|(_, bytes)| bytes));
    let draws_block = |id: &str| match (&saved, sources::code_languages(id)) {
        (None, _) => false,
        (Some(Some(bytes)), Some(languages)) => languages.iter().any(|language| fenced(bytes, language)),
        (Some(_), _) => true,
    };
    out.extend(sources::builtin_ids().filter(|id| (*id != "debug" && *id != "browser" && has(id, &["Slot"])) || (has(id, &["CodeBlock"]) && draws_block(id))));
    let side_state = app.kernel.slots.get(&crate::panels::SIDE);
    let side = side_state.sessions.get(app.panel_root(session));
    let side_open = if app.settings.shared_side_panel {
        side_state.shared_open.unwrap_or(false)
    } else {
        side.is_some_and(|st| st.visibility.open())
    };
    let with_tabs: Vec<&str> = side
        .map(|side| {
            let tabs = &side.tab_state.tabs;
            let shown = |key: &String| match tabs.panes.get(key).copied().unwrap_or(SessionPane::Side) {
                SessionPane::Bottom => side.bottom_open,
                _ => side_open,
            };
            tabs.all.iter().filter(|k| shown(k)).filter_map(|k| crate::panels::tabs::split_panel_key(k).map(|(plugin, _)| plugin)).collect()
        })
        .unwrap_or_default();
    let files = with_tabs.contains(&"file");
    let has_side_tab = side.is_some_and(|side| {
        side.tab_state.tabs.all.iter().any(|k| side.tab_state.tabs.panes.get(k).copied().unwrap_or(SessionPane::Side) != SessionPane::Bottom)
    });
    let empty_side = side_open && !has_side_tab;
    if !with_tabs.is_empty() || empty_side {
        let launcher = |id: &str| (has(id, &["Panel", "MenuItem"]) || id == "browser") && record(id).is_none_or(|record| super::dormant::launcher_needs(&record));
        out.extend(sources::builtin_ids().filter(|id| with_tabs.contains(id) || (files && has(id, &["FileViewer"])) || (empty_side && launcher(id))));
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn fenced(saved: &[u8], language: &str) -> bool {
    let language = language.as_bytes();
    let mut at = 0;
    while let Some(found) = saved[at..].windows(3).position(|w| w == b"```" || w == b"~~~") {
        let fence = saved[at + found];
        let mut rest = &saved[at + found..];
        let run = rest.iter().take_while(|b| **b == fence).count();
        rest = &rest[run..];
        let pad = rest.iter().take_while(|b| **b == b' ' || **b == b'\t').count();
        rest = &rest[pad..];
        let named = rest.len() >= language.len() && rest[..language.len()].eq_ignore_ascii_case(language);
        if named && rest.get(language.len()).is_none_or(|b| !(b.is_ascii_alphanumeric() || b"-_+#.".contains(b))) {
            return true;
        }
        at += found + run;
    }
    false
}

pub(super) fn debug_bar_shown() -> bool {
    let ns = opencode_storage::plugin_namespace("debug");
    let value = match crate::storage::plugin_value(&ns, "bar") {
        Lookup::Pending => crate::storage::boot_packet().map_or(Lookup::Pending, |boot| boot.plugin_value(&ns, "bar")),
        ready => ready,
    };
    match value {
        Lookup::Pending => true,
        Lookup::Ready(v) => v.and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok()).and_then(|v| v.get("visible")?.as_bool()).unwrap_or(false),
    }
}