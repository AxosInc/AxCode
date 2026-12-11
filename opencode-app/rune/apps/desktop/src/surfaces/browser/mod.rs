
pub mod links;
#[cfg(not(target_arch = "wasm32"))]
mod activity;
#[cfg(not(target_arch = "wasm32"))]
pub mod app_icons;
#[cfg(not(target_arch = "wasm32"))]
pub mod comment;
#[cfg(not(target_arch = "wasm32"))]
mod comment_describe;
#[cfg(not(target_arch = "wasm32"))]
pub mod context_menu;
#[cfg(not(target_arch = "wasm32"))]
pub mod cookie_import;
#[cfg(not(target_arch = "wasm32"))]
mod keys;
#[cfg(not(target_arch = "wasm32"))]
pub mod extensions;
#[cfg(not(target_arch = "wasm32"))]
mod openers;
#[cfg(not(target_arch = "wasm32"))]
pub mod preview;
#[cfg(not(target_arch = "wasm32"))]
pub mod poll;
#[cfg(not(target_arch = "wasm32"))]
mod preview_pool;
#[cfg(not(target_arch = "wasm32"))]
pub mod prompts;
#[cfg(not(target_arch = "wasm32"))]
pub mod residency;
#[cfg(not(target_arch = "wasm32"))]
pub mod rpc;
#[cfg(not(target_arch = "wasm32"))]
mod scene;
#[cfg(not(target_arch = "wasm32"))]
pub mod view;
#[cfg(not(target_arch = "wasm32"))]
pub use prompts::BrowserFeature;
#[cfg(not(target_arch = "wasm32"))]
pub use rpc::BrowserRpcFeature;

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub const PLUGIN: &str = "browser";

#[cfg(target_arch = "wasm32")]
mod web {
    use rune::{Tx, Waker};

    use crate::App;
    use crate::panels::SessionPane;

    #[derive(Default)]
    pub struct BrowserHost;

    impl BrowserHost {
        pub fn set_color_scheme(&self, _: bool) {}
        pub fn set_display_hz(&self, _: f64) {}
    }

    #[derive(Default)]
    pub struct BrowserPane {
        pub host: BrowserHost,
    }

    impl App {
        pub fn browser_tab_external_url(&self, _: u64) -> Option<String> {
            None
        }

        pub fn external_url_allowed_for_session(&self, _: Option<&str>, _: &str) -> bool {
            true
        }

        pub fn open_browser_tab_externally(&mut self, _: u64, _: &mut Tx) {}

        pub fn setup_browser(&mut self, _: Waker) {}

        pub fn opens_as_page(&self, _: &str) -> bool {
            false
        }

        pub fn opens_as_page_for_session(&self, _: Option<&str>, _: &str) -> bool {
            false
        }

        pub fn can_preview_in_browser_for_session(&self, _: Option<&str>) -> bool {
            false
        }

        pub fn open_workspace_preview_tab(&mut self, _: &str, _: &str, _: Option<SessionPane>, _: bool) -> u64 {
            0
        }

        pub fn try_open_artifact_link(&mut self, _: &str, _: &str) -> bool {
            false
        }

        pub fn open_new_browser_tab_for_session(&mut self, _: Option<&str>, _: &str, _: Option<SessionPane>, _: bool) -> u64 {
            0
        }

        pub fn browser_links_enabled(&self) -> bool {
            false
        }

        pub fn browser_agent_pages_enabled(&self) -> bool {
            true
        }

        pub fn sync_visible_browser_tabs(&mut self) {}

        pub fn set_browser_window_minimized(&mut self, _: bool) {}

        pub fn close_browser_tabs_for_session(&mut self, _: &str) {}

        pub fn hibernate_browser_tabs_for_session(&mut self, _: &str) {}

        pub fn hibernate_orphaned_browser_tabs(&mut self) {}
    }
}

#[cfg(target_arch = "wasm32")]
pub use web::BrowserPane;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::collections::HashMap;
    use rune::time::Instant;

    use browser_pane::{BrowserHost, EngineStatus, bare_url};
    use rune::{Tx, Waker};

    use super::PLUGIN;
    use crate::App;
    use crate::panels::{SessionPane, panel_key, split_panel_key};

    pub struct PendingDevtools {
        pub done: rune_psychoscript::Completer,
        pub deadline: Instant,
        pub tab_id: u64,
        pub is_dialog: bool,
    }

    #[derive(Default)]
    pub struct BrowserPane {
        pub host: BrowserHost,
        pub session_tabs: HashMap<String, Vec<u64>>,
        pub devtools: HashMap<u64, PendingDevtools>,
        pub cookies: super::cookie_import::CookieJobs,
        pub app_icons: super::app_icons::AppIcons,
        pub site_permissions_version: u64,
        pub preview_errors: Option<(
            std::sync::mpsc::Sender<(u64, u64, String)>,
            std::sync::mpsc::Receiver<(u64, u64, String)>,
        )>,
        pub(crate) preview_bindings: HashMap<u64, super::preview::PreviewTabBinding>,
        pub(crate) next_preview_gen: u64,
        pub active_app_reviews: std::cell::RefCell<HashMap<u64, super::links::AppLinkReview>>,
        pub history: std::cell::RefCell<Option<browser_pane::history::HistoryStore>>,
        pub save_dialog_open: bool,
        pub unseen_tabs: std::collections::HashSet<u64>,
        pub closing_tabs: std::collections::HashSet<u64>,
        pub page_opened_tabs: std::collections::HashSet<u64>,
        pub openers: super::openers::TabOpeners,
        pub overlay: super::comment::BrowserOverlay,
        pub site_detailed: bool,
        pub shift_held: bool,
        pub visibility: super::poll::BrowserVisibilityState,
        pub panel_surfaces: std::cell::RefCell<HashMap<(String, String), Vec<u64>>>,
        pub(crate) proxy_wake_tried: HashMap<u64, String>,
    }

    pub use super::keys::claims_app_shortcut;

    pub fn external_url(url: &str) -> Option<&str> {
        browser_pane::destination_origin(url).map(|_| url.trim())
    }

    fn is_local_or_loopback_http_url(url: &str) -> bool {
        let Some(origin) = browser_pane::destination_origin(url) else { return false };
        let Some((_, authority)) = origin.split_once("://") else { return false };
        let host = if let Some(rest) = authority.strip_prefix('[') {
            rest.split(']').next().unwrap_or("")
        } else {
            authority.split(':').next().unwrap_or("")
        };
        browser_pane::policy::is_local_or_loopback_host(host)
    }

    impl App {
        pub fn browser_server_for_session(&self, sid: Option<&str>) -> opencode_kit::servers::ServerKey {
            if let Some(id) = sid {
                if let Some(k) = crate::servers::runtime::server_for_session(self, id) {
                    return k;
                }
                if let Some(k) = crate::surfaces::browser::rpc::server_for_session(self, id) {
                    return k;
                }
            }
            crate::servers::runtime::active(self).clone()
        }

        pub fn external_url_allowed_for_session(&self, sid: Option<&str>, url: &str) -> bool {
            let Some(clean) = external_url(url) else { return false };
            let remote = !self.browser_server_for_session(sid).is_sidecar();
            !(remote && is_local_or_loopback_http_url(clean))
        }

        pub fn external_url_allowed_for_tab(&self, id: u64, url: &str) -> bool {
            let Some(clean) = external_url(url) else { return false };
            let sid = self.browser_tab_session(id).map(str::to_owned);
            let remote = self
                .workspace_panes
                .browser
                .host
                .tab(id)
                .is_some_and(|t| matches!(t.context, browser_pane::ContextKind::RemoteServer { .. }))
                || !self.browser_server_for_session(sid.as_deref()).is_sidecar();
            !(remote && is_local_or_loopback_http_url(clean))
        }

        pub fn browser_tab_external_url(&self, id: u64) -> Option<String> {
            let url = self.workspace_panes.browser.host.tab(id)?.url.clone();
            self.external_url_allowed_for_tab(id, &url).then(|| url.trim().to_owned())
        }

        pub fn open_browser_tab_externally(&mut self, id: u64, tx: &mut Tx) {
            if let Some(url) = self.browser_tab_external_url(id) {
                crate::open_in::open_external(tx, &url);
            }
        }

        pub fn setup_browser(&mut self, waker: Waker) {
            self.workspace_panes.browser.overlay.set_waker(waker.clone());
            self.workspace_panes.browser.host.set_waker(waker);
            self.workspace_panes.browser.host.set_shell_shortcut(claims_app_shortcut);
            self.workspace_panes.browser.host.set_keep_engine(true);
            if self.persists() {
                self.workspace_panes.browser.host.remember_site_zoom(browser_pane::ZoomStore {
                    read: Box::new(|| crate::storage::text("plugin.browser", "rune.siteZoom").map(|t| t.to_string())),
                    write: Box::new(|levels| crate::storage::set("plugin.browser", "rune.siteZoom", levels)),
                });
                self.workspace_panes.browser.host.remember_site_permissions(browser_pane::PermissionStore {
                    read: Box::new(|| crate::storage::text("plugin.browser", "rune.sitePermissions").map(|t| t.to_string())),
                    write: Box::new(|json| {
                        crate::storage::set("plugin.browser", "rune.sitePermissions", json);
                        crate::plugin_host::services::store::store_changed("browser", "rune.sitePermissions");
                    }),
                });
                self.workspace_panes.browser.site_permissions_version =
                    crate::plugin_host::services::store::store_version("browser", "rune.sitePermissions");
            }
        }

        pub fn browser_links_enabled(&self) -> bool {
            crate::storage::text("plugin.browser", "preferences")
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
                .and_then(|v| v.get("links").and_then(serde_json::Value::as_bool))
                .unwrap_or(true)
        }

        pub fn browser_agent_pages_enabled(&self) -> bool {
            crate::storage::text("plugin.browser", "preferences")
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
                .and_then(|v| v.get("agentPages").and_then(serde_json::Value::as_bool))
                .unwrap_or(true)
        }

        pub(crate) fn browser_unsupported(&self) -> bool {
            !self.use_mock_browser() && matches!(
                self.workspace_panes.browser.host.status(),
                EngineStatus::Unsupported | EngineStatus::Failed(browser_pane::Failure { fault: browser_pane::Fault::NotPublished, .. })
            )
        }

        pub(crate) fn use_mock_browser(&self) -> bool {
            (crate::headless() || self.fixture_run.stage.is_some())
                && !self.workspace_panes.browser.host.has_socket_override()
                && std::env::var_os("OPENCODE_BROWSER_LIVE_TEST").as_deref() != Some(std::ffi::OsStr::new("1"))
        }

        pub fn browser_plugin_ready(&self) -> bool {
            !self.browser_unsupported()
                && !self.narrow()
                && self.plugins.plugin_available(PLUGIN)
        }

        pub fn opens_as_page(&self, path: &str) -> bool {
            browser_pane::policy::preview::is_html_path(path)
                && self.browser_plugin_ready()
                && self.browser_preview_supported()
        }

        pub fn opens_as_page_for_session(&self, sid: Option<&str>, path: &str) -> bool {
            self.opens_as_page(path) && self.browser_offers_workspace(sid)
        }

        pub fn can_preview_in_browser_for_session(&self, sid: Option<&str>) -> bool {
            self.browser_plugin_ready()
                && self.browser_preview_supported()
                && self.browser_offers_workspace(sid)
        }

        pub fn active_browser_tab_id(&self) -> Option<u64> {
            self.strip_browser_tab(self.panel_session_id()?)
        }

        pub fn shown_browser_tab_for_session(&self, sid: &str) -> Option<u64> {
            self.strip_browser_tab(self.panel_root(sid))
        }

        pub fn active_browser_tab_for_session(&self, sid: &str) -> Option<u64> {
            self.shown_browser_tab_for_session(sid).filter(|&id| self.browser_tab_session(id) == Some(sid))
        }

        fn strip_browser_tab(&self, sid: &str) -> Option<u64> {
            let side = self.kernel.slots.get(&crate::panels::SIDE);
            let st = side.sessions.get(sid)?;
            let act = st.tab_state.tabs.active.as_deref()?;
            let (plugin, tid) = split_panel_key(act)?;
            if plugin != PLUGIN {
                return None;
            }
            let pane = crate::panels::tabs::session_tab_pane(&st.tab_state.tabs, act);
            if side.adding.iter().any(|n| n.session_id == sid && n.pane == pane && n.over.as_deref() == Some(act)) {
                return None;
            }
            tid.parse::<u64>().ok()
        }

        pub fn default_browser_tab_for_session(&self, sid: &str) -> Option<u64> {
            self.active_browser_tab_for_session(sid)
                .or_else(|| self.workspace_panes.browser.session_tabs.get(sid)?.iter().rev().copied().find(|&id| self.workspace_panes.browser.host.tab(id).is_some()))
                .or_else(|| self.workspace_panes.browser.host.focused_tab_id().filter(|&id| !crate::plugin_host::native::embeds::is_embed_tab(self, id)))
        }

        pub fn focused_browser_pane(&self, field: bool) -> Option<SessionPane> {
            if self.composer.focused {
                return None;
            }
            let sid = self.panel_session_id()?;
            let key = panel_key(PLUGIN, &self.active_browser_tab_id()?.to_string());
            let side = self.kernel.slots.get(&crate::panels::SIDE);
            let st = side.sessions.get(sid)?;
            let pane = crate::panels::tabs::session_tab_pane(&st.tab_state.tabs, &key);
            let in_pane = side.focus.is_focused() && side.active_pane_focus == pane;
            (field || in_pane).then_some(pane)
        }

        pub fn focus_browser_page(&mut self, id: u64) {
            self.workspace_panes.browser.host.close_extension_popup();
            let Some(sid) = self.browser_tab_session(id).map(|owner| self.panel_root(owner).to_owned()) else { return };
            let key = panel_key(PLUGIN, &id.to_string());
            let side = self.kernel.slots.get_mut(&crate::panels::SIDE);
            let Some(st) = side.sessions.get(&sid) else { return };
            side.active_pane_focus = crate::panels::tabs::session_tab_pane(&st.tab_state.tabs, &key);
            side.focus.focus();
            self.composer.focused = false;
        }

        pub fn browser_file_roots(&self, sid: Option<&str>) -> Vec<String> {
            if !self.session_server_is_local(sid) {
                return Vec::new();
            }
            let Some(id) = sid else {
                return Vec::new();
            };
            let dir = self.link_directory(id);
            self.pinned_sidecar_root(&dir).into_iter().collect()
        }

        pub fn browser_context_for_session(&self, sid: Option<&str>) -> browser_pane::ContextKind {
            let server = self.browser_server_for_session(sid);
            let same_machine = server.is_sidecar()
                && if server == *crate::servers::runtime::active(self) {
                    match &*self.source {
                        crate::Source::Live { server: live, .. } => live.is_local(),
                        crate::Source::Fixture => true,
                    }
                } else {
                    crate::servers::runtime::own_server().is_none_or(|own| own.is_local())
                };
            if same_machine {
                browser_pane::ContextKind::Default
            } else {
                let id = server.as_str();
                browser_pane::ContextKind::RemoteServer {
                    server_id: id.to_owned(),
                    proxy: self.workspace_panes.browser.host.remote_proxy(id).cloned(),
                }
            }
        }

        pub fn default_browser_context(&self) -> browser_pane::ContextKind {
            self.browser_context_for_session(None)
        }

        pub fn browser_context_for_opener(
            &self,
            opener_tab_id: u64,
        ) -> Option<(Option<browser_pane::TabDriver>, browser_pane::ContextKind)> {
            let t = self.workspace_panes.browser.host.tab(opener_tab_id)?;
            let ctx = match &t.context {
                browser_pane::ContextKind::RemoteServer { server_id, proxy } => {
                    let sid = server_id.trim();
                    browser_pane::ContextKind::RemoteServer {
                        server_id: sid.to_owned(),
                        proxy: self
                            .workspace_panes
                            .browser
                            .host
                            .remote_proxy(sid)
                            .cloned()
                            .or_else(|| proxy.clone()),
                    }
                }
                browser_pane::ContextKind::Preview { .. }
                | browser_pane::ContextKind::Artifact { .. }
                | browser_pane::ContextKind::Private => browser_pane::ContextKind::Private,
                browser_pane::ContextKind::Default => {
                    if t.preview.is_some() {
                        browser_pane::ContextKind::Private
                    } else {
                        browser_pane::ContextKind::Default
                    }
                }
            };
            let driver = if t.prompts.agent_driven {
                Some(t.prompts.driver.clone().unwrap_or(browser_pane::TabDriver::Agent))
            } else {
                None
            };
            Some((driver, ctx))
        }

        pub fn open_new_browser_tab(&mut self, url: &str) -> u64 {
            self.open_new_browser_tab_in(url, None)
        }

        pub fn open_new_browser_tab_in(&mut self, url: &str, target_pane: Option<SessionPane>) -> u64 {
            let sid = self.active_session_id().map(str::to_owned);
            self.open_new_browser_tab_for_session(sid.as_deref(), url, target_pane, true)
        }

        pub fn open_new_browser_tab_for_session(&mut self, sid: Option<&str>, url: &str, target_pane: Option<SessionPane>, steal_focus: bool) -> u64 {
            self.open_new_browser_tab_for_session_with(sid, url, target_pane, steal_focus, false)
        }

        pub fn open_new_browser_tab_for_session_with(
            &mut self,
            sid: Option<&str>,
            url: &str,
            target_pane: Option<SessionPane>,
            steal_focus: bool,
            from_address: bool,
        ) -> u64 {
            let context = self.browser_context_for_session(sid);
            self.open_new_browser_tab_with_context(sid, url, target_pane, steal_focus, from_address, context, None)
        }

        pub fn open_new_agent_browser_tab_for_session(
            &mut self,
            sid: Option<&str>,
            url: &str,
            target_pane: Option<SessionPane>,
            steal_focus: bool,
        ) -> u64 {
            self.open_new_controlled_browser_tab_for_session(
                sid,
                url,
                target_pane,
                steal_focus,
                browser_pane::TabDriver::Agent,
            )
        }

        pub fn open_new_controlled_browser_tab_for_session(
            &mut self,
            sid: Option<&str>,
            url: &str,
            target_pane: Option<SessionPane>,
            steal_focus: bool,
            driver: browser_pane::TabDriver,
        ) -> u64 {
            let context = self.browser_context_for_session(sid);
            self.open_new_browser_tab_with_context(sid, url, target_pane, steal_focus, false, context, Some(driver))
        }

        #[allow(clippy::too_many_arguments)]
        pub fn open_new_browser_tab_with_context(
            &mut self,
            sid: Option<&str>,
            url: &str,
            target_pane: Option<SessionPane>,
            steal_focus: bool,
            from_address: bool,
            context: browser_pane::ContextKind,
            driver: Option<browser_pane::TabDriver>,
        ) -> u64 {
            let agent_driven = driver.is_some();
            let candidate = if from_address {
                browser_pane::resolve_address(url)
            } else {
                browser_pane::with_scheme(url)
            };
            match self.resolve_preview_target(sid, &candidate, agent_driven) {
                super::preview::PreviewTarget::Preview { display_url, spec } => {
                    return self.open_resolved_preview_tab(
                        sid,
                        &display_url,
                        spec,
                        target_pane,
                        steal_focus,
                        driver,
                    );
                }
                super::preview::PreviewTarget::Refused(code) => {
                    let id = self.open_refused_browser_tab(sid, code, target_pane, steal_focus);
                    if let Some(driver) = driver {
                        self.workspace_panes.browser.host.set_tab_driver(id, driver);
                    }
                    return id;
                }
                super::preview::PreviewTarget::NotPreview => {}
            }
            let roots: Vec<String> = Vec::new();
            let id = if self.use_mock_browser() {
                let refused = browser_pane::refusal(&candidate, &roots);
                let resolved = if refused.is_some() { "about:blank".into() } else { candidate };
                let title = if resolved == "about:blank" { String::new() } else { bare_url(&resolved) };
                let id = self.workspace_panes.browser.host.insert_mock_tab(&resolved, &title, EngineStatus::Ready);
                self.workspace_panes.browser.host.set_mock_history(id, false, false);
                if let Some(why) = refused {
                    self.workspace_panes.browser.host.set_mock_refusal(id, why.code());
                }
                id
            } else {
                if !agent_driven && matches!(context, browser_pane::ContextKind::RemoteServer { .. }) {
                    super::rpc::grant_remote_navigation(self, sid, &candidate);
                }
                self.workspace_panes
                    .browser
                    .host
                    .open_tab_with_context(url, roots, context, from_address, agent_driven)
            };
            let is_agent = matches!(driver, Some(browser_pane::TabDriver::Agent));
            if let Some(driver) = driver {
                self.workspace_panes.browser.host.set_tab_driver(id, driver);
            }
            self.attach_browser_tab_to_session(sid, id, target_pane, steal_focus);
            if is_agent {
                self.mark_browser_tab_unseen(id);
            }
            id
        }

        pub fn navigate_browser_tab(&mut self, id: u64, url: &str) {
            self.navigate_browser_tab_with_agent(id, url, false);
        }

        pub fn navigate_browser_tab_with_agent(&mut self, id: u64, url: &str, agent: bool) {
            self.workspace_panes.browser.proxy_wake_tried.remove(&id);
            if !agent {
                self.note_browser_addressed(id);
                crate::plugin_host::services::browser_contract::revoke_tab(self, id);
            }
            let sid = self.browser_tab_session(id).map(str::to_owned);
            let resolved = browser_pane::resolve_address(url);
            match self.resolve_preview_target(sid.as_deref(), &resolved, agent) {
                super::preview::PreviewTarget::Preview { display_url, spec } => {
                    self.reopen_resolved_preview_tab(id, sid.as_deref(), &display_url, spec);
                    return;
                }
                super::preview::PreviewTarget::Refused(code) => {
                    self.workspace_panes.browser.host.set_mock_refusal(id, code);
                    return;
                }
                super::preview::PreviewTarget::NotPreview => {}
            }
            let was_preview = self
                .workspace_panes
                .browser
                .host
                .tab(id)
                .is_some_and(|t| t.preview.is_some());
            if self.use_mock_browser() {
                if let Some(why) = browser_pane::refusal(&resolved, &[]) {
                    self.workspace_panes.browser.host.set_mock_refusal(id, why.code());
                    return;
                }
                if was_preview {
                    self.revoke_preview_binding(id);
                    self.workspace_panes.browser.host.set_mock_preview_clear(id);
                }
                let title = if resolved == "about:blank" { String::new() } else { bare_url(&resolved) };
                self.workspace_panes.browser.host.set_mock_page(id, &resolved, &title);
                return;
            }
            if was_preview {
                if let Some(why) = browser_pane::refusal(&resolved, &[]) {
                    self.workspace_panes.browser.host.set_mock_refusal(id, why.code());
                    return;
                }
                self.revoke_preview_binding(id);
                let ctx = self.browser_context_for_session(sid.as_deref());
                if !agent && matches!(ctx, browser_pane::ContextKind::RemoteServer { .. }) {
                    super::rpc::grant_remote_navigation(self, sid.as_deref(), &resolved);
                }
                self.workspace_panes.browser.host.reopen_tab_as_web(id, &resolved, ctx);
                return;
            }
            let hibernated_ctx = self
                .workspace_panes
                .browser
                .host
                .tab(id)
                .and_then(|t| t.residency().is_hibernated().then(|| t.context.clone()));
            if let Some(ctx) = hibernated_ctx {
                if !agent && matches!(ctx, browser_pane::ContextKind::RemoteServer { .. }) {
                    super::rpc::grant_remote_navigation(self, sid.as_deref(), &resolved);
                }
                let focused = !agent && self.active_browser_tab_id() == Some(id);
                self.wake_browser_tab_to_url(id, &resolved, ctx, focused);
                return;
            }
            if !agent
                && self
                    .workspace_panes
                    .browser
                    .host
                    .tab(id)
                    .is_some_and(|t| matches!(t.context, browser_pane::ContextKind::RemoteServer { .. }))
            {
                super::rpc::grant_remote_navigation(self, sid.as_deref(), &resolved);
            }
            self.workspace_panes.browser.host.navigate_with_policy(id, &resolved, false);
        }

        pub fn register_existing_browser_tab(&mut self, id: u64) {
            if let Some(sid) = self.active_session_id().map(str::to_owned) {
                self.register_existing_browser_tab_for_session(&sid, id, true);
            }
        }

        pub fn register_existing_browser_tab_for_session(&mut self, sid: &str, id: u64, steal_focus: bool) {
            let vec = self.workspace_panes.browser.session_tabs.entry(sid.to_owned()).or_default();
            if !vec.contains(&id) {
                vec.push(id);
            }
            let key = panel_key(PLUGIN, &id.to_string());
            if steal_focus {
                self.open_side_tab_for_session(sid, &key, None, false, false);
            } else {
                self.keeping_keyboard(|s| s.open_side_tab_for_session(sid, &key, None, false, false));
            }
        }

        pub fn browser_tab_session(&self, id: u64) -> Option<&str> {
            self.workspace_panes.browser.session_tabs.iter().find(|(_, ids)| ids.contains(&id)).map(|(sid, _)| sid.as_str())
        }

        pub fn close_browser_tab_for_session(&mut self, sid: &str, id: u64, tx: &mut Tx) {
            let (composer, side) = (self.composer.focused, self.kernel.slots.get(&crate::panels::SIDE).focus.mode());
            let key = panel_key(PLUGIN, &id.to_string());
            let routed = self.panel_shows(sid);
            if routed {
                self.close_side_tab(&key, tx);
            } else {
                let st = self.session_side_mut(sid);
                st.tab_state = crate::panels::tabs::close_session_tab(&st.tab_state, &key);
                if st.tab_state.tabs.all.is_empty() {
                    st.visibility.step(false);
                }
            }
            self.forget_browser_tab(id);
            self.composer.focused = composer;
            if routed && side.is_focused() && !self.side_open() {
                let s = self.kernel.slots.get_mut(&crate::panels::SIDE);
                s.focus.blur();
                s.close_guard.step(crate::panels::CloseTabGuardEvent::Emptied);
            } else {
                self.kernel.slots.get_mut(&crate::panels::SIDE).focus.restore(side);
            }
        }

        pub fn forget_browser_tab(&mut self, id: u64) {
            self.workspace_panes.browser.proxy_wake_tried.remove(&id);
            self.prune_panel_surface_tab(id);
            self.forget_tab_marks(id);
            self.workspace_panes.browser.active_app_reviews.borrow_mut().remove(&id);
            self.workspace_panes.browser.openers.on_close(id);
            crate::plugin_host::services::browser_contract::revoke_tab(self, id);
            self.revoke_preview_binding(id);
            for ids in self.workspace_panes.browser.session_tabs.values_mut() {
                ids.retain(|&x| x != id);
            }
            if self.workspace_panes.browser.host.tab(id).is_some() {
                self.workspace_panes.browser.host.close_tab(id);
            }
        }

        pub fn start_browser_install(&mut self) {
            self.workspace_panes.browser.host.start_install();
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::{BrowserPane, PendingDevtools, claims_app_shortcut};