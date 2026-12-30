use opencode_kit::model::Message;

use crate::{App, Route};

pub(crate) fn open_scene(s: &mut App) {
    let id = s.fixture_run.fixture["open"].as_str().map(str::to_owned).or_else(|| s.sessions.first().map(|x| x.id.clone()));
    if let Some(id) = id {
        *s.route = Route::here(id.clone());
    }
}

pub(crate) fn busy_scene(s: &mut App) {
    open_scene(s);
    s.finish_stream();
    if let Route::Session { id, .. } = (*s.route).clone() {
        if let Some(Message::Assistant(a)) = s.transcripts.get_mut(&id).and_then(|t| t.messages.last_mut()) {
            a.completed = None;
        }
        s.running.insert(id);
    }
}

pub(crate) fn side_tabs(s: &mut App) {
    s.settings.tab_layout = crate::layout_state::TabLayout::Vertical;
    *s.layout = crate::layout_state::Shell::at_rest(s.settings.tab_layout);
}

pub(crate) type Scene = (&'static str, fn(&mut App));

const ORDER: &[&str] = &[
    "home",
    "no-server",
    "session",
    "streaming",
    "busy",
    "busy-deliver",
    "queue",
    "queue-3",
    "queue-5",
    "queue-25",
    "queue-50",
    "queue-question",
    "queue-question-3",
    "queue-question-morph",
    "draft",
    "settings",
    "settings-sidebar-closed",
    "question",
    "question-composer",
    "question-morph",
    "question-long",
    "sidebar-closed",
    "layout-side-tabs",
    "tab-overflow",
    "status",
    "tab-badges",
    "demo",
    "subagent-pane",
    "context-limit-menu",
    "plan-card",
    "context-panel",
    "compaction-divider",
];

pub(crate) fn all() -> Vec<Scene> {
    crate::stories::ordered(rune_register::collect(&SCENE_LIST), ORDER, |s| s.0)
}

rune_register::slice!(pub(crate) SCENE_LIST: Scene);

rune_register::register!(SCENE_LIST: Scene = [
    ("home", |_| {}),
    ("session", |s| {
        open_scene(s);
        s.finish_stream();
    }),
    ("streaming", |s| {
        open_scene(s);
        if let Some(id) = s.fixture_run.fixture["open"].as_str().map(str::to_owned) {
            s.start_stream_if_due(&id);
        }
    }),
    ("busy", busy_scene),
    ("busy-subagents", |s| {
        busy_scene(s);
        let parent = crate::stories::sid(s);
        let dir = (*s.default_dir).clone();
        for (k, title) in [(1, "Audit timeline motion"), (2, "Check scroll anchoring")] {
            let id = format!("ses_busy_sub_{k}");
            s.sessions.push(opencode_kit::model::SessionInfo {
                id: id.clone(),
                title: title.into(),
                directory: dir.clone(),
                parent: Some(parent.clone()),
                updated: *s.now_ms - (k as i64) * 1000,
                ..Default::default()
            });
            s.running.insert(id);
        }
    }),
    ("waiting-subagents", |s| {
        open_scene(s);
        s.finish_stream();
        let parent = crate::stories::sid(s);
        let dir = (*s.default_dir).clone();
        for (k, title) in [(1, "Audit timeline motion"), (2, "Check scroll anchoring")] {
            let id = format!("ses_waiting_sub_{k}");
            s.sessions.push(opencode_kit::model::SessionInfo { id: id.clone(), title: title.into(), directory: dir.clone(), parent: Some(parent.clone()), updated: *s.now_ms - (k as i64) * 1000, ..Default::default() });
            s.running.insert(id);
        }
    }),
    ("busy-deliver", |s| {
        busy_scene(s);
        let Route::Session { id, .. } = (*s.route).clone() else { return };
        let next = |kind: &str| serde_json::json!({ "sessionID": id, "next": kind });
        *s.fixture_run.playback = [(5.6, "session.inbox.delivered".into(), next("steer")), (6.6, "session.inbox.delivered".into(), next("queue")), (7.6, "session.inbox.delivered".into(), next("queue"))].into();
    }),
    ("draft", |s| {
        s.open_draft_tab();
    }),
    ("settings", |s| {
        open_scene(s);
        s.finish_stream();
        s.open_settings();
    }),
    ("sidebar-closed", |s| {
        open_scene(s);
        s.finish_stream();
        side_tabs(s);
        *s.sidebar_open = false;
    }),
    ("layout-side-tabs", |s| {
        open_scene(s);
        s.finish_stream();
        side_tabs(s);
    }),
    ("sidebar-consolidated-list", |s| {
        open_scene(s);
        s.finish_stream();
        s.settings.sidebar_organize = crate::settings::Organize::Consolidated;
        s.settings.navigation = crate::settings::Navigation::List;
        *s.layout = crate::layout_state::Shell::at_rest(s.settings.effective_tab_layout());
    }),
    ("sidebar-consolidated-list-grouped", |s| {
        open_scene(s);
        s.finish_stream();
        s.settings.sidebar_organize = crate::settings::Organize::Consolidated;
        s.settings.navigation = crate::settings::Navigation::List;
        *s.layout = crate::layout_state::Shell::at_rest(s.settings.effective_tab_layout());
        crate::view::sidebar::recent_view::update(s, |v| {
            v.group_by = crate::view::sidebar::recent_view::GroupBy::Status;
            v.metadata = true;
        });
    }),
    ("home-consolidated", |s| {
        s.settings.sidebar_organize = crate::settings::Organize::Consolidated;
        s.settings.navigation = crate::settings::Navigation::Tabs;
        s.settings.tab_layout = crate::layout_state::TabLayout::Vertical;
        *s.layout = crate::layout_state::Shell::at_rest(s.settings.effective_tab_layout());
        *s.route = crate::Route::Home;
    }),
    ("sidebar-list", |s| {
        open_scene(s);
        s.finish_stream();
        side_tabs(s);
        s.settings.sidebar_organize = crate::settings::Organize::List;
    }),
    ("sidebar-customized", |s| {
        open_scene(s);
        s.finish_stream();
        side_tabs(s);
        s.settings.sidebar_organize = crate::settings::Organize::Customize;
    }),
    ("sidebar-customized-list", |s| {
        open_scene(s);
        s.finish_stream();
        side_tabs(s);
        s.settings.sidebar_organize = crate::settings::Organize::Customize;
        let c = &mut s.project_state.customize;
        c.grouping = crate::view::sidebar::grouping::Grouping::None;
        c.ordering = crate::view::sidebar::grouping::Ordering::Updated;
        c.show.subagents = true;
    }),
    ("sidebar-recent", |s| {
        open_scene(s);
        s.finish_stream();
        side_tabs(s);
        s.settings.sidebar_organize = crate::settings::Organize::Recent;
        let server = crate::servers::runtime::active(s).as_str().to_owned();
        let ids: Vec<String> = s.sessions.iter().filter(|i| i.parent.is_none()).skip(2).take(2).map(|i| i.id.clone()).collect();
        for id in ids {
            s.project_state.recent.pin(crate::view::sidebar::state::key(&server, &id));
        }
    }),
    ("tab-overflow", |s| {
        open_scene(s);
        s.finish_stream();
        let dir = (*s.default_dir).clone();
        for n in 1..=24 {
            s.tabs.push(crate::tabs::Tab::session(format!("ses_overflow_{n:02}"), format!("Overflow tab {n}"), dir.clone()));
        }
    }),
    ("status", |s| {
        open_scene(s);
        s.finish_stream();
        for e in s.fixture_run.fixture["status_events"].as_array().cloned().unwrap_or_default() {
            s.fixture_run.playback.push_back((e["t"].as_f64().unwrap_or(0.0), e["type"].as_str().unwrap_or("").into(), e["data"].clone()));
        }
    }),
    ("compaction-divider", |s| {
        open_scene(s);
        s.finish_stream();
        if let Route::Session { id, .. } = (*s.route).clone() {
            if let Some(t) = s.transcripts.get_mut(&id) {
                let c = opencode_kit::model::Compaction {
                    id: "msg_goldencompaction1".into(),
                    status: opencode_kit::model::CompactionStatus::Completed,
                    manual: false,
                    summary: "## Goal\nKeep the session history useful after a long run.\n\n## Done\n- Read the timeline and composer.\n- Wrote the tests for reconnect recovery.\n\n## Next\n- Verify the build and report.".into(),
                    tokens: Some(opencode_kit::model::Tokens { input: 12_400, output: 1_100, cache_read: 8_000, cache_write: 0, reasoning: 90 }),
                    native: false,
                    error: None,
                    created: *s.now_ms - 4000,
                };
                t.messages.push(Message::Compaction(c));
                t.messages.push(Message::User { id: "msg_goldencompaction2".into(), text: "Continue from where the summary left off.".into() });
            }
            if let Some(info) = s.sessions.iter_mut().find(|i| i.id == id) {
                info.title = "Long session compaction".into();
            }
        }
    }),
    ("context-panel", |s| {
        open_scene(s);
        s.finish_stream();
        let id = crate::stories::sid(s);
        s.open_side_tab_for_session(&id, "context:main", Some(crate::panels::SessionPane::Side), false, false);
    }),
    ("subagent-pane", |s| {
        open_scene(s);
        s.finish_stream();
        s.settings.subagent_sidebar = crate::settings::SubagentSidebar::Pane;
        let parent = crate::stories::sid(s);
        s.sessions.retain(|i| i.parent.as_deref() != Some(parent.as_str()));
        let dir = (*s.default_dir).clone();
        let rows: [(&str, &str, &str); 3] = [
            ("ses_sub_1", "Compare plan card styles", "reviewer"),
            ("ses_sub_2", "Map sidecar route surface", "general"),
            ("ses_sub_3", "Audit composer mode switch", "explore"),
        ];
        for (k, (id, title, agent)) in rows.into_iter().enumerate() {
            s.sessions.push(opencode_kit::model::SessionInfo {
                id: id.to_owned(),
                title: title.to_owned(),
                agent: agent.to_owned(),
                directory: dir.clone(),
                parent: Some(parent.clone()),
                updated: *s.now_ms - (k as i64 + 1) * 1000,
                created: *s.now_ms - 60_000,
                ..Default::default()
            });
        }
    }),
    ("context-limit-menu", |s| {
        open_scene(s);
        s.finish_stream();
        s.settings.subagent_sidebar = crate::settings::SubagentSidebar::Pane;
        let parent = crate::stories::sid(s);
        s.sessions.retain(|i| i.parent.as_deref() != Some(parent.as_str()));
        let dir = (*s.default_dir).clone();
        if let Some(info) = s.sessions.iter_mut().find(|i| i.id == parent) {
            info.title = "Dark mode toggle for settings".into();
            info.cost = 0.05;
        }
        let rows: [(&str, &str, &str); 3] = [
            ("ses_sub_1", "Compare plan card styles", "reviewer"),
            ("ses_sub_2", "Map sidecar route surface", "general"),
            ("ses_sub_3", "Audit composer mode switch", "explore"),
        ];
        for (k, (id, title, agent)) in rows.into_iter().enumerate() {
            s.sessions.push(opencode_kit::model::SessionInfo {
                id: id.to_owned(),
                title: title.to_owned(),
                agent: agent.to_owned(),
                directory: dir.clone(),
                parent: Some(parent.clone()),
                updated: *s.now_ms - (k as i64 + 1) * 1000,
                created: *s.now_ms - 60_000,
                ..Default::default()
            });
        }
        if let Some(t) = s.transcripts.get_mut(&parent) {
            let reply = opencode_kit::model::Assistant {
                id: "msg_goldenplan1".into(),
                completed: Some(*s.now_ms),
                created: *s.now_ms - 50_000,
                parts: vec![opencode_kit::model::Part::Text {
                    text: "I mapped the change into five ordered steps. Nothing is edited until you approve the plan.".into(),
                }],
                tokens: Some(opencode_kit::model::Tokens { input: 100, output: 100, reasoning: 100, cache_read: 81_000, cache_write: 500 }),
                ..Default::default()
            };
            t.messages.clear();
            t.messages.push(opencode_kit::model::Message::User {
                id: "msg_goldenplan0".into(),
                text: "Add a dark mode toggle to the settings page, and keep the plan read-only until I approve it.".into(),
            });
            t.messages.push(opencode_kit::model::Message::Assistant(reply));
        }
    }),
    ("plan-card", |s| {
        open_scene(s);
        s.finish_stream();
        s.settings.subagent_sidebar = crate::settings::SubagentSidebar::Pane;
        let parent = crate::stories::sid(s);
        s.sessions.retain(|i| i.parent.as_deref() != Some(parent.as_str()));
        let dir = (*s.default_dir).clone();
        let plan = serde_json::json!({
            "axcode.mode": "auto",
            "axcode.plan": {
                "phase": "awaiting-approval",
                "revision": 1,
                "updatedAt": *s.now_ms,
                "steps": [
                    { "id": "step-1", "title": "Freeze the current Electron renderer as the visual baseline", "detail": "Capture every key screen under an isolated dev profile (/)", "status": "done" },
                    { "id": "step-2", "title": "Add a shared screenshot and pixel-diff harness", "detail": "One runner for Electron CDP and Rune --snap captures", "status": "in_progress" },
                    { "id": "step-3", "title": "Vendor Blood at v0.0.26 and build the Windows binary", "detail": "No publishing, ignored vendor directory", "status": "pending" },
                    { "id": "step-4", "title": "Capture the sidecar HTTP and SSE contract", "detail": "Doc plus fixture requests and responses", "status": "pending" },
                    { "id": "step-5", "title": "Port the Rune shell against the goldens", "detail": "Screen-by-screen parity until the diff is clean (/)", "status": "blocked" }
                ]
            }
        });
        if let Some(info) = s.sessions.iter_mut().find(|i| i.id == parent) {
            info.title = "Dark mode toggle for settings".into();
            info.cost = 0.05;
            info.metadata = plan;
        }
        let rows: [(&str, &str, &str); 3] = [
            ("ses_sub_1", "Compare plan card styles", "reviewer"),
            ("ses_sub_2", "Map sidecar route surface", "general"),
            ("ses_sub_3", "Audit composer mode switch", "explore"),
        ];
        for (k, (id, title, agent)) in rows.into_iter().enumerate() {
            s.sessions.push(opencode_kit::model::SessionInfo {
                id: id.to_owned(),
                title: title.to_owned(),
                agent: agent.to_owned(),
                directory: dir.clone(),
                parent: Some(parent.clone()),
                updated: *s.now_ms - (k as i64 + 1) * 1000,
                created: *s.now_ms - 60_000,
                ..Default::default()
            });
        }
        if let Some(t) = s.transcripts.get_mut(&parent) {
            let reply = opencode_kit::model::Assistant {
                id: "msg_goldenplan1".into(),
                completed: Some(*s.now_ms),
                created: *s.now_ms - 50_000,
                parts: vec![
                    opencode_kit::model::Part::Text {
                        text: "I mapped the change into five ordered steps. Nothing is edited until you approve the plan.".into(),
                    },
                    opencode_kit::model::Part::Tool {
                        id: "call_goldenplan1".into(),
                        name: "read".into(),
                        status: opencode_kit::model::ToolStatus::Completed,
                        title: "Read plan.ts".into(),
                        input: serde_json::json!({ "filePath": "packages/schema/src/plan.ts" }),
                        files: Vec::new(),
                        metadata: serde_json::json!({}),
                    },
                ],
                tokens: Some(opencode_kit::model::Tokens { input: 100, output: 100, reasoning: 100, cache_read: 81_000, cache_write: 500 }),
                ..Default::default()
            };
            t.messages.clear();
            t.messages.push(opencode_kit::model::Message::User {
                id: "msg_goldenplan0".into(),
                text: "Add a dark mode toggle to the settings page, and keep the plan read-only until I approve it.".into(),
            });
            t.messages.push(opencode_kit::model::Message::Assistant(reply));
        }
    }),
]);