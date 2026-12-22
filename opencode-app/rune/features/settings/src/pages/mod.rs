
pub mod about;
pub mod appearance;
pub mod auto_jb;
pub mod console_link;
pub mod experimental;
pub mod extensions;
pub mod general;
pub mod models;
pub mod models_title;
pub mod notifications;
pub mod ambience;
pub mod background;
pub mod automation;
mod pets;
pub mod plugin_update;
pub mod project;
pub mod project_extensions;
pub mod projects;
pub mod providers;
pub mod servers;
pub mod shortcuts;
pub mod sidebar_nav;
pub mod theme_picker;
pub mod warp;

pub mod timeline;
pub mod worktrees;

use opencode_i18n::t;
use opencode_ui::popup::{self, Menu, MenuButton as _, PopupHost};
use rune::{El, Icon, Key, KeyEvent, TextEdit, TextStyle, Tx, col, el, icon, row, rule, text};
use rune_kit::{Select, TextInput};
use rune_theme_opencode::icons as ic;
use opencode_ui::focus::FocusExt;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::{UI, UI_MED};

use crate::host::SettingsHost;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Page {
    Providers,
    Models,
    Extensions,
    Projects,
    Worktrees,
    #[default]
    General,
    Appearance,
    Notifications,
    Shortcuts,
    AutoJb,
    Ambience,
    Background,
    Pets,
    Automation,
    Warp,
    Servers,
    Experimental,
    About,
    Plugin(String),
    Project(String, project::Tab),
}

impl Page {
    pub fn id(&self) -> &str {
        match self {
            Page::Providers => "providers",
            Page::Models => "models",
            Page::Extensions => "extensions",
            Page::Projects => "projects",
            Page::Worktrees => "workspaces",
            Page::General => "general",
            Page::Appearance => "appearance",
            Page::Notifications => "notifications",
            Page::Shortcuts => "shortcuts",
            Page::AutoJb => "auto-jb",
            Page::Ambience => "ambience",
            Page::Background => "background",
            Page::Pets => "pets",
            Page::Automation => "automation",
            Page::Warp => "warp",
            Page::Servers => "servers",
            Page::Experimental => "experimental",
            Page::About => "about",
            Page::Plugin(id) => id,
            Page::Project(_, tab) => tab.id(),
        }
    }

    pub fn parse(id: &str) -> Page {
        match id {
            "providers" => Page::Providers,
            "models" => Page::Models,
            "extensions" | "plugins" => Page::Extensions,
            "projects" => Page::Projects,
            "workspaces" | "worktrees" => Page::Worktrees,
            "general" | "preferences" | "" => Page::General,
            "appearance" => Page::Appearance,
            "notifications" => Page::Notifications,
            "shortcuts" | "keybinds" => Page::Shortcuts,
            "auto-jb" | "autojb" => Page::AutoJb,
            "ambience" | "weather" => Page::Ambience,
            "background" | "wallpaper" => Page::Background,
            "pets" => Page::Pets,
            "automation" => Page::Automation,
            "warp" | "ip-rotation" => Page::Warp,
            "servers" | "server" => Page::Servers,
            "experimental" => Page::Experimental,
            "about" => Page::About,
            "project-general" | "project-workspaces" | "project-extensions" => Page::Projects,
            other => Page::Plugin(other.to_owned()),
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Page::Providers => t!("settings.providers.title"),
            Page::Models => t!("settings.models.title"),
            Page::Extensions => t!("settings.tab.extensions"),
            Page::Projects => t!("settings.tab.projects"),
            Page::Worktrees => t!("settings.tab.workspaces"),
            Page::General => t!("settings.tab.preferences"),
            Page::Appearance => t!("settings.general.section.appearance"),
            Page::Notifications => t!("settings.tab.notifications"),
            Page::Shortcuts => t!("settings.shortcuts.title"),
            Page::AutoJb => t!("settings.autoJb.title"),
            Page::Ambience => t!("settings.tab.ambience"),
            Page::Background => t!("settings.tab.background"),
            Page::Pets => t!("settings.tab.pets"),
            Page::Automation => t!("settings.tab.automation"),
            Page::Warp => t!("settings.warp.title"),
            Page::Servers => t!("settings.section.server"),
            Page::Experimental => t!("settings.tab.experimental"),
            Page::About => t!("settings.tab.about"),
            Page::Plugin(_) => "",
            Page::Project(_, tab) => tab.label(),
        }
    }

    pub fn tab_label(&self) -> &'static str {
        match self {
            Page::Shortcuts => t!("settings.tab.shortcuts"),
            other => other.label(),
        }
    }

    pub fn per_server(&self) -> bool {
        matches!(self, Page::Providers | Page::Models | Page::Extensions | Page::Projects | Page::Worktrees | Page::Warp | Page::Project(..))
    }

    pub fn icon(&self) -> &'static Icon {
        match self {
            Page::Providers => &ic::PROVIDERS,
            Page::Models => &ic::MODELS,
            Page::Extensions | Page::Plugin(_) => &ic::EXTENSIONS,
            Page::Projects => &ic::FOLDER,
            Page::Worktrees => &ic::OUTLINE_WORKTREE,
            Page::General => &ic::SLIDERS,
            Page::Appearance => &ic::APPEARANCE,
            Page::Notifications => &ic::NOTIFICATIONS,
            Page::Shortcuts => &ic::KEYBOARD,
            Page::AutoJb => &ic::SHIELD,
            Page::Ambience => &ic::APPEARANCE,
            Page::Background => &ic::PHOTO,
            Page::Pets => &ic::APPEARANCE,
            Page::Automation => &ic::TERMINAL,
            Page::Warp => &ic::SERVER,
            Page::Servers => &ic::SERVER,
            Page::Experimental => &ic::FLASK,
            Page::About => &ic::INFO,
            Page::Project(_, tab) => tab.icon(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExtensionsTab {
    #[default]
    Mcps,
    Plugins,
    Skills,
}

#[derive(Default)]
pub struct State {
    pub page: Page,
    pub search: TextEdit,
    pub collapsed: models::Folds,
    pub models_reveal: models::Reveal,
    pub title_model: models_title::State,
    pub models_paint: opencode_ui::model_paint::PaintTracker,

    pub console_expanded: bool,
    pub tab: ExtensionsTab,
    pub extensions: extensions::State,
    pub accounts: providers::Accounts,
    pub find: crate::search::Find,
    pub fonts: appearance::Fields,
    pub theme_picker: theme_picker::State,
    pub wordmark: about::Wordmark,
    pub about_notices: about::NoticesState,
    pub shortcuts: shortcuts::State,
    pub projects: projects::State,
    pub worktrees: worktrees::State,
    pub servers: servers::State,
    pub server: servers::Scope,
    pub timeline: timeline::State,
    pub auto_jb: auto_jb::State,
    pub ambience: ambience::State,
    pub background: background::State,
    pub pets: pets::State,
    pub automation: automation::State,
    pub warp: warp::State,
    pub project: project::State,
    scratch_account_rename: TextEdit,
    scratch_theme_query: TextEdit,
}

impl State {
    pub fn blur_fields(&mut self) {
        self.search.focused = false;
        self.accounts.blur();
        self.find.query.focused = false;
        self.fonts.blur();
        self.theme_picker.blur();
        self.shortcuts.filter.focused = false;
        self.projects.filter.focused = false;
        self.project.name.focused = false;
        self.project.startup.focused = false;
        self.project.rename.focused = false;
    }

    pub(crate) fn account_rename_field_mut(&mut self) -> &mut TextEdit {
        self.accounts.field_mut().unwrap_or(&mut self.scratch_account_rename)
    }

    pub(crate) fn theme_picker_query_mut(&mut self) -> &mut TextEdit {
        self.theme_picker.query_mut().unwrap_or(&mut self.scratch_theme_query)
    }
}

pub const TITLE: TextStyle = TextStyle::new(15.0, 640.0).lh(20.0);
pub const DESCRIPTION: TextStyle = TextStyle::new(13.0, 440.0).lh(24.0);
pub const NAME: TextStyle = TextStyle::new(13.0, 530.0).lh(16.0);
pub const NAME_REGULAR: TextStyle = TextStyle::new(13.0, 440.0).lh(16.0).tracking(-0.04);
pub const BODY: TextStyle = TextStyle::new(13.0, 440.0).lh(20.0);
pub const LINE: TextStyle = TextStyle::new(13.0, 440.0).lh(24.0);

pub fn show_page(host: &mut dyn SettingsHost, page: Page) {
    let was_confirm = matches!(host.settings_pages().accounts, providers::Accounts::Confirm(_));
    let _ = host.settings_pages_mut().accounts.step(providers::Event::Close);
    if was_confirm {
        host.on_overlay_closed(crate::PROVIDER_REMOVAL_OVERLAY_ID);
    }
    let _ = host.settings_pages_mut().shortcuts.capture.step(shortcuts::Event::Cancelled);
    host.settings_pages_mut().blur_fields();
    let key = host.settings_pages().server.key.clone();
    if page.per_server() && host.is_server_listed(&key) {
        host.switch_server(&key);
    }
    match &page {
        Page::Providers => host.sync_catalogs(None),
        Page::Models => {
            host.sync_catalogs(None);
            models_title::load(host);
        }
        Page::Extensions => {
            extensions::load(host);
        }
        Page::Appearance => {
            let fields = appearance::Fields::from(host.settings());
            host.settings_pages_mut().fonts = fields;
        }
        Page::Servers => servers::load(host),
        Page::AutoJb => auto_jb::load(host),
        Page::Ambience => ambience::load(host),
        Page::Background => background::load(host),
        Page::Pets => pets::load(host),
        Page::Automation => automation::load_all(host),
        Page::Warp => warp::load(host),
        Page::Worktrees => {
            host.settings_pages_mut().worktrees.filter = worktrees::Filter::All;
            worktrees::load(host);
        }
        Page::Project(dir, tab) => {
            let dir = dir.clone();
            project::load(host, &dir, *tab);
        }
        _ => {}
    }
    if host.settings_pages().page == Page::Appearance && page != Page::Appearance {
        theme_picker::dispose(host);
    }
    if host.settings_pages().page == Page::Models && page != Page::Models {
        models::cancel_reveal(host);
        host.settings_pages_mut().models_paint.reset();
    }
    if host.settings_pages().page == Page::About {
        host.settings_pages_mut().wordmark.activate(false);
        about::close_notices(host);
    }
    host.settings_pages_mut().page = page;
}

pub fn open_page(host: &mut dyn SettingsHost, page: Page, tx: &mut Tx) {
    tx.instant();
    tx.scroll_to_instant("settings", 0.0, 0.0);
    crate::search::leave(host);
    let about = page == Page::About;
    show_page(host, page);
    if about {
        host.settings_pages_mut().wordmark.activate(true);
    }
}

pub fn header(p: &Pal, title: &str, description: &str) -> El {
    header_with(p, title, description, None)
}

pub fn header_with(p: &Pal, title: &str, description: &str, actions: Option<El>) -> El {
    row()
        .key("settings-tab-header")
        .w_full()
        .gap(16.0)
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(4.0)
                .child(text(title.to_owned()).font(TITLE).color(p.text))
                .children((!description.is_empty()).then(|| text(description.to_owned()).font(DESCRIPTION).color(p.muted).w_full().wrap())),
        )
        .children(actions.map(|a| row().key("settings-tab-header-actions").h(20.0).gap(8.0).center_y().self_start().child(a)))
}

pub fn header_beside(p: &Pal, title: &str, description: &str, action: El) -> El {
    header(p, title, description).center_y().child(action)
}

pub fn section(p: &Pal, key: &str, title: Option<&str>, content: El) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .gap(16.0)
        .children(title.map(|t| text(t.to_owned()).font(NAME).color(p.text)))
        .child(content)
}

pub fn catalog(p: &Pal, key: &str, rows: Vec<El>) -> El {
    catalog_with(p, key, rows, true)
}

pub fn catalog_with(p: &Pal, key: &str, rows: Vec<El>, rules: bool) -> El {
    let n = rows.len();
    let mut list = col().key(key.to_owned()).w_full().px(16.0).radius(8.0).fill(p.layer1).box_shadow(Pal::ring_in(p.border_muted));
    for (at, r) in rows.into_iter().enumerate() {
        list = list.child(r);
        if rules && at + 1 < n {
            list = list.child(rule(0.5, p.border));
        }
    }
    list
}

pub fn page(p: &Pal, key: &str, header: El, body: El) -> El {
    page_with(p, key, header, body, false)
}

pub fn page_with(p: &Pal, key: &str, header: El, body: El, sectioned: bool) -> El {
    let fade = el()
        .key("settings-tab-header-fade")
        .pin(Some(0.0), None, Some(0.0), Some(-24.0))
        .h(24.0)
        .gradient(p.bg_base, p.bg_base.alpha(0.0));
    col()
        .key(key.to_owned())
        .w_full()
        .px(4.0)
        .child(
            col()
                .key("settings-tab-header-band")
                .w_full()
                .pt(if crate::compact() { 12.0 } else { 48.0 })
                .fill(p.bg_base.alpha(1.0))
                .sticky_top(0.0)
                .child(header)
                .child(fade),
        )
        .child(col().key(format!("{key}-body")).w_full().gap(32.0).pt(if sectioned { 32.0 } else { 24.0 }).pb(80.0).child(body))
}

pub fn select<H: SettingsHost + PopupHost + 'static>(
    s: &H,
    p: &Pal,
    key: &str,
    label: &str,
    options: Vec<(String, String)>,
    current: &str,
    pick: fn(&mut dyn SettingsHost, &str, &mut Tx),
) -> El {
    select_some(s, p, key, label, options.into_iter().map(|(id, title)| (id, title, true)).collect(), current, pick)
}

pub fn select_some<H: SettingsHost + PopupHost + 'static>(
    s: &H,
    p: &Pal,
    key: &str,
    label: &str,
    options: Vec<(String, String, bool)>,
    current: &str,
    pick: fn(&mut dyn SettingsHost, &str, &mut Tx),
) -> El {
    select_with_highlight(s, p, key, label, options, current, pick, None)
}

#[allow(clippy::too_many_arguments)]
pub fn select_preview<H: SettingsHost + PopupHost + 'static>(
    s: &H,
    p: &Pal,
    key: &str,
    label: &str,
    options: Vec<(String, String)>,
    current: &str,
    pick: fn(&mut dyn SettingsHost, &str, &mut Tx),
    highlight: fn(&mut dyn SettingsHost, &str),
) -> El {
    select_with_highlight(s, p, key, label, options.into_iter().map(|(id, title)| (id, title, true)).collect(), current, pick, Some(highlight))
}

#[allow(clippy::too_many_arguments)]
fn select_with_highlight<H: SettingsHost + PopupHost + 'static>(
    s: &H,
    p: &Pal,
    key: &str,
    label: &str,
    options: Vec<(String, String, bool)>,
    current: &str,
    pick: fn(&mut dyn SettingsHost, &str, &mut Tx),
    highlight: Option<fn(&mut dyn SettingsHost, &str)>,
) -> El {
    let shown = options.iter().find(|(id, _, _)| id == current).map_or_else(String::new, |(_, l, _)| l.clone());
    let anchor = format!("{key}-trigger");
    let label = label.to_owned();
    let current = current.to_owned();
    let open = s.popup().open_at(&anchor);
    let anchor_key = anchor.clone();
    Select::new(key.to_owned(), &[shown.as_str()])
        .current(Some(&shown))
        .label(label.clone())
        .open(open)
        .trigger(kit(p))
        .menu_button(anchor_key, move |s: &mut H, tx: &mut Tx| {
            let menu = Menu::picker_some(label.clone(), options.clone(), &current).gap(6.0);
            popup::open(s, menu, anchor.clone(), tx, move |s: &mut H, picked, tx| {
                if let Some(id) = picked {
                    tx.instant();
                    pick(s, id, tx);
                }
            });
            if let Some(cb) = highlight {
                popup::set_highlight(s, move |s: &mut H, id: &str| cb(s, id));
            }
        })
}

pub fn choice<H: SettingsHost + PopupHost + 'static, C: crate::Choice>(
    s: &H,
    p: &Pal,
    key: &str,
    label: &str,
    current: C,
    pick: fn(&mut dyn SettingsHost, &str, &mut Tx),
) -> El {
    select(s, p, key, label, C::ALL.iter().map(|c| (c.name().to_owned(), c.label().to_owned())).collect(), current.name(), pick)
}

fn clear_filter_field(s: &mut dyn SettingsHost, field: fn(&mut State) -> &mut TextEdit, tx: &mut Tx) {
    tx.instant();
    let e = field(s.settings_pages_mut());
    *e = TextEdit::new("");
    e.focused = true;
}

fn filter_field_escape(s: &mut dyn SettingsHost, field: fn(&mut State) -> &mut TextEdit, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key != Key::Escape {
        return false;
    }
    tx.instant();
    let e = field(s.settings_pages_mut());
    if !e.text.is_empty() {
        *e = TextEdit::new("");
        e.focused = true;
    } else {
        e.focused = false;
    }
    true
}

pub(crate) fn filter_page_key(s: &mut dyn SettingsHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Key::Text(t) = &ev.key else { return false };
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.logo || t.trim().is_empty() || tx.focused().is_some() {
        return false;
    }
    let st = s.settings_pages();
    let any_focused = st.search.focused || st.projects.filter.focused || st.shortcuts.filter.focused || st.find.query.focused;
    if any_focused || st.shortcuts.capture.recording().is_some() {
        return false;
    }
    let f = match st.page {
        Page::Models => &mut s.settings_pages_mut().search,
        Page::Projects if projects::searchable(s) => &mut s.settings_pages_mut().projects.filter,
        Page::Shortcuts => &mut s.settings_pages_mut().shortcuts.filter,
        _ => return false,
    };
    tx.instant();
    let text = format!("{}{t}", f.text);
    *f = TextEdit::new(&text);
    f.focused = true;
    true
}

pub fn filter_field<H: SettingsHost + 'static>(
    p: &Pal,
    key: &str,
    placeholder: &str,
    edit: &TextEdit,
    field: fn(&mut State) -> &mut TextEdit,
) -> El {
    let typed = !edit.text.is_empty();
    let clear = typed.then(|| {
        row()
            .key("clear")
            .role("button")
            .label_static(t!("common.clear"))
            .size(20.0, 20.0)
            .mr(-4.0)
            .center()
            .radius(4.0)
            .hover(p.hover)
            .press(p.pressed)
            .focus_inset(p)
            .on_press_tx(move |s: &mut H, tx: &mut Tx| clear_filter_field(s, field, tx))
            .child(icon(&ic::XMARK_SMALL, 16.0).color(p.icon_muted))
    });
    let mut box_el = row()
        .key(key.to_owned())
        .w_full()
        .h(36.0)
        .pr(8.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .fill(if edit.focused || typed { p.layer2 } else { p.search_bg })
        .hover(p.layer2)
        .child(el().pl(16.0).child(icon(&ic::MAGNIFYING_GLASS, 16.0).color(p.icon_muted)))
        .child(
            opencode_ui::style::field(edit, NAME_REGULAR)
                .key(format!("{key}-input"))
                .single_line()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .color(p.text)
                .placeholder(placeholder.to_owned(), p.faint)
                .caret(p.text, p.selection)
                .selection_style(p.field_selection)
                .label(placeholder.to_owned())
                .on_edit(move |s: &mut H| field(s.settings_pages_mut()))
                .on_input_change(|_: &mut H, tx: &mut Tx| tx.instant())
                .on_input_key(move |s: &mut H, ev, tx| filter_field_escape(s, field, ev, tx)),
        )
        .children(clear);
    if edit.focused {
        box_el = box_el.box_shadow(rune::Shadow { spread: 1.0, color: p.v2.border_focus, inset: true, ..rune::Shadow::default() });
    }
    el().w_full().px(1.0).child(box_el)
}

#[allow(clippy::too_many_arguments)]
pub fn text_field<H: SettingsHost + 'static>(
    p: &Pal,
    key: &str,
    label: &str,
    placeholder: &str,
    edit: &TextEdit,
    style: TextStyle,
    field: fn(&mut State) -> &mut TextEdit,
    change: fn(&mut dyn SettingsHost, &mut Tx),
) -> El {
    TextInput::new(edit)
        .placeholder(placeholder.to_owned())
        .label(label.to_owned())
        .width(if crate::rows_wrap() { None } else { Some(220.0) })
        .text_style(style)
        .height(28.0)
        .on_edit(move |s: &mut H| field(s.settings_pages_mut()))
        .on_change(move |s: &mut H, tx: &mut Tx| change(s, tx))
        .build(kit(p))
        .key(key.to_owned())
}

pub fn ghost_button<H: SettingsHost + 'static>(
    p: &Pal,
    key: &str,
    label: &str,
    glyph: Option<&'static Icon>,
    muted: bool,
    enabled: bool,
    press: impl Fn(&mut dyn SettingsHost, &mut Tx) + 'static,
) -> El {
    let b = ghost_face(p, key, label, glyph, muted, enabled, false);
    if !enabled {
        return b;
    }
    b.on_press_tx(move |s: &mut H, tx: &mut Tx| {
        tx.instant();
        press(s, tx);
    })
}

#[allow(clippy::too_many_arguments)]
pub fn ghost_menu_button<H: SettingsHost + PopupHost + 'static>(
    p: &Pal,
    key: &str,
    label: &str,
    glyph: Option<&'static Icon>,
    muted: bool,
    enabled: bool,
    open: bool,
    press: impl Fn(&mut H, &mut Tx) + 'static,
) -> El {
    let b = ghost_face(p, key, label, glyph, muted, enabled, open);
    if !enabled {
        return b;
    }
    b.menu_button(key.to_owned(), move |s: &mut H, tx: &mut Tx| {
        tx.instant();
        press(s, tx);
    })
}

fn ghost_face(p: &Pal, key: &str, label: &str, glyph: Option<&'static Icon>, muted: bool, enabled: bool, open: bool) -> El {
    let ink = if muted && !open { p.muted } else { p.text };
    let glyph_ink = if open { p.icon } else { p.icon_muted };
    let b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .h(28.0)
        .px(11.0)
        .gap(6.0)
        .center_y()
        .radius(6.0)
        .children(glyph.map(|g| icon(g, 16.0).color(glyph_ink)))
        .child(text(label.to_owned()).font(if muted { UI } else { UI_MED }.features("\"tnum\"")).color(ink));
    if !enabled {
        return b.disabled(true).opacity(0.5).hit().cursor(rune::Cursor::NotAllowed);
    }
    let b = b.focus_default(p);
    if open { b.fill(p.pressed) } else { b.hover(p.hover).press(p.pressed) }
}

pub fn no_results(p: &Pal, key: &str, query: &str) -> El {
    row().key(key.to_owned()).w_full().h(28.0).px(18.0).gap(4.0).center().children(no_results_words(p, query))
}

pub fn tab_no_results(p: &Pal, key: &str, query: &str) -> El {
    row().key(key.to_owned()).w_full().py(48.0).px(24.0).gap(4.0).center().children(no_results_words(p, query))
}

pub fn no_results_words(p: &Pal, query: &str) -> Vec<El> {
    let quoted = t!("settings.search.empty.query", query = query.trim());
    opencode_i18n::parts(t!("settings.search.empty"))
        .filter_map(|part| match part {
            opencode_i18n::Part::Text(words) => (!words.trim().is_empty()).then(|| text(words.trim().to_owned()).font(NAME_REGULAR).color(p.muted)),
            opencode_i18n::Part::Arg(_) => Some(text(quoted.clone()).font(NAME_REGULAR).color(p.text).truncate()),
        })
        .collect()
}

pub fn view<H: SettingsHost + PopupHost + 'static>(s: &H, p: &Pal) -> El {
    let page = &s.settings_pages().page;
    if page.per_server() && servers::inventory::selected(s).availability.pages_connection().is_none() {
        let (key, title, description) = match page {
            Page::Providers => ("settings-providers-page", t!("settings.providers.title"), t!("settings.providers.description")),
            Page::Models => ("settings-models-page", t!("settings.models.title"), t!("settings.models.description")),
            Page::Extensions => ("settings-extensions-page", t!("settings.tab.extensions"), t!("settings.extensions.description")),
            Page::Worktrees => ("settings-workspaces-page", t!("settings.tab.workspaces"), t!("settings.workspaces.description")),
            Page::Warp => ("settings-warp-page", t!("settings.warp.title"), t!("settings.warp.description")),
            _ => ("settings-projects-page", t!("settings.projects.title"), t!("settings.projects.description")),
        };
        return servers::unavailable::view(s, p, key, title, description);
    }
    match page {
        Page::Providers => providers::view(s, p),
        Page::Models => models::view(s, p),
        Page::Extensions => extensions::view(s, p),
        Page::Projects => projects::view(s, p),
        Page::Worktrees => worktrees::view(s, p),
        Page::General => general::view(s, p),
        Page::Appearance => appearance::view(s, p),
        Page::Notifications => notifications::view(s, p),
        Page::Shortcuts => shortcuts::view(s, p),
        Page::AutoJb => auto_jb::view(s, p),
        Page::Ambience => ambience::view(s, p),
        Page::Background => background::view(s, p),
        Page::Pets => pets::view(s, p),
        Page::Automation => automation::view(s, p),
        Page::Warp => warp::view(s, p),
        Page::Servers => servers::view(s, p),
        Page::Experimental => experimental::view(s, p),
        Page::About => about::view(s, p),
        Page::Plugin(id) => plugin_page(s, p, id),
        Page::Project(dir, tab) => project::view(s, p, dir, *tab),
    }
}

fn plugin_page(s: &dyn SettingsHost, p: &Pal, id: &str) -> El {
    let (title, description, body, actions) = s.plugin_page_view(p, id).unwrap_or_else(|| (id.to_owned(), String::new(), el(), None));
    page_with(p, &format!("settings-{}-page", id.rsplit('.').next().unwrap_or(id)), header_with(p, &title, &description, actions), body, true)
}

pub fn revealable(s: &dyn SettingsHost, p: &Pal, target: &str, inset: f32, row: El) -> El {
    revealed(p, crate::search::reveal_of(s, target), inset, row)
}

pub fn revealed(p: &Pal, lit: Option<bool>, inset: f32, row: El) -> El {
    let fade = rune::Curve::tween(1.8, rune::Easing::cubic(0.0, 0.0, 0.58, 1.0));
    let mark = el()
        .key("search-reveal")
        .pin(Some(-inset), Some(0.0), Some(-inset), Some(0.0))
        .radius(6.0)
        .fill(p.layer3)
        .opacity(if lit == Some(true) { 1.0 } else { 0.0 })
        .opacity_motion(if lit == Some(true) { rune::Anim::INSTANT } else { fade.into() });
    col().w_full().child(mark).child(row)
}

pub fn rows(s: &dyn SettingsHost, p: &Pal, inset: f32, rows: Vec<(&str, El)>) -> Vec<El> {
    rows.into_iter().map(|(target, r)| revealable(s, p, target, inset, r)).collect()
}