
use rune::{El, col};

use super::pages::Page;
use crate::App;
use crate::layout_state::TabLayout;
use crate::palette::Pal;
use crate::stories::{Trigger, replay};

pub const KEYS: &[Trigger] = &[
    replay(|_, _| {}),
    Trigger { key: 'b', label: "Press Back to app", run: |s, tx| { tx.instant(); s.close_settings() } },
];

fn view(s: &App, p: &Pal) -> El {
    col().key("settings-story").w(1056.0).h(640.0).fill(p.bg_base).child(crate::settings::page(s, p, (1056.0, 640.0)))
}

pub const LAYOUT_KEYS: &[Trigger] = &[
    replay(|s, _| {
        crate::open_scene(s);
        s.finish_stream();
        s.settings.tab_layout = TabLayout::Horizontal;
        *s.layout = crate::layout_state::Shell::at_rest(TabLayout::Horizontal);
        s.open_settings();
    }),
    Trigger { key: 's', label: "Side tabs", run: |s, tx| s.set_tab_layout(TabLayout::Vertical, tx) },
    Trigger { key: 't', label: "Top tabs", run: |s, tx| s.set_tab_layout(TabLayout::Horizontal, tx) },
];

rune_register::register!(crate::stories::STORY_LIST: crate::stories::Story = [
    crate::stories::Story { path: "Settings/Page", scene: |s| crate::stories::stage(s, view), knobs: &[], keys: KEYS, variants: &[] },
    crate::stories::Story { path: "Settings/Layout switch", scene: |_| {}, knobs: &[], keys: LAYOUT_KEYS, variants: &[] },
]);

fn providers_with_accounts(s: &mut App) {
    use crate::connect::catalog::ProviderInfo;
    use opencode_kit::integration::{Connection, Integration};
    let account = |id: &str, label: &str| Connection { credential: true, id: id.into(), label: label.into(), method: "oauth".into(), status: None };
    let integration = |id: &str, name: &str, connections| Integration { id: id.into(), name: name.into(), connections, ..Default::default() };
    let provider = |id: &str, name: &str, via: Option<&str>| ProviderInfo { id: id.into(), name: name.into(), integration: via.map(str::to_owned) };
    s.seed_catalogs(
        vec![
            integration("opencode", "OpenCode", vec![account("cred-console", "Anomaly")]),
            integration("anthropic", "Anthropic", vec![account("cred-claude-work", "Work"), account("cred-claude-home", "Personal")]),
        ],
        vec![
            provider("opencode", "OpenCode Zen", None),
            provider("opencode-go", "OpenCode Go", Some("opencode")),
            provider("console-anomaly", "Anomaly", Some("opencode")),
            provider("anthropic", "Anthropic", None),
        ],
    );
}

fn on(s: &mut App, page: Page) {
    crate::open_scene(s);
    s.finish_stream();
    s.open_settings_at(page);
}

rune_register::register!(crate::scenes::SCENE_LIST: crate::scenes::Scene = [
    ("settings-sidebar-closed", |s| {
        crate::open_scene(s);
        s.finish_stream();
        crate::scenes::side_tabs(s);
        *s.sidebar_open = false;
        s.open_settings();
    }),
    ("settings-providers", |s| on(s, Page::Providers)),
    ("settings-providers-accounts", |s| {
        on(s, Page::Providers);
        providers_with_accounts(s);
    }),
    ("settings-models", |s| on(s, Page::Models)),
    ("settings-extensions", |s| on(s, Page::Extensions)),
    ("settings-extensions-plugins", |s| {
        use opencode_kit::model::{PluginFeatures, PluginInfo, PluginSource, PluginState};
        on(s, Page::Extensions);
        let sp = s.kernel.slots.get_mut(&super::SETTINGS_PAGES);
        sp.tab = super::pages::ExtensionsTab::Plugins;
        let pkg = |id: &str, target: &str, outdated: bool| PluginInfo {
            id: Some(id.into()),
            source: PluginSource::Package { target: target.into(), version: None, outdated, updating: false },
            features: PluginFeatures { server: true, ..Default::default() },
            state: PluginState::Active,
        };
        sp.extensions.plugins = Some(Ok(vec![
            pkg("wakatime", "opencode-wakatime@latest", true),
            pkg("notifier", "opencode-notifier@latest", true),
            pkg("review", "opencode-review@latest", false),
        ]));
    }),
    ("settings-projects", |s| on(s, Page::Projects)),
    ("settings-worktrees", |s| on(s, Page::Worktrees)),
    ("settings-preferences", |s| on(s, Page::General)),
    ("settings-new-session-worktree", |s| {
        on(s, Page::General);
        s.settings.worktree = crate::settings::Worktree::New;
    }),
    ("settings-new-session-directory", |s| {
        on(s, Page::General);
        s.settings.start_in = crate::settings::StartIn::Directory;
        crate::start_location::answered(s, "/home/me".into());
    }),
    ("settings-appearance", |s| on(s, Page::Appearance)),
    ("settings-notifications", |s| on(s, Page::Notifications)),
    ("settings-shortcuts", |s| on(s, Page::Shortcuts)),
    ("settings-pairing", |s| on(s, Page::Plugin("pairing.pairing".into()))),
    ("settings-server", |s| on(s, Page::Servers)),
    ("settings-experimental", |s| on(s, Page::Experimental)),
    ("settings-about", |s| on(s, Page::About)),
    ("settings-search", |s| {
        on(s, Page::General);
        let sp = s.kernel.slots.get_mut(&super::SETTINGS_PAGES);
        sp.find.query = rune::TextEdit::new("notif");
        sp.find.query.focused = true;
    }),
    ("settings-search-opened", |s| {
        on(s, Page::General);
        s.kernel.slots.get_mut(&super::SETTINGS_PAGES).find.query = rune::TextEdit::new("theme");
        let hit = crate::settings::search::rank("theme", crate::settings::search::index(s)).into_iter().find(|e| e.target.as_deref() == Some("settings-theme"));
        if let Some(e) = hit {
            crate::settings::search::open(s, &e, &mut rune::Tx::default());
        }
    }),
    ("settings-shortcut-recording", |s| {
        on(s, Page::Shortcuts);
        s.kernel.slots.get_mut(&super::SETTINGS_PAGES).shortcuts.capture = crate::settings::pages::shortcuts::Capture::Recording { id: "permissions.autoaccept".into(), prefix: Vec::new() };
    }),
    ("provider-disconnect", |s| {
        s.open_settings_at(Page::Providers);
        super::pages::providers::step_accounts(
            s,
            super::pages::providers::Event::Ask(super::pages::providers::Removal::Provider {
                id: "anthropic".into(),
                name: "Anthropic".into(),
                description: opencode_i18n::t!("settings.providers.disconnect.description").into(),
            }),
            &mut rune::Tx::default(),
        );
    }),
]);