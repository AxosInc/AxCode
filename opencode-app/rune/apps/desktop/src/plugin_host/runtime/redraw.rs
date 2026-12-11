
pub use opencode_plugin_runtime::redraw::explicit;

use rune_psychoscript::Script;

use super::plugin::Half;

impl Half {
    pub(crate) fn surface_version(&self, script: Option<&Script>) -> (Option<u64>, u64, u64) {
        opencode_plugin_runtime::redraw::surface_version(script, self.epoch.get(), self.owns_redraw)
    }
}