
#![forbid(unsafe_code)]
#![recursion_limit = "256"]

pub mod host;
mod interface_mode;
mod mode_card;
mod navigation_mode;
pub mod new_navigation;
pub mod jobs;
pub mod pages;
mod rows;
pub use rows::*;
pub mod prefs;
pub mod search;
pub mod shell;
pub mod stored;
pub mod types;

use std::collections::BTreeMap;

use rune::{Color, Key, KeyEvent, Tx};
use serde_json::{Value, json};

pub use host::{
    AboutInfo, CommandItem, HttpServer, PickDone, PluginPageMeta, PluginSearchItem, PluginServerInfo, PresetRow, ProviderRow, ServerEntry, ServerKind, SettingsConfig, SettingsHost,
    build_channel, build_version, configure,
};
pub use jobs::{SettingsJob, SettingsReply, SettingsRequest, apply_reply, execute_request};
pub use prefs::{BackgroundActivity, Choice, FileLinks, FollowUp, Navigation, Organize, QuestionSubmitKey, SOUNDS, Sounds, StartIn, SubagentSidebar, TabGrouping, TimelineWidth, TitlebarPosition, Worktree};
pub use types::{
    CODE_FONTS, DockPlacement, Font, NotifyKind, NotifyKinds, ReduceMotion, Scheme, TERMINAL_FONTS, TabLayout, TerminalMarkShell, TextRenderer, UI_FONTS, ZOOM_LEVELS, ZOOM_MAX, ZOOM_MIN,
    css_family, custom_name, font_index, step_zoom,
};

pub const OVERLAY_ID: &str = "dialog.settings";
pub const PROVIDER_REMOVAL_OVERLAY_ID: &str = "dialog.settings.provider_removal";
pub const WORKTREE_DELETE_OVERLAY_ID: &str = "dialog.settings.worktree_delete";
pub const ABOUT_NOTICES_OVERLAY_ID: &str = "dialog.settings.about_notices";
pub use pages::theme_picker::OVERLAY_ID as THEME_PICKER_OVERLAY_ID;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsScreen { #[default] Closed, Open }
impl SettingsScreen {
    pub fn is_open(self) -> bool { matches!(self, Self::Open) }
    pub fn set_open(&mut self, open: bool) { *self = if open { Self::Open } else { Self::Closed }; }
}

pub use prefs::question_composer_available;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub show_agent: bool,
    pub scheme: Scheme,
    pub fold_user: bool,
    pub terminal_placement: DockPlacement,
    pub notify: NotifyKinds,
    pub auto_accept: bool,
    pub project_auto_accept: BTreeMap<String, bool>,
    pub theme: String,
    pub reduce_motion: ReduceMotion,
    pub text_renderer: TextRenderer,
    pub terminal_font: usize,
    pub ui_font: usize,
    pub code_font: usize,
    pub ui_font_name: String,
    pub code_font_name: String,
    pub terminal_font_name: String,
    pub record_glitches: bool,
    pub tab_layout: TabLayout,
    pub navigation: Navigation,
    pub tab_grouping: TabGrouping,
    pub shared_side_panel: bool,
    pub question_composer: Option<bool>,
    pub tab_groups: Option<bool>,
    pub sidebar_sections: Option<bool>,
    pub smooth_timeline: Option<bool>,
    pub readability: Option<bool>,
    pub new_code_mode_timeline: Option<bool>,
    pub terminal_option_meta: bool,
    pub terminal_marks: Vec<String>,
    pub language: Option<String>,
    pub start_in: StartIn,
    pub worktree: Worktree,
    pub subagent_sidebar: SubagentSidebar,
    pub default_mode: opencode_runtime::SessionMode,
    pub last_used: BTreeMap<String, String>,
    pub follow_up: FollowUp,
    pub question_submit: QuestionSubmitKey,
    pub pinch_zoom: bool,
    pub spellcheck: bool,
    pub keep_service_running: bool,
    pub background_notice_shown: bool,
    pub spellcheck_languages: Vec<String>,
    pub mobile_diff_wrap: bool,
    pub mobile_titlebar: TitlebarPosition,
    pub chatgpt_welcome_seen: bool,
    pub sidebar_organize: Organize,
    pub sounds: Sounds,
    pub keybinds: BTreeMap<String, String>,
    pub keep_screen_active: bool,
    pub timeline_detail: opencode_runtime::detail::Detail,
    pub timeline_width: TimelineWidth,
    pub background_activity: BackgroundActivity,
    pub turn_diffs: bool,
    pub wrap_code_blocks: bool,
    pub file_links: FileLinks,
    pub new_navigation: new_navigation::NavigationSettings,
    pub composer_focus_ring: bool,
    pub composer_typing_effect: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            show_agent: true,
            scheme: Scheme::default(),
            fold_user: false,
            terminal_placement: DockPlacement::Side,
            notify: NotifyKinds::default(),
            auto_accept: false,
            project_auto_accept: BTreeMap::new(),
            theme: opencode_ui::themes::DEFAULT.into(),
            reduce_motion: ReduceMotion::default(),
            text_renderer: TextRenderer::default(),
            terminal_font: 3,
            ui_font: 0,
            code_font: 0,
            ui_font_name: String::new(),
            code_font_name: String::new(),
            terminal_font_name: String::new(),
            record_glitches: true,
            tab_layout: TabLayout::default(),
            navigation: Navigation::default(),
            tab_grouping: TabGrouping::default(),
            shared_side_panel: false,
            question_composer: None,
            tab_groups: None,
            sidebar_sections: None,
            smooth_timeline: None,
            readability: None,
            new_code_mode_timeline: None,
            terminal_option_meta: false,
            terminal_marks: Vec::new(),
            language: None,
            start_in: StartIn::default(),
            worktree: Worktree::default(),
            subagent_sidebar: SubagentSidebar::default(),
            default_mode: opencode_runtime::SessionMode::default(),
            last_used: BTreeMap::new(),
            follow_up: FollowUp::default(),
            question_submit: QuestionSubmitKey::default(),
            pinch_zoom: false,
            spellcheck: true,
            keep_service_running: true,
            background_notice_shown: false,
            spellcheck_languages: Vec::new(),
            mobile_diff_wrap: true,
            mobile_titlebar: TitlebarPosition::default(),
            chatgpt_welcome_seen: false,
            sidebar_organize: Organize::default(),
            sounds: Sounds::default(),
            keybinds: BTreeMap::new(),
            keep_screen_active: false,
            timeline_detail: opencode_runtime::detail::Detail::default(),
            timeline_width: TimelineWidth::default(),
            background_activity: BackgroundActivity::default(),
            turn_diffs: false,
            wrap_code_blocks: false,
            file_links: FileLinks::default(),
            new_navigation: new_navigation::NavigationSettings::default(),
            composer_focus_ring: false,
            composer_typing_effect: false,
        }
    }
}

impl Settings {
    pub fn to_json(&self) -> Value {
        let mut v = self.to_json_base();
        if let Some(m) = v.as_object_mut() {
            m.insert("keepServiceRunning".into(), json!(self.keep_service_running));
            m.insert("backgroundNoticeShown".into(), json!(self.background_notice_shown));
            if let Some(on) = self.tab_groups { m.insert("tabGroups".into(), json!(on)); }
        if let Some(on) = self.question_composer { m.insert("questionComposer".into(), json!(on)); }
            if let Some(on) = self.sidebar_sections { m.insert("sidebarSections".into(), json!(on)); }
            if let Some(on) = self.smooth_timeline { m.insert("smoothTimelineV2".into(), json!(on)); }
            if let Some(on) = self.readability { m.insert("readability".into(), json!(on)); }
            if let Some(on) = self.new_code_mode_timeline { m.insert("newCodeModeTimeline".into(), json!(on)); }
        }
        v
    }

    pub fn sidebar_sections(&self) -> bool {
        self.sidebar_sections.unwrap_or(false)
    }

    pub fn tab_groups(&self) -> bool {
        self.tab_groups.unwrap_or(false)
    }



    fn to_json_base(&self) -> Value {
        json!({
            "showAgentPicker": self.show_agent,
            "appearance": self.scheme.name(),
            "foldUserMessages": self.fold_user,
            "terminalPlacement": self.terminal_placement.name(),
            "notifications": self.notify.to_json(),
            "permissions": { "autoApprove": self.auto_accept, "projects": self.project_auto_accept },
            "theme": self.theme,
            "reduceMotion": self.reduce_motion.name(),
            "textRenderer": self.text_renderer.name(),
            "terminalFont": self.terminal_font,
            "uiFont": if self.ui_font_name.is_empty() { UI_FONTS[self.ui_font.min(UI_FONTS.len() - 1)].name } else { self.ui_font_name.as_str() },
            "codeFont": if self.code_font_name.is_empty() { CODE_FONTS[self.code_font.min(CODE_FONTS.len() - 1)].name } else { self.code_font_name.as_str() },
            "terminalFontName": self.terminal_font_name,
            "developer": { "rewind": self.record_glitches },
            "tabLayout": self.tab_layout.name(),
            "navigation": self.navigation.name(),
            "tabGrouping": self.tab_grouping.name(),
            "sharedSidePanel": self.shared_side_panel,
            "terminal": { "optionAsMeta": self.terminal_option_meta, "marks": self.terminal_marks },
            "language": self.language,
            "workspaces": { "startIn": self.start_in.name(), "worktree": self.worktree.name(), "lastUsed": self.last_used },
            "general": { "subagentSidebar": self.subagent_sidebar.name(), "defaultMode": self.default_mode.name() },
            "followUpBehavior": self.follow_up.name(),
            "questionSubmitKey": self.question_submit.name(),
            "pinchZoom": self.pinch_zoom,
            "spellcheck": self.spellcheck,
            "spellcheckLanguages": self.spellcheck_languages,
            "mobileDiffWrap": self.mobile_diff_wrap,
            "mobileTitlebarPosition": self.mobile_titlebar.name(),
            "chatgptPlanWelcomeSeen": self.chatgpt_welcome_seen,
            "sidebarOrganize": self.sidebar_organize.name(),
            "sounds": self.sounds.to_json(),
            "keybinds": self.keybinds,
            "keepScreenActive": self.keep_screen_active,
            "timelineDetail": self.timeline_detail.to_json(),
            "timelineWidth": self.timeline_width.name(),
            "backgroundActivity": self.background_activity.name(),
            "showTurnDiffs": self.turn_diffs,
            "wrapCodeBlocks": self.wrap_code_blocks,
            "fileLinks": self.file_links.name(),
            "navigation": self.new_navigation.to_json(),
            "composerFocusRing": self.composer_focus_ring,
            "composerTypingEffect": self.composer_typing_effect,
        })
    }

    pub fn from_json(v: &Value) -> Settings {
        let d = Settings::default();
        Settings {
            show_agent: v["showAgentPicker"].as_bool().unwrap_or(true),
            scheme: Scheme::ALL.into_iter().find(|s| Some(s.name()) == v["appearance"].as_str()).unwrap_or_default(),
            fold_user: v["foldUserMessages"].as_bool().unwrap_or(d.fold_user),
            terminal_placement: DockPlacement::parse(v["terminalPlacement"].as_str()),
            notify: NotifyKinds::from_json(&v["notifications"]),
            auto_accept: v["permissions"]["autoApprove"].as_bool().unwrap_or(false),
            project_auto_accept: v["permissions"]["projects"]
                .as_object()
                .map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_bool()?))).collect())
                .unwrap_or_default(),
            theme: theme_id(v["theme"].as_str().unwrap_or_default()),
            reduce_motion: ReduceMotion::parse(v["reduceMotion"].as_str()),
            text_renderer: TextRenderer::parse(v["textRenderer"].as_str()),
            terminal_font: v["terminalFont"].as_u64().map_or(3, |i| (i as usize).min(TERMINAL_FONTS.len() - 1)),
            ui_font: font_index(&UI_FONTS, v["uiFont"].as_str()),
            code_font: font_index(&CODE_FONTS, v["codeFont"].as_str().filter(|&s| s != "IBM Plex Mono")),
            ui_font_name: custom_name(&UI_FONTS, v["uiFont"].as_str()),
            code_font_name: custom_name(&CODE_FONTS, v["codeFont"].as_str().filter(|&s| s != "IBM Plex Mono")),
            terminal_font_name: v["terminalFontName"]
                .as_str()
                .map(str::trim)
                .filter(|&s| s != "JetBrainsMono Nerd Font Mono")
                .unwrap_or("")
                .to_owned(),
            record_glitches: v["developer"]["rewind"].as_bool().unwrap_or(true),
            tab_layout: TabLayout::parse(v["tabLayout"].as_str().or_else(|| v["appearance"]["tabLayout"].as_str())),
            navigation: Navigation::parse(v["navigation"].as_str().or_else(|| v["appearance"]["navigation"].as_str())),
            tab_grouping: TabGrouping::parse(v["tabGrouping"].as_str().or_else(|| v["appearance"]["tabGrouping"].as_str())),
            shared_side_panel: v["sharedSidePanel"].as_bool().unwrap_or(false),
            question_composer: v["questionComposer"].as_bool(),
            tab_groups: v["tabGroups"].as_bool(),
            sidebar_sections: v["sidebarSections"].as_bool(),
            smooth_timeline: v["smoothTimelineV2"].as_bool(),
            readability: v["readability"].as_bool(),
            new_code_mode_timeline: v["newCodeModeTimeline"].as_bool(),
            terminal_option_meta: v["terminal"]["optionAsMeta"].as_bool().unwrap_or(false),
            terminal_marks: v["terminal"]["marks"]
                .as_array()
                .map(|a| a.iter().filter_map(|m| m.as_str().map(str::to_owned)).collect())
                .unwrap_or_default(),
            language: v["language"]
                .as_str()
                .filter(|l| opencode_i18n::locales().iter().any(|locale| locale.id() == *l))
                .map(str::to_owned),
            start_in: StartIn::parse(v["workspaces"]["startIn"].as_str()),
            worktree: match v["workspaces"]["worktree"].as_str() {
                Some(name) => Worktree::parse(Some(name)),
                None => Worktree::migrate(v["workspaces"]["defaultDestination"].as_str()),
            },
            subagent_sidebar: SubagentSidebar::parse(v["general"]["subagentSidebar"].as_str()),
            default_mode: opencode_runtime::SessionMode::parse(v["general"]["defaultMode"].as_str()),
            last_used: v["workspaces"]["lastUsed"]
                .as_object()
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| match v.as_str()? {
                            "default" | "local" => Some((k.clone(), "default".to_owned())),
                            "workspace" => Some((k.clone(), "workspace".to_owned())),
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default(),
            follow_up: FollowUp::parse(v["followUpBehavior"].as_str()),
            question_submit: QuestionSubmitKey::parse(v["questionSubmitKey"].as_str()),
            pinch_zoom: v["pinchZoom"].as_bool().unwrap_or(d.pinch_zoom),
            spellcheck: v["spellcheck"].as_bool().unwrap_or(d.spellcheck),
            keep_service_running: v["keepServiceRunning"].as_bool().unwrap_or(d.keep_service_running),
            background_notice_shown: v["backgroundNoticeShown"].as_bool().unwrap_or(d.background_notice_shown),
            mobile_diff_wrap: v["mobileDiffWrap"].as_bool().unwrap_or(d.mobile_diff_wrap),
            mobile_titlebar: TitlebarPosition::parse(v["mobileTitlebarPosition"].as_str()),
            spellcheck_languages: v["spellcheckLanguages"]
                .as_array()
                .map(|a| a.iter().filter_map(|l| Some(l.as_str()?.to_owned())).collect())
                .unwrap_or_default(),
            chatgpt_welcome_seen: v["chatgptPlanWelcomeSeen"].as_bool().unwrap_or(false),
            sidebar_organize: Organize::parse(v["sidebarOrganize"].as_str()),
            sounds: if v["sounds"].is_object() { Sounds::from_json(&v["sounds"]) } else { Sounds::default() },
            keybinds: v["keybinds"]
                .as_object()
                .map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect())
                .unwrap_or_default(),
            keep_screen_active: v["keepScreenActive"].as_bool().unwrap_or(false),
            timeline_detail: opencode_runtime::detail::Detail::from_json(&v["timelineDetail"]),
            timeline_width: TimelineWidth::parse(v["timelineWidth"].as_str()),
            background_activity: BackgroundActivity::parse(v["backgroundActivity"].as_str()),
            turn_diffs: v["showTurnDiffs"].as_bool().unwrap_or(false),
            wrap_code_blocks: v["wrapCodeBlocks"].as_bool().unwrap_or(false),
            file_links: FileLinks::parse(v["fileLinks"].as_str()),
            new_navigation: new_navigation::NavigationSettings::from_json(&v["navigation"]),
            composer_focus_ring: v["composerFocusRing"].as_bool().unwrap_or(false),
            composer_typing_effect: v["composerTypingEffect"].as_bool().unwrap_or(false),
        }
    }

    pub fn navigation_prototype(&self) -> bool {
        self.sidebar_organize.effective() == Organize::Consolidated
    }

    pub fn navigation(&self) -> Navigation {
        if self.navigation_prototype() { self.navigation } else { Navigation::Tabs }
    }

    pub fn tab_grouping(&self) -> TabGrouping {
        if self.navigation_prototype() { self.tab_grouping } else { TabGrouping::None }
    }

    pub fn new_navigation_enabled(&self) -> bool {
        new_navigation::available() && self.new_navigation.enabled
    }

    pub fn effective_tab_layout(&self) -> TabLayout {
        if self.new_navigation_enabled() {
            return match (self.new_navigation.mode, self.new_navigation.tab_position) {
                (new_navigation::NavMode::Tabs, new_navigation::TabPosition::Top) => TabLayout::Horizontal,
                _ => TabLayout::Vertical,
            };
        }
        let forced = self.navigation_prototype() && (self.navigation == Navigation::List || self.tab_layout == TabLayout::Inbox);
        if forced { TabLayout::Vertical } else { self.tab_layout }
    }

    pub fn tab_position(&self) -> TabLayout {
        if self.tab_layout == TabLayout::Horizontal { TabLayout::Horizontal } else { TabLayout::Vertical }
    }

    pub fn zoom_percent(&self, zoom: f32) -> String {
        format!("{}", (zoom * 100.0).round() as i32)
    }

    pub fn is_dark(&self, system_contrast_window: Option<Color>, system_dark: bool) -> bool {
        if let Some(window) = system_contrast_window {
            return window.luminance() < 0.5;
        }
        match self.scheme {
            Scheme::System => system_dark,
            Scheme::Light => false,
            Scheme::Dark => true,
        }
    }
}

pub fn families(settings: &Settings) -> (String, String) {
    let pick = |custom: &str, chosen: &Font, base: &Font| {
        if custom.is_empty() {
            chosen.family.to_owned()
        } else {
            format!("{}, {}", css_family(custom), base.family)
        }
    };
    (
        pick(&settings.ui_font_name, &UI_FONTS[settings.ui_font.min(UI_FONTS.len() - 1)], &UI_FONTS[0]),
        pick(&settings.code_font_name, &CODE_FONTS[settings.code_font.min(CODE_FONTS.len() - 1)], &CODE_FONTS[0]),
    )
}

fn theme_id(id: &str) -> String {
    if id.contains(':') {
        return id.to_owned();
    }
    let all = opencode_ui::themes::all();
    all.get(opencode_ui::themes::index(id)).map_or_else(|| opencode_ui::themes::DEFAULT.to_owned(), |t| t.id.clone())
}

pub fn load() -> Settings {
    stored::load()
}

pub fn save(settings: &Settings) {
    stored::save(settings);
}

pub fn open_settings(host: &mut dyn SettingsHost) {
    open_settings_at(host, pages::Page::General);
}

pub fn open_settings_at(host: &mut dyn SettingsHost, page: pages::Page) {
    open_settings_inner(host, page, None);
}

pub fn open_settings_tx(host: &mut dyn SettingsHost, page: pages::Page, tx: &mut Tx) {
    let return_focus = tx.focused().map(str::to_owned);
    open_settings_inner(host, page, return_focus);
}

fn open_settings_inner(host: &mut dyn SettingsHost, page: pages::Page, return_focus: Option<String>) {
    host.before_settings_open();
    let was_open = host.settings_open();
    if !was_open {
        let desired = host.desired_server_key();
        host.settings_pages_mut().server.key = desired;
    }
    host.wake_settings_plugins();
    host.set_settings_open(true);
    if !was_open {
        host.on_overlay_opened(OVERLAY_ID, return_focus);
    }
    pages::show_page(host, page);
}

pub fn close_settings(host: &mut dyn SettingsHost) {
    if host.is_settings_window() { return; }
    let was_open = host.settings_open();
    host.set_settings_open(false);
    search::clear(host);
    host.settings_pages_mut().shortcuts.capture = pages::shortcuts::Capture::Idle;
    host.settings_pages_mut().models_reveal = pages::models::Reveal::Idle;
    host.settings_pages_mut().console_expanded = false;
    pages::theme_picker::dispose(host);
    host.settings_pages_mut().blur_fields();
    if was_open { host.on_overlay_closed(OVERLAY_ID); }
}

pub fn change_settings(host: &mut dyn SettingsHost, f: impl FnOnce(&mut Settings)) {
    let before = host.settings().to_json();
    f(host.settings_mut());
    persist_settings_diff(host.persists(), &before, host.settings());
    host.on_settings_changed();
}

pub(crate) fn persist_settings_diff(persists: bool, before: &Value, settings: &Settings) {
    if !persists {
        return;
    }
    let after = settings.to_json();
    let mut saved = load().to_json();
    if let (Some(after), Some(saved), Some(before)) = (after.as_object(), saved.as_object_mut(), before.as_object()) {
        for (k, v) in after.iter().filter(|(k, v)| before.get(*k) != Some(*v)) {
            saved.insert(k.clone(), v.clone());
        }
    }
    save(&Settings::from_json(&saved));
}

pub fn set_show_agent(host: &mut dyn SettingsHost, on: bool) {
    change_settings(host, |s| s.show_agent = on);
}

pub fn set_fold_user(host: &mut dyn SettingsHost, on: bool) {
    change_settings(host, |s| s.fold_user = on);
}

pub fn set_notify(host: &mut dyn SettingsHost, kind: NotifyKind, on: bool) {
    change_settings(host, |s| s.notify.set(kind, on));
}

pub fn set_scheme(host: &mut dyn SettingsHost, scheme: Scheme, tx: &mut Tx) {
    tx.instant();
    change_settings(host, |s| s.scheme = scheme);
    tx.set_color_scheme(scheme.color_scheme());
}

pub fn set_terminal_placement(host: &mut dyn SettingsHost, placement: DockPlacement, tx: &mut Tx) {
    tx.instant();
    change_settings(host, |s| s.terminal_placement = placement);
}

pub fn settings_key(host: &mut dyn SettingsHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !host.settings_open() {
        return false;
    }
    if pages::shortcuts::key(host, ev, tx) || pages::filter_page_key(host, ev, tx) || search::key(host, ev, tx) {
        return true;
    }
    if ev.key == Key::Escape {
        tx.instant();
        if matches!(host.settings_pages().page, pages::Page::Project(..)) {
            pages::open_page(host, pages::Page::Projects, tx);
            return true;
        }
        back_to_app(host, tx);
        return true;
    }
    false
}

pub fn back_to_app(host: &mut dyn SettingsHost, tx: &mut Tx) {
    if host.is_settings_window() || host.try_navigate_back_from_settings(tx) { return; }
    close_settings(host);
    host.restore_focus_after_settings_close(tx);
}

pub fn toggle_settings(host: &mut dyn SettingsHost, tx: &mut Tx) {
    tx.instant();
    if host.settings_open() {
        close_settings(host);
    } else {
        open_settings_tx(host, pages::Page::General, tx);
        host.on_toggle_settings_opened(tx);
    }
}

pub fn poll(host: &mut dyn SettingsHost, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    changed |= search::poll(host, tx);
    changed |= pages::models::poll(host, tx);
    pages::servers::unavailable::poll(host, tx);
    changed |= pages::worktrees::poll(host, tx);
    changed |= pages::project::poll(host, tx);
    changed |= pages::warp::poll(host, now, tx);
    changed |= pages::about::poll(host, now, tx);
    changed |= pages::projects::poll(host);
    changed
}
