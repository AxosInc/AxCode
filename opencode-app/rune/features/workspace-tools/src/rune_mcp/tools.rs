
use std::sync::OnceLock;

use opencode_kit::client_mcp::{McpCall, McpResult, McpTool};
use rune::Tx;

use super::RuneMcpHost;

#[derive(Clone, Copy)]
pub struct ToolsProvider {
    pub catalog: fn() -> Vec<McpTool>,
    pub generation: fn() -> u64,
}

fn empty_catalog() -> Vec<McpTool> {
    Vec::new()
}

fn zero_generation() -> u64 {
    0
}

const DEFAULT_PROVIDER: ToolsProvider = ToolsProvider {
    catalog: empty_catalog,
    generation: zero_generation,
};

static PROVIDER: OnceLock<ToolsProvider> = OnceLock::new();

pub fn configure(provider: ToolsProvider) {
    PROVIDER.set(provider).ok();
}

pub fn catalog() -> Vec<McpTool> {
    (PROVIDER.get().map_or(DEFAULT_PROVIDER, |p| *p).catalog)()
}

pub fn generation() -> u64 {
    (PROVIDER.get().map_or(DEFAULT_PROVIDER, |p| *p).generation)()
}

pub(super) fn execute(host: &mut dyn RuneMcpHost, sid: &str, call: McpCall, tx: &mut Tx) {
    let name = call.name.clone();
    let caller = call.session_id.as_deref().filter(|s| !s.is_empty()).unwrap_or(sid);
    if super::is_browser_tool(&name)
        && let Some(reason) = host.browser_mcp_refusal(caller)
    {
        call.respond(McpResult::error(reason));
        return;
    }
    if let Some(call) = host.dispatch_mcp_call(sid, call, tx) {
        call.respond(McpResult::error(format!("Unknown tool: {name}")));
    }
}