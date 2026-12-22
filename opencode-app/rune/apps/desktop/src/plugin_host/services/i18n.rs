
use std::rc::Rc;

use super::{HostCtx, JsResult, Val, lazy_signals};
use crate::plugin_host::cx::{self, Dep};
use crate::plugin_host::plugin::Kind;
use crate::plugin_host::vm::Vmx;

pub fn build(ctx: &mut HostCtx<'_>, vmx: &Rc<Vmx>, obj: Val) -> JsResult<()> {
    opencode_plugin_runtime::i18n::build(
        ctx,
        obj,
        vmx.half.catalogs.clone(),
        vmx.half.kind == Kind::Window,
        || cx::read(Dep::Locale),
    )?;
    lazy_signals(ctx, vmx, obj, "I18n", &["Changed"])
}

pub fn locale_changed(app: &crate::App) {
    for (_, p) in app.plugins.running() {
        if let Some(script) = p.script() {
            opencode_plugin_runtime::i18n::clear_vm(script);
        }
    }
    crate::plugin_host::bump();
}