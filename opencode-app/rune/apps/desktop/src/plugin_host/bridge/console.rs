
pub use opencode_plugin_runtime::console::{clear, eval_here, push, reloaded, version};

use rune_psychoscript::Data;

use crate::App;

pub fn lines(app: &App) -> Data {
    opencode_plugin_runtime::console::lines_with(|plugin| {
        app.plugins.list.iter().find(|p| p.manifest.id == plugin)?.origin.dir()
    })
}

pub fn eval(app: &App, plugin: &str, source: &str) -> Result<String, String> {
    let script = app
        .plugins
        .list
        .iter()
        .find(|p| p.manifest.id == plugin)
        .and_then(crate::plugin_host::Plugin::script)
        .ok_or_else(|| format!("{plugin} isn't running in this window"))?;
    super::cx::enter(app, || opencode_plugin_runtime::console::eval_script(script, source))
}