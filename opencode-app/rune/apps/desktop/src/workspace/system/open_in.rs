
#[cfg(not(target_arch = "wasm32"))]
pub use opencode_feature_open_in::*;

#[cfg(not(target_arch = "wasm32"))]
use opencode_kernel::{Feature, KernelBuilder, Slot};
#[cfg(not(target_arch = "wasm32"))]
use rune::{Align, Anim, PointerPress, el, icon, row};
use rune::{El, Tx};
#[cfg(not(target_arch = "wasm32"))]
use rune_kit::Loader;
#[cfg(not(target_arch = "wasm32"))]
use rune_theme_opencode::icons as ic;
#[cfg(not(target_arch = "wasm32"))]
use serde_json::Value;

use crate::App;
use crate::palette::Pal;
#[cfg(not(target_arch = "wasm32"))]
use crate::palette::kit;
#[cfg(not(target_arch = "wasm32"))]
use crate::popup::{self, Item, Menu, MenuButton as _};

#[cfg(target_arch = "wasm32")]
pub const FINDER: &str = "finder";

#[cfg(target_arch = "wasm32")]
pub fn open_external(tx: &mut Tx, url: &str) -> bool {
    let trimmed = url.trim();
    if !browser_policy::is_safe_os_external_url(trimmed) {
        return false;
    }
    harness_log::open_url(tx, trimmed)
}

#[cfg(target_arch = "wasm32")]
pub fn finder_label(_: &App) -> &'static str {
    ""
}

#[cfg(target_arch = "wasm32")]
pub fn drag_item(_: &App, _: &str) -> Option<rune::DragItem> {
    None
}

#[cfg(target_arch = "wasm32")]
pub fn pick(_: &mut App, _: &str, _: &str, _: bool, _: &mut Tx) {}

#[cfg(target_arch = "wasm32")]
pub fn open_current(_: &mut App, _: &str, _: bool, _: bool) {}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) static OPEN_IN: Slot<OpenIn> = Slot::new();

#[cfg(not(target_arch = "wasm32"))]
impl OpenInHost for App {
    fn open_in(&self) -> &OpenIn {
        self.kernel.slots.get(&OPEN_IN)
    }

    fn open_in_mut(&mut self) -> &mut OpenIn {
        self.kernel.slots.get_mut(&OPEN_IN)
    }

    fn is_local_server(&self) -> bool {
        match &*self.source {
            crate::Source::Live { server, .. } => server.is_local(),
            crate::Source::Fixture => true,
        }
    }

    fn active_session_directory(&self) -> Option<&str> {
        Some(self.session(self.active_session_id()?)?.directory.as_str())
    }

    fn active_session_physical_directory(&self) -> Option<String> {
        let dir = self.active_session_directory()?;
        self.pinned_local_root(dir)
    }

    fn read_json(&self, ns: &str, key: &str) -> Option<Value> {
        crate::storage::json(ns, key)
    }

    fn write_json(&self, ns: &str, key: &str, val: &Value) {
        crate::storage::set_json(ns, key, val);
    }
}

pub(crate) fn current_info(s: &App) -> Option<(&'static str, &'static str, bool)> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let open_in = s.kernel.slots.get(&OPEN_IN);
        Some((open_in.current_label(), icon_of(open_in.current()), open_in.busy()))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = s;
        None
    }
}

pub(crate) fn current_non_finder(s: &App) -> Option<(String, &'static str)> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if !s.can_open_in() {
            return None;
        }
        let open_in = s.kernel.slots.get(&OPEN_IN);
        let id = open_in.current();
        (id != FINDER).then(|| (id.to_owned(), open_in.current_label()))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = s;
        None
    }
}

pub(crate) fn apps_for_plugin(s: &App) -> Vec<(&'static str, &'static str)> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if s.can_open_in() { s.kernel.slots.get(&OPEN_IN).options() } else { Vec::new() }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = s;
        Vec::new()
    }
}

pub(crate) fn reveal_abs(s: &mut App, abs_path: String) {
    #[cfg(not(target_arch = "wasm32"))]
    s.kernel.slots.get_mut(&OPEN_IN).reveal_local(abs_path);
    #[cfg(target_arch = "wasm32")]
    let _ = (s, abs_path);
}

impl App {
    pub fn can_open_in(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            can_open(self)
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }

    pub fn can_reveal_outside(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            can_reveal(self)
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }

    pub fn pinned_local_root(&self, raw_dir: &str) -> Option<String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if !self.can_reveal_outside() || raw_dir.is_empty() {
                return None;
            }
            self.pinned_sidecar_root(raw_dir)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = raw_dir;
            None
        }
    }

    pub fn pinned_sidecar_root_status(&self, raw_dir: &str) -> browser_policy::LocalWorkspaceRoot {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if raw_dir.is_empty() {
                return browser_policy::LocalWorkspaceRoot::Unsafe;
            }
            let home = (!self.home.is_empty()).then_some(self.home.as_str());
            opencode_feature_open_in::pinned_local_root_status(raw_dir, home)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = raw_dir;
            browser_policy::LocalWorkspaceRoot::Unsafe
        }
    }

    pub fn pinned_sidecar_root(&self, raw_dir: &str) -> Option<String> {
        match self.pinned_sidecar_root_status(raw_dir) {
            browser_policy::LocalWorkspaceRoot::Safe(path) => Some(path),
            _ => None,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn broad_workspace_refusal(&self, sid: Option<&str>) -> Option<browser_policy::Refusal> {
        let dir = self.link_directory(sid?);
        if dir.is_empty() {
            return None;
        }
        use browser_policy::{LocalWorkspaceRoot, Refusal, WorkspaceRootSafety};
        if self.session_server_is_local(sid) {
            match self.pinned_sidecar_root_status(&dir) {
                LocalWorkspaceRoot::Home => Some(Refusal::HomeWorkspace),
                LocalWorkspaceRoot::Broad => Some(Refusal::BroadWorkspace),
                _ => None,
            }
        } else {
            match browser_policy::classify_workspace_root(&dir, None) {
                WorkspaceRootSafety::Home => Some(Refusal::HomeWorkspace),
                WorkspaceRootSafety::Broad => Some(Refusal::BroadWorkspace),
                _ => None,
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn broad_workspace_refusal_for_path(
        &self,
        sid: Option<&str>,
        target: &str,
    ) -> Option<browser_policy::Refusal> {
        let broad = self.broad_workspace_refusal(sid)?;
        let dir = self.link_directory(sid?);
        if browser_policy::path_within_root_lex(target, &dir) {
            return Some(broad);
        }
        if matches!(broad, browser_policy::Refusal::HomeWorkspace)
            && let Some(h) = self.home_dir_opt()
            && (browser_policy::path_within_root_lex(target, h)
                || browser_policy::resolve_local_home(h)
                    .is_some_and(|ch| browser_policy::path_within_root_lex(target, &ch)))
        {
            return Some(broad);
        }
        None
    }

    pub fn load_open_in(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        load(self);
    }

    pub fn open_in_path(&self, rel: &str) -> Option<String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            resolve_path(self, rel)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let dir = self.session(self.active_session_id()?)?.directory.as_str();
            Some(if dir.is_empty() {
                rel.to_owned()
            } else if rel.is_empty() {
                dir.to_owned()
            } else {
                format!("{}/{rel}", dir.trim_end_matches(['/', '\\']))
            })
        }
    }

    pub fn open_in_app(&mut self, app: &str, rel: &str, remember: bool) {
        #[cfg(not(target_arch = "wasm32"))]
        open_app(self, app, rel, remember);
        #[cfg(target_arch = "wasm32")]
        let _ = (app, rel, remember);
    }

    pub fn open_in_app_as(&mut self, app: &str, rel: &str, remember: bool, reveal: bool) {
        #[cfg(not(target_arch = "wasm32"))]
        open_app_as(self, app, rel, remember, reveal);
        #[cfg(target_arch = "wasm32")]
        let _ = (app, rel, remember, reveal);
    }

    pub fn open_in_at(&mut self, app: &str, path: &str) {
        #[cfg(not(target_arch = "wasm32"))]
        open_at(self, app, path);
        #[cfg(target_arch = "wasm32")]
        let _ = (app, path);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn poll_open_in(&mut self) -> bool {
        poll(self)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn menu(s: &App, with_current: bool) -> Menu {
    let apps = menu_options(s, with_current)
        .into_iter()
        .map(|opt| Item::new(opt.item_id, opt.label).app_icon(opt.icon).checked(opt.checked));
    Menu::new(opencode_i18n::t!("plugin.file.open.in"))
        .min_width(160.0)
        .group(opencode_i18n::t!("plugin.file.open.in"))
        .items(apps)
        .separator()
        .item(Item::new("copy", opencode_i18n::t!("plugin.file.open.copyPath")).weak_icon(&ic::COPY))
}

pub fn context(row: El, rel: String) -> El {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let dragged = rel.clone();
        row.drag_out(move |s: &App| drag_item(s, &dragged))
            .on_secondary_press(move |s: &mut App, press: PointerPress, tx: &mut Tx| {
                if !s.can_open_in() {
                    return;
                }
                let rel = rel.clone();
                tx.instant();
                popup::open(s, menu(s, false), press, tx, move |s: &mut App, picked, tx| {
                    tx.instant();
                    if let Some(id) = picked {
                        pick(s, &rel, id, true, tx);
                    }
                });
            })
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = rel;
        row
    }
}

pub fn button(s: &App, p: &Pal, key: &'static str, rel: &str) -> Option<El> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (s, p, key, rel);
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if !s.can_open_in() || crate::files::data::is_outside(rel) {
            return None;
        }
        let label = s.kernel.slots.get(&OPEN_IN).current_label();
        let (rel_main, rel_menu) = (rel.to_owned(), rel.to_owned());
        let busy = s.kernel.slots.get(&OPEN_IN).busy();
        let chevron_key = format!("{key}-menu");
        let anchor = chevron_key.clone();
        let mark = match rune_theme_opencode::app_icons::named(icon_of(s.kernel.slots.get(&OPEN_IN).current()), p.dark) {
            _ if busy => Loader::new().size(14.0).build(kit(p)),
            Some(glyph) => icon(glyph, 16.0),
            None => el().size(16.0, 16.0),
        };
        let main = el()
            .key(format!("{key}-run"))
            .size(28.0, 28.0)
            .center()
            .hover(p.hover)
            .press(p.pressed)
            .hover_motion(Anim::INSTANT, Anim::INSTANT)
            .role("button")
            .label(opencode_i18n::t!("plugin.file.open.ariaLabel", app = label))
            .help(opencode_i18n::t!("plugin.file.open.ariaLabel", app = label))
            .layer_opacity(if busy { 0.5 } else { 1.0 })
            .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                tx.instant();
                open_current(s, &rel_main, false, false);
            })
            .child(mark);
        let main = opencode_ui::focus::split_half(main, p, 6.0, false);
        let open = s.popup.open_at(&chevron_key);
        let menu_anchor = chevron_key.clone();
        let chev = el()
            .key(chevron_key)
            .size(20.0, 28.0)
            .center()
            .fill(if open { p.pressed } else { rune::Color::TRANSPARENT })
            .hover(if open { rune::Color::TRANSPARENT } else { p.hover })
            .press(if open { rune::Color::TRANSPARENT } else { p.pressed })
            .hover_motion(Anim::INSTANT, Anim::INSTANT)
            .role("button")
            .label_static(opencode_i18n::t!("plugin.file.open.menu"))
            .expanded(open)
            .layer_opacity(if busy { 0.5 } else { 1.0 })
            .menu_button(menu_anchor, move |s: &mut App, tx: &mut Tx| {
                if s.kernel.slots.get(&OPEN_IN).busy() {
                    return;
                }
                let rel = rel_menu.clone();
                tx.instant();
                popup::open(s, menu(s, true).align(Align::End), anchor.clone(), tx, move |s: &mut App, picked, tx| {
                    tx.instant();
                    if let Some(id) = picked {
                        pick(s, &rel, id, false, tx);
                    }
                });
            })
            .child(icon(&ic::CHEVRON_DOWN, 14.0).color(p.icon));
        let chev = if open { chev } else { chev.help(opencode_i18n::t!("plugin.file.open.menu")) };
        let chev = opencode_ui::focus::split_half(chev, p, 6.0, true);
        Some(
            row()
                .key(key)
                .h(28.0)
                .radius(6.0)
                .clip_rounded(6.0)
                .box_shadow(rune::Shadow { spread: 1.0, color: p.border_muted, inset: true, ..rune::Shadow::default() })
                .center_y()
                .child(main)
                .child(chev),
        )
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct OpenInFeature;

#[cfg(not(target_arch = "wasm32"))]
impl Feature<App> for OpenInFeature {
    fn id(&self) -> &'static str {
        "feature.open_in"
    }

    fn register(&self, builder: &mut KernelBuilder<App>) {
        builder.register_slot(&OPEN_IN);
        builder.add_setup("open_in.waker", |s, w| s.kernel.slots.get_mut(&OPEN_IN).set_waker(w));
        builder
            .schedule(crate::tick::stage::INGEST_PAGES, "open_in.poll", |s, _, _| poll(s))
            .after("inbox.sends");
    }
}