
use std::cell::RefCell;

use opencode_plugin_runtime::js::{Data, JsError, JsFn, JsResult, Val};
use opencode_plugin_runtime::server_sources::{Registry, ServerRec};
use opencode_plugin_spec::ServerEntry;
use rune::Tx;
use rune_psychoscript::Script;

use crate::App;

thread_local! {
    static REGISTRY: RefCell<Registry> = RefCell::default();
}

#[derive(Clone)]
struct SourceRunner(JsFn);

const SOURCE_RUN_JS: &str = r#"
return (function(f, id, done) {
  let settled = false;
  function finish(v) {
    if (!settled) {
      settled = true;
      done(v === true);
    }
  }
  try {
    const res = f(id);
    if (res && typeof res === "object" && typeof res.then === "function") {
      res.then(finish, function() { finish(false); });
    } else {
      finish(res);
    }
  } catch (_) {
    finish(false);
  }
});
"#;

fn load_stored() -> Option<serde_json::Value> {
    crate::storage::json("opencode.global.dat", "plugin.servers")
}

pub fn add(plugin: &str, source: &str, order: i64) {
    REGISTRY.with_borrow_mut(|r| r.add(plugin, source, order));
    crate::plugin_host::bump();
}

pub fn set_entries(plugin: &str, source: &str, entries: Vec<ServerEntry>, ready: bool) {
    let save = REGISTRY.with_borrow_mut(|r| r.set_entries(plugin, source, entries, ready, load_stored));
    if let Some(value) = save {
        crate::storage::set_json("opencode.global.dat", "plugin.servers", &value);
    }
    crate::plugin_host::bump();
}

pub fn all() -> Vec<(String, i64, ServerRec)> {
    REGISTRY.with_borrow_mut(|r| r.all(load_stored))
}

pub fn pending_sources() -> Vec<(String, String)> {
    REGISTRY.with_borrow(Registry::pending_sources)
}

pub fn version() -> u64 {
    REGISTRY.with_borrow(Registry::version)
}

pub fn withdraw(plugin: &str, source: &str) {
    REGISTRY.with_borrow_mut(|r| r.withdraw(plugin, source));
    crate::plugin_host::bump();
}

pub fn forget(plugin: &str) {
    REGISTRY.with_borrow_mut(|r| r.forget(plugin));
    crate::plugin_host::bump();
}

pub fn remembers(plugin: &str) -> bool {
    REGISTRY.with_borrow_mut(|r| r.remembers(plugin, load_stored))
}

pub type Settle = Box<dyn FnOnce(bool)>;

pub fn call(app: &mut App, key: &str, name: &str, settle: Option<Settle>, tx: &mut Tx) -> bool {
    let Some((plugin, rec)) = all().into_iter().find(|(plugin, _, r)| format!("{plugin}:{}", r.id) == key).map(|(p, _, r)| (p, r)) else { return false };
    let window = app.plugins.running().find_map(|(i, pl)| (pl.manifest.id == plugin).then(|| source_fn(&pl.half, &rec.source, name).map(|f| (i, f))).flatten());
    if let Some((i, f)) = window {
        if let Some(script) = app.plugins.list[i].script() {
            super::cx::enter(app, || run(script, &f, &rec.id, settle, tx));
        }
        super::requests::carry_out(app, tx);
        return true;
    }
    let mut settle = settle;
    let ran = crate::plugin_host::app_half::each(|a| {
        if *a.half.id != *plugin {
            return None;
        }
        let f = source_fn(&a.half, &rec.source, name)?;
        super::cx::enter(app, || run(&a.script, &f, &rec.id, settle.take(), tx));
        Some(())
    });
    super::requests::carry_out(app, tx);
    !ran.is_empty()
}

fn run(script: &Script, f: &JsFn, id: &str, settle: Option<Settle>, tx: &mut Tx) {
    let Some(settle) = settle else {
        script.spawn_fn(f, &[Data::String(id.to_owned())], Some(tx)).ok();
        return;
    };
    let settle = RefCell::new(Some(settle));
    let id_owned = id.to_owned();
    let wrapped = script.with_ctx(move |ctx| -> JsResult<(JsFn, JsFn)> {
        let wrapper = match ctx.get_user_data::<SourceRunner>() {
            Some(r) => r.0,
            None => {
                let w_val = opencode_plugin_runtime::chunk::eval(ctx, "=opencode.server_source", SOURCE_RUN_JS)?;
                let w = JsFn::pin(ctx, w_val).ok_or_else(|| JsError::runtime("server_source: runner not callable"))?;
                ctx.set_user_data(SourceRunner(w.clone()));
                w
            }
        };
        let done_val = ctx.new_once_local_fn("server_source.done", move |_, args| {
            let ready = args.get(0).as_bool().unwrap_or(false);
            if let Some(s) = settle.borrow_mut().take() {
                s(ready);
            }
            Ok(Val::UNDEFINED)
        });
        let done = JsFn::pin(ctx, done_val).ok_or_else(|| JsError::runtime("server_source: failed to pin done callback"))?;
        Ok((wrapper, done))
    });
    if let Some(Ok((wrapper, done))) = wrapped {
        script
            .spawn_fn_with(
                &wrapper,
                {
                    let f = f.clone();
                    move |ctx| {
                        let id_val = ctx.new_str(&id_owned);
                        vec![f.val(ctx), id_val, done.val(ctx)]
                    }
                },
                Some(tx),
            )
            .ok();
    }
}

fn source_fn(half: &crate::plugin_host::Half, source: &str, name: &str) -> Option<JsFn> {
    half.contribs.borrow().server_sources.iter().find(|c| c.spec.id == source).and_then(|c| c.f(name).cloned())
}