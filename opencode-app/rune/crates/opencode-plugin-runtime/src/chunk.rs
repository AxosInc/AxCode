
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use rune_psychoscript::bridge::{HostCtx, Val};
use rune_psychoscript::psychoscript::{CompiledModule, Runtime};
use rune_psychoscript::{JsError, JsResult, JsVal};

static COMPILED: Mutex<BTreeMap<(String, String), Arc<CompiledModule>>> =
    Mutex::new(BTreeMap::new());

#[derive(Default)]
struct EvalCache(HashMap<(String, String), JsVal>);

pub fn compile(name: &str, source: &str) -> JsResult<Arc<CompiledModule>> {
    let key = (name.to_owned(), source.to_owned());
    {
        let cache = COMPILED.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(hit) = cache.get(&key) {
            return Ok(hit.clone());
        }
    }
    let compiled = Runtime::make()
        .compile_module(source, name)
        .map(Arc::new)
        .map_err(JsError::from)?;
    let mut cache = COMPILED.lock().unwrap_or_else(PoisonError::into_inner);
    if cache.len() >= 256 {
        cache.clear();
    }
    cache.insert(key, compiled.clone());
    Ok(compiled)
}

pub fn eval(ctx: &mut HostCtx<'_>, name: &str, source: &str) -> JsResult<Val> {
    let key = (name.to_owned(), source.to_owned());
    let cached = ctx
        .with_user_data::<EvalCache, _>(|c| c.0.get(&key).cloned())
        .flatten();
    if let Some(hit) = cached {
        return Ok(hit.val(ctx));
    }
    let module = compile(name, source)?;
    let val = ctx
        .eval_compiled(&module)
        .map_err(|err| JsError::runtime(ctx.format_val(err)))?;
    if let Some(pin) = JsVal::pin(ctx, val) {
        if ctx.with_user_data::<EvalCache, _>(|_| ()).is_none() {
            ctx.set_user_data(EvalCache::default());
        }
        ctx.with_user_data_mut::<EvalCache, _>(|c| {
            if c.0.len() >= 128 {
                c.0.clear();
            }
            c.0.insert(key, pin);
        });
    }
    Ok(val)
}

pub fn eval_call(ctx: &mut HostCtx<'_>, name: &str, source: &str, args: &[Val]) -> JsResult<Val> {
    let factory = eval(ctx, name, source)?;
    crate::js::call_fn_val(ctx, factory, Val::UNDEFINED, args)
}