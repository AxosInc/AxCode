
use crate::pickers::{EffortFlyout as _, PickerHost as _};
use rune::Play;

use crate::App;
use crate::pickers::Kind;
use crate::stories::{Story, Trigger, replay};

const CURRENT: &str = "opencode:claude-opus-5-5";

const KEYS: &[Trigger] = &[
    replay(open),
    Trigger { key: 'o', label: "Open or close the efforts", run: |s, _| {
        if let Some(key) = s.picker_active() { s.toggle_effort_flyout(&key); }
    } },
    Trigger { key: 'f', label: "Press ⌘F on the lit model", run: |s, _| favorite_key(s) },
];

const VARIANTS: &[(&str, usize)] = &[
    ("List", 0), ("Efforts", 1), ("Favorite", 2), ("Keyboard budget", 3), ("Manage", 4),
    ("Starred", 5), ("Starred, searched", 6), ("Starred, ⌘F searching", 7),
];

const STARRED: &str = "opencode:nimbus-3";

fn favorite_key(s: &mut App) {
    let ev = rune::KeyEvent { key: rune::Key::Command('f'), mods: rune::Mods { cmd: true, ..Default::default() } };
    s.picker_key(&ev, &mut rune::Tx::default());
}

fn open(s: &mut App, _: &mut Play<App>) {
    s.finish_stream();
    let efforts = serde_json::json!([{"id": "low"}, {"id": "medium"}, {"id": "high"}, {"id": "xhigh"}]);
    let model = |id: &str, provider: &str, name: &str| serde_json::json!({"id": id, "providerID": provider, "name": name, "variants": efforts, "cost": [{"input": 3.0}]});
    let free = |id: &str, provider: &str, name: &str| serde_json::json!({"id": id, "providerID": provider, "name": name, "variants": efforts, "cost": [{"input": 0.0}]});
    let variant = *s.fixture_run.variant;
    let starred = variant >= 5;
    let mut models = serde_json::json!([
        model("claude-opus-5-5", "opencode", "Claude Opus 5.5"),
        model("claude-sonnet-5-5", "opencode", "Claude Sonnet 5.5"),
        model("gpt-6.1-terra", "github-copilot", "GPT-6.1 Terra"),
        model("gpt-6.1-terra", "openai", "GPT-6.1 Terra"),
        model("gpt-6-astra", "openai", "GPT-6 Astra"),
        model("gpt-6.1-terra", "console-openai-test", "GPT-6.1 Terra"),
        model("kimi-k3.1-pro", "console-moonshot-ai", "Kimi K3.1 Pro"),
        model("gemini-4-carbon", "console-google", "Gemini 4 Carbon"),
        model("grok-5", "xai", "Grok 5"),
    ]);
    if starred && let Some(list) = models.as_array_mut() {
        list.extend([
            free("nimbus-3", "opencode", "Nimbus 3"),
            model("nimbus-3", "acme", "Nimbus 3"),
            model("nimbus-3", "console-acme", "Nimbus 3"),
            model("nimbus-3-mini", "acme", "Nimbus 3 Mini"),
        ]);
    }
    s.composer_ext.pickers.load_live(&models, &serde_json::json!([{"id": "build"}]));
    s.composer_ext.pickers.load_providers(&serde_json::json!([
        { "id": "opencode", "name": "Anomaly / OpenCode" },
        { "id": "github-copilot", "name": "GitHub Copilot" },
        { "id": "openai", "name": "OpenAI" },
        { "id": "console-openai-test", "name": "Anomaly / RITB" },
        { "id": "console-moonshot-ai", "name": "Anomaly / Moonshot AI" },
        { "id": "console-google", "name": "Anomaly / Google" },
        { "id": "xai", "name": "xAI" },
        { "id": "acme", "name": "Acme" },
        { "id": "console-acme", "name": "Anomaly / Acme" },
    ]));
    s.composer_ext.pickers.prefs = Default::default();
    s.open_picker(Kind::Model);
    s.composer_ext.pickers.stage_effort(CURRENT, "xhigh");
    s.choose_picker(CURRENT);
    s.composer_ext.pickers.prefs.recent = ["console-openai-test:gpt-6.1-terra", "openai:gpt-6-astra", "xai:grok-5"].map(str::to_owned).to_vec();
    if s.fixture_run.variant == 2 {
        s.composer_ext.pickers.prefs.favorites = vec!["openai:gpt-6-astra".to_owned()];
    }
    if starred {
        s.composer_ext.pickers.prefs.favorites = vec![STARRED.to_owned()];
    }
    s.composer.focused = false;
    if s.fixture_run.variant == 3 {
        let label = opencode_i18n::t!("usage.budget.left", amount = opencode_i18n::usd(72.0, 2));
        let mut badges = std::collections::HashMap::new();
        for id in ["opencode:claude-opus-5-5", "opencode:claude-sonnet-5-5"] {
            badges.insert(id.to_owned(), (label.clone(), false, Some(72.0)));
        }
        s.plugins.set_model_badges("story", 0, badges);
    } else {
        s.plugins.clear_model_badges("story", None);
    }
    s.open_picker(Kind::Model);
    if s.fixture_run.variant == 1 {
        s.toggle_effort_flyout(CURRENT);
    }
    if s.fixture_run.variant == 3 {
        s.composer_ext.pickers.activate(CURRENT.into());
        s.picker_key(&rune::KeyEvent { key: rune::Key::Right, mods: Default::default() }, &mut rune::Tx::default());
    }
    if s.fixture_run.variant == 4 {
        s.close_picker(false);
        s.composer_ext.pickers.open_manage();
    }
    if variant >= 6 {
        s.composer_ext.pickers.search = rune::TextEdit::new("nimbus");
        s.composer_ext.pickers.search.focused = true;
        s.composer_ext.pickers.query_changed();
    }
    if s.fixture_run.variant == 7 {
        s.composer_ext.pickers.activate("acme:nimbus-3".into());
        favorite_key(s);
    }
}

fn seed_free_group_catalog(s: &mut App) {
    use crate::connect::catalog::ProviderInfo;
    use opencode_kit::integration::{Connection, Integration};

    crate::open_scene(s);
    s.finish_stream();
    let efforts = serde_json::json!([{"id": "low"}, {"id": "high"}]);
    let paid = |id: &str, provider: &str, name: &str| {
        serde_json::json!({"id": id, "providerID": provider, "name": name, "variants": efforts, "cost": [{"input": 3.0}]})
    };
    let free = |id: &str, provider: &str, name: &str| {
        serde_json::json!({"id": id, "providerID": provider, "name": name, "variants": efforts, "cost": [{"input": 0.0}]})
    };
    let models = serde_json::json!([
        paid("kimi", "opencode-go", "Kimi K2.5"),
        free("big-pickle", "opencode", "Big Pickle"),
        paid("claude-opus", "opencode", "Claude Opus 4.6"),
        paid("sonnet", "anthropic", "Claude Sonnet 4.6"),
        paid("gemini", "console-google", "Gemini 3.1 Pro"),
    ]);
    let providers = serde_json::json!([
        { "id": "opencode-go", "name": "NVIDIA / OpenCode Go", "integrationID": "opencode" },
        { "id": "opencode", "name": "NVIDIA / OpenCode", "integrationID": "opencode" },
        { "id": "anthropic", "name": "Anthropic", "integrationID": "anthropic" },
        { "id": "console-google", "name": "NVIDIA / Google", "integrationID": "opencode" },
    ]);
    s.composer_ext.pickers.load_live(&models, &serde_json::json!([{"id": "build"}]));
    s.composer_ext.pickers.load_providers(&providers);
    s.composer_ext.pickers.prefs = Default::default();
    s.composer.focused = false;
    s.seed_catalogs(
        vec![
            Integration {
                id: "opencode".into(),
                name: "OpenCode".into(),
                connections: vec![Connection { credential: true, id: "cred-nvidia".into(), label: "NVIDIA".into(), method: "oauth".into(), status: None }],
                ..Default::default()
            },
            Integration { id: "anthropic".into(), name: "Anthropic".into(), ..Default::default() },
        ],
        vec![
            ProviderInfo { id: "opencode-go".into(), name: "NVIDIA / OpenCode Go".into(), integration: Some("opencode".into()) },
            ProviderInfo { id: "opencode".into(), name: "NVIDIA / OpenCode".into(), integration: Some("opencode".into()) },
            ProviderInfo { id: "anthropic".into(), name: "Anthropic".into(), integration: Some("anthropic".into()) },
            ProviderInfo { id: "console-google".into(), name: "NVIDIA / Google".into(), integration: Some("opencode".into()) },
        ],
    );
}

rune_register::register!(crate::stories::STORY_LIST: Story = [
    Story::composer("Pickers/Model picker", KEYS).variants(VARIANTS),
]);

rune_register::register!(crate::scenes::SCENE_LIST: crate::scenes::Scene = [
    ("model-picker-free-group", |s| {
        seed_free_group_catalog(s);
        s.open_picker(Kind::Model);
    }),
    ("manage-models-free-group", |s| {
        seed_free_group_catalog(s);
        s.composer_ext.pickers.open_manage();
    }),
    ("settings-models-free-group", |s| {
        seed_free_group_catalog(s);
        s.open_settings_at(opencode_feature_settings::pages::Page::Models);
    }),
]);