
#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::Path;

use rune_psychoscript::bridge::{HostCtx, Val};
use rune_psychoscript::{Data, JsFn, LogLevel, Reload, Script};

#[derive(Clone, Debug)]
pub struct Line {
    pub plugin: String,
    pub level: LogLevel,
    pub message: String,
    pub at: Option<(String, u32)>,
    pub count: u32,
}

thread_local! {
    static LINES: RefCell<VecDeque<Line>> = const { RefCell::new(VecDeque::new()) };
    static VERSION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub fn push(plugin: &str, level: LogLevel, message: &str) {
    if level != LogLevel::Info {
        crate::tasks::log(format!("plugin {plugin}: {message}"));
    }
    LINES.with_borrow_mut(|lines| {
        if let Some(last) = lines.back_mut()
            && last.plugin == plugin
            && last.level == level
            && last.message == message
        {
            last.count += 1;
            return;
        }
        if lines.len() == 500 {
            lines.pop_front();
        }
        lines.push_back(Line {
            plugin: plugin.to_owned(),
            level,
            message: message.to_owned(),
            at: location(message),
            count: 1,
        });
    });
    VERSION.set(VERSION.get() + 1);
}

pub fn reloaded(plugin: &str, r: Reload) {
    let ms = |d: std::time::Duration| d.as_secs_f64() * 1e3;
    crate::tasks::log(format!(
        "plugin {plugin}: reloaded: compile {:.3} ms off the UI thread, swap {:.3} ms on it",
        ms(r.compile),
        ms(r.swap)
    ));
    push(
        plugin,
        LogLevel::Info,
        &format!(
            "Reloaded in {:.2} ms (compile {:.2} ms off the UI thread, swap {:.2} ms)",
            ms(r.compile) + ms(r.swap),
            ms(r.compile),
            ms(r.swap)
        ),
    );
}

pub fn version() -> u64 {
    VERSION.get()
}

pub fn clear() {
    LINES.with_borrow_mut(VecDeque::clear);
    VERSION.set(VERSION.get() + 1);
}

fn location(message: &str) -> Option<(String, u32)> {
    let at = message.find(".js:")?;
    let start = message[..at]
        .rfind(|c: char| c.is_whitespace() || c == '[' || c == '"' || c == '@' || c == '(')
        .map_or(0, |i| i + 1);
    let digits: String = message[at + 4..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    Some((message[start..at + 3].to_owned(), digits.parse().ok()?))
}

pub fn lines_with<'a>(mut resolve_dir: impl FnMut(&str) -> Option<&'a Path>) -> Data {
    lines_with_href(|plugin, file, line| {
        let path = resolve_dir(plugin)?.join(file);
        Some(format!("file://{}#L{line}", path.display()))
    })
}

pub fn lines_with_href(mut source_href: impl FnMut(&str, &str, u32) -> Option<String>) -> Data {
    LINES.with_borrow(|lines| {
        Data::List(
            lines
                .iter()
                .map(|l| {
                    let level = match l.level {
                        LogLevel::Error => "error",
                        LogLevel::Warn => "warn",
                        LogLevel::Info => "info",
                    };
                    let href = l
                        .at
                        .as_ref()
                        .and_then(|(file, line)| source_href(&l.plugin, file, *line));
                    crate::js::map([
                        ("plugin", Data::String(l.plugin.clone())),
                        ("level", Data::String(level.into())),
                        ("message", Data::String(l.message.clone())),
                        (
                            "file",
                            l.at.as_ref()
                                .map_or(Data::Nil, |(f, _)| Data::String(f.clone())),
                        ),
                        (
                            "line",
                            l.at.as_ref()
                                .map_or(Data::Nil, |(_, n)| Data::Integer(i64::from(*n))),
                        ),
                        ("href", href.map_or(Data::Nil, Data::String)),
                        ("count", Data::Integer(i64::from(l.count))),
                    ])
                })
                .collect(),
        )
    })
}

pub fn eval_script(script: &Script, source: &str) -> Result<String, String> {
    let src = source.to_owned();
    let f = script
        .with_ctx(move |ctx| compile(ctx, &src))
        .ok_or_else(|| "the plugin has no VM".to_owned())??;
    script
        .eval_fn_with(&f, |_| Vec::new(), show)
        .map_err(|e| e.message)
}

pub fn eval_here(ctx: &mut HostCtx<'_>, source: &str) -> Result<String, String> {
    let f = compile(ctx, source)?;
    let fn_val = f.val(ctx);
    let val = crate::js::call_fn_val(ctx, fn_val, Val::UNDEFINED, &[]).map_err(|e| e.message)?;
    Ok(show(ctx, val))
}

pub fn compile(ctx: &mut HostCtx<'_>, source: &str) -> Result<JsFn, String> {
    let expr = format!("return (function(require) {{ return (function() {{ return ({source}); }}); }});");
    let block = format!("return (function(require) {{ return (function() {{\n{source}\n}}); }});");
    let factory = ctx
        .eval_module(&expr, "=console")
        .or_else(|_| ctx.eval_module(&block, "=console"))
        .map_err(|e| ctx.format_val(e))?;
    let req = ctx.get_global("require").unwrap_or(Val::UNDEFINED);
    let val = crate::js::call_fn_val(ctx, factory, Val::UNDEFINED, &[req])
        .map_err(|e| e.message)?;
    JsFn::pin(ctx, val).ok_or_else(|| "console: compiled snippet was not callable".to_owned())
}

pub fn show(ctx: &mut HostCtx<'_>, val: Val) -> String {
    if val.is_undefined() {
        return "undefined".to_owned();
    }
    if val.is_null() {
        return "null".to_owned();
    }
    if val.is_str() {
        return format!("{:?}", ctx.to_string_lossy(val).unwrap_or_default());
    }
    if let Some(bytes) = ctx.as_bytes(val) {
        return format!("Uint8Array({})", bytes.len());
    }
    if ctx.is_object(val) || ctx.is_array(val) {
        let d = Data::from_val(ctx, val);
        return serde_json::to_string_pretty(&d.to_json())
            .unwrap_or_else(|_| ctx.format_val(val));
    }
    ctx.format_val(val)
}