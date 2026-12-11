
use opencode_plugin_runtime::js::HostCtx;

use super::super::super::commands::{current_tool_caller, current_tool_scope};
use super::super::vmx_of;
use crate::App;

#[derive(Clone, Debug)]
pub(super) struct TabScope {
    pub is_builtin_browser: bool,
    pub plugin_id: String,
    pub tool_sid: Option<Option<String>>,
    pub in_flight: Vec<String>,
    pub tool_caller: Option<Option<String>>,
    pub in_flight_callers: Vec<String>,
}

impl TabScope {
    pub(super) fn capture(ctx: &HostCtx<'_>) -> Self {
        let (is_builtin_browser, plugin_id) = vmx_of(ctx)
            .map(|vmx| (vmx.half.is_builtin("browser"), vmx.half.id.to_string()))
            .unwrap_or((false, String::new()));
        let (tool_sid, in_flight) = current_tool_scope(ctx);
        let (tool_caller, in_flight_callers) = current_tool_caller(ctx);
        Self { is_builtin_browser, plugin_id, tool_sid, in_flight, tool_caller, in_flight_callers }
    }

    pub(super) fn driver(&self, app: &App) -> Option<browser_pane::TabDriver> {
        if self.tool_sid.is_some() {
            return Some(browser_pane::TabDriver::Agent);
        }
        if !self.is_builtin_browser {
            let name = app
                .plugins
                .list
                .iter()
                .find(|p| &*p.half.id == self.plugin_id.as_str())
                .map(|p| p.manifest.name.as_str())
                .filter(|n| !n.trim().is_empty())
                .unwrap_or(self.plugin_id.as_str());
            return Some(browser_pane::TabDriver::plugin(name));
        }
        None
    }

    pub(super) fn mark_tab_driven(&self, app: &mut App, tab_id: u64) {
        if let Some(driver) = self.driver(app) {
            app.workspace_panes.browser.host.set_tab_driver(tab_id, driver);
        }
    }

    pub(super) fn marks_tab_driven(what: &str) -> bool {
        !matches!(
            what,
            "BrowserTab:Close"
                | "BrowserTab:Show"
                | "BrowserTab:SetZoom"
                | "BrowserTab:Find"
                | "BrowserTab:StopFinding"
                | "BrowserTab:Focus"
                | "BrowserTab:SetViewport"
        )
    }

    pub(super) fn check_local_mcp_allowed(&self, app: &App) -> Result<(), String> {
        if self.is_builtin_browser && self.tool_sid.is_none() && self.in_flight.is_empty() {
            return Ok(());
        }
        let server_key = crate::servers::runtime::active(app);
        let same_machine = server_key.is_sidecar()
            && match &*app.source {
                crate::Source::Live { server, .. } => server.is_local(),
                crate::Source::Fixture => true,
            };
        if !same_machine {
            return Err(crate::rune_mcp::REMOTE_BROWSER_MCP_ERROR.to_owned());
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let suppressed = match &self.tool_caller {
                Some(caller_opt) => crate::surfaces::browser::rpc::is_mcp_browser_suppressed(
                    app,
                    server_key,
                    caller_opt.as_deref(),
                ),
                None => {
                    crate::surfaces::browser::rpc::is_mcp_browser_suppressed(
                        app,
                        server_key,
                        app.active_session_id(),
                    ) || self.in_flight_callers.iter().any(|sid| {
                        crate::surfaces::browser::rpc::is_mcp_browser_suppressed(
                            app,
                            server_key,
                            Some(sid.as_str()),
                        )
                    })
                }
            };
            if suppressed {
                return Err(crate::rune_mcp::RPC_ATTACHED_BROWSER_MCP_ERROR.to_owned());
            }
        }
        Ok(())
    }

    pub(super) fn check_tab(&self, app: &App, id: u64, mutate: bool) -> Result<(), String> {
        if super::super::embeds::is_embed_tab(app, id) {
            return Err(format!("Browser tab {id} is not accessible via the Browser service."));
        }
        self.check_local_mcp_allowed(app)?;
        if mutate
            && !self.is_builtin_browser
            && app.workspace_panes.browser.host.tab(id).is_some_and(|t| t.preview.is_some())
        {
            return Err("Third-party plugins cannot control or attach DevTools to preview tabs.".into());
        }
        let Some(owner) = app.browser_tab_session(id) else {
            if self.tool_sid.is_none() && self.is_builtin_browser && self.in_flight.is_empty() {
                return Ok(());
            }
            return Err(format!("Browser tab {id} does not belong to an open session."));
        };
        let allowed = match &self.tool_sid {
            Some(caller) => caller.as_deref() == Some(owner),
            None => {
                if !mutate && self.is_builtin_browser {
                    true
                } else {
                    app.panel_shows(owner)
                        && (self.is_builtin_browser || self.in_flight.iter().all(|sid| sid == owner))
                }
            }
        };
        if !allowed {
            return Err(format!("Browser tab {id} belongs to another session."));
        }
        Ok(())
    }

    pub(super) fn target_session(&self, app: &App, requested: Option<&str>) -> Option<String> {
        if self.check_local_mcp_allowed(app).is_err() {
            return None;
        }
        match &self.tool_sid {
            Some(Some(caller)) => match requested {
                Some(req) if req != caller => None,
                _ => Some(caller.clone()),
            },
            Some(None) => None,
            None if self.is_builtin_browser => requested
                .map(str::to_owned)
                .or_else(|| app.active_session_id().map(str::to_owned)),
            None => {
                let active = app.active_session_id()?;
                if requested.is_some_and(|req| req != active) {
                    return None;
                }
                if !self.in_flight.iter().all(|sid| sid == active) {
                    return None;
                }
                Some(active.to_owned())
            }
        }
    }
}

pub(super) fn tab_visible_to_third_party(app: &App, tab_id: u64) -> bool {
    app.browser_tab_session(tab_id).is_some_and(|owner| app.panel_shows(owner))
        && app.workspace_panes.browser.host.tab(tab_id).is_some_and(|t| !t.context.is_isolated())
}