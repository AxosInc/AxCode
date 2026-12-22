
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use opencode_kit::client_mcp::{McpCall, McpResult};
use opencode_plugin_runtime::js::{
    Data, HostCtx, JsError, JsFn, JsResult, Val, arg_opt_str, arg_u64, arg_val, json_to_data, map,
};
use rune::{KeyEvent, Keybind, Tx};
use rune_psychoscript::Script;

use super::cx;
use crate::App;
use crate::keymap::Section;
use crate::plugin_host::icons::intern;
use crate::plugin_host::services;
use crate::plugin_host::{app_half, dormant, panels, plugin};

pub fn spawn(app: &mut App, i: usize, f: &JsFn, args: &[Data], tx: &mut Tx) {
    let Some(script) = app.plugins.list.get(i).and_then(|p| p.adopted_script()) else { return };
    cx::enter(app, || script.spawn_fn(f, args, Some(&mut *tx)).ok());
    super::requests::carry_out(app, tx);
}

fn data_truthy(d: &Data) -> bool {
    match d {
        Data::Nil | Data::Bool(false) | Data::Integer(0) => false,
        Data::Number(n) => *n != 0.0 && !n.is_nan(),
        Data::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn eval_bool(script: &Script, f: &JsFn, args: &[Data], default: bool) -> bool {
    script.eval_fn(f, args).map_or(default, |d| data_truthy(&d))
}

pub struct Cmd {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub slash: Option<&'static str>,
    pub slash_args: bool,
    pub keybind: Option<Keybind>,
    pub order: Option<i64>,
    pub section: Option<Section>,
    pub hidden: bool,
    pub follows: Option<&'static str>,
    pub featured: bool,
    pub editable: bool,
    pub needs_session: bool,
    pub enabled: bool,
}

pub fn all(app: &App) -> Vec<Cmd> {
    let listed: Vec<_> = app
        .plugins
        .listed()
        .flat_map(|(i, p)| p.half.contribs.borrow().commands.iter().map(|c| (i, c.key, c.spec.clone(), c.f("enabled").cloned(), c.f("hidden").cloned())).collect::<Vec<_>>())
        .collect();
    listed
        .into_iter()
        .map(|(i, key, s, enabled, hidden)| Cmd {
            id: key,
            title: intern(&s.title),
            description: intern(s.description.as_deref().unwrap_or_default()),
            slash: s.slash.as_ref().map(|sl| intern(sl.name.trim_start_matches('/'))),
            slash_args: s.slash.as_ref().is_some_and(|sl| sl.arguments == Some(true)),
            keybind: s.bind.as_deref().and_then(|b| b.parse::<Keybind>().ok()).filter(|k| !k.chords().is_empty()),
            order: s.order,
            section: s.section.map(section),
            hidden: flag(app, i, key, "hidden", hidden.as_ref(), s.hidden, false),
            follows: s.follows.as_deref().map(intern),
            featured: s.featured == Some(true),
            editable: s.editable == Some(true),
            needs_session: s.requires_session == Some(true),
            enabled: flag(app, i, key, "enabled", enabled.as_ref(), s.enabled, true),
        })
        .collect()
}

fn flag(app: &App, i: usize, key: &str, name: &str, f: Option<&JsFn>, value: Option<bool>, default: bool) -> bool {
    let (Some(f), Some(script)) = (f, app.plugins.list[i].adopted_script()) else { return value.unwrap_or(default) };
    if script.is_entered() {
        return value.unwrap_or(default);
    }
    let answer = cx::answer(app, app.plugins.list[i].half.surface_version(Some(script)), format!("command:{key}:{name}"), || {
        script.eval_fn(f, &[]).map_or(Data::Nil, |d| Data::Bool(data_truthy(&d)))
    });
    match answer {
        Data::Bool(b) => b,
        _ => default,
    }
}

pub fn section(s: opencode_plugin_spec::CommandSection) -> Section {
    use opencode_plugin_spec::CommandSection as C;
    match s {
        C::General => Section::General,
        C::Session => Section::Session,
        C::Navigation => Section::Navigation,
        C::Model => Section::Models,
        C::Terminal => Section::Terminal,
        C::Prompt => Section::Prompt,
    }
}

pub fn offered(app: &App, c: &Cmd) -> bool {
    c.enabled && (!c.needs_session || app.active_session_id().is_some())
}

pub fn run(app: &mut App, id: &str, input: Option<&str>, tx: &mut Tx) -> bool {
    crate::plugin_host::runtime::boot::adopt_later_kinds(app, &["Command"]);
    dormant::wake_owners(app, |c| c.commands.iter().any(|c| c.key == id));
    if !all(app).iter().any(|c| c.id == id && offered(app, c)) {
        return false;
    }
    let Some((i, f)) = app.plugins.running().find_map(|(i, p)| Some((i, p.half.contribs.borrow().commands.iter().find(|c| c.key == id)?.f("run")?.clone()))) else {
        return false;
    };
    let Some(script) = app.plugins.list[i].adopted_script() else { return false };
    let Some(Ok(wrap)) = script.with_ctx(command_wrapper) else { return false };
    struct RestoreDeclined(bool);
    impl Drop for RestoreDeclined {
        fn drop(&mut self) { DECLINED.set(self.0); }
    }
    let restore = RestoreDeclined(DECLINED.replace(false));
    let input_owned = input.map(str::to_owned);
    cx::enter(app, || {
        script.spawn_fn_with(&wrap, move |ctx| vec![f.val(ctx), input_owned.as_deref().map_or(Val::UNDEFINED, |s| ctx.new_str(s))], Some(&mut *tx)).ok()
    });
    let declined = DECLINED.get();
    drop(restore);
    super::requests::carry_out(app, tx);
    !declined
}

thread_local! {
    static DECLINED: Cell<bool> = const { Cell::new(false) };
}

#[derive(Clone)]
struct CommandWrapper(JsFn);

#[derive(Clone)]
struct ToolWrapper(JsFn);

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
struct ToolScopeEntry {
    target: Option<String>,
    caller: Option<String>,
    deadline: rune::time::Instant,
}

#[derive(Default)]
struct ToolScopeState {
    active: Vec<u64>,
    in_flight: HashMap<u64, ToolScopeEntry>,
}

#[derive(Clone, Default)]
struct ToolScopes(Rc<RefCell<ToolScopeState>>);

const COMMAND_JS: &str = r#"return (function(declined) {
  return function(f, input) {
    const answer = f(input);
    if (answer === false) declined();
    return answer;
  };
});"#;

const TOOL_JS: &str = r#"return (function(enter, leaveSync, finish) {
  return function(f, id, args, context, callerId) {
    const target = (context && typeof context === "object" && typeof context.sessionId === "string") ? context.sessionId : null;
    const caller = (typeof callerId === "string") ? callerId : target;
    enter(id, target, caller);
    let res;
    try { res = f(args, context); } catch (err) { leaveSync(id); finish(id, false, err); return; }
    leaveSync(id);
    if (res && typeof res === "object" && typeof res.then === "function") {
      res.then(function(val) { finish(id, true, val); }, function(err) { finish(id, false, err); });
    } else {
      finish(id, true, res);
    }
  };
});"#;

#[cfg(not(target_arch = "wasm32"))]
fn read_tool_scope(ctx: &HostCtx<'_>, caller_field: bool) -> (Option<Option<String>>, Vec<String>) {
    let Some(scopes) = ctx.get_user_data::<ToolScopes>() else {
        return (None, Vec::new());
    };
    let now = rune::time::Instant::now();
    let mut state = scopes.0.borrow_mut();
    state.in_flight.retain(|_, entry| entry.deadline > now);
    let pick = |e: &ToolScopeEntry| if caller_field { e.caller.clone() } else { e.target.clone() };
    let current = state.active.last().and_then(|id| state.in_flight.get(id)).map(pick);
    let in_flight = state.in_flight.values().filter_map(pick).collect();
    (current, in_flight)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn current_tool_scope(ctx: &HostCtx<'_>) -> (Option<Option<String>>, Vec<String>) {
    read_tool_scope(ctx, false)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn current_tool_caller(ctx: &HostCtx<'_>) -> (Option<Option<String>>, Vec<String>) {
    read_tool_scope(ctx, true)
}

fn command_wrapper(ctx: &mut HostCtx<'_>) -> JsResult<JsFn> {
    if let Some(w) = ctx.get_user_data::<CommandWrapper>() {
        return Ok(w.0);
    }
    let declined = ctx.new_local_fn("opencode.command.declined", |_, _| {
        DECLINED.set(true);
        Ok(Val::UNDEFINED)
    });
    let f_val = opencode_plugin_runtime::chunk::eval_call(ctx, "=opencode.command", COMMAND_JS, &[declined])?;
    let f = JsFn::pin(ctx, f_val).ok_or_else(|| JsError::runtime("opencode.command: wrapper not callable"))?;
    ctx.set_user_data(CommandWrapper(f.clone()));
    Ok(f)
}

fn tool_wrapper(ctx: &mut HostCtx<'_>) -> JsResult<JsFn> {
    if let Some(w) = ctx.get_user_data::<ToolWrapper>() {
        return Ok(w.0);
    }
    let scopes = ctx.get_user_data::<ToolScopes>().unwrap_or_else(|| {
        let s = ToolScopes::default();
        ctx.set_user_data(s.clone());
        s
    });
    let enter_scopes = scopes.clone();
    let enter = ctx.new_local_fn("opencode.tool.enter", move |ctx, args| {
        let id = arg_u64(args, 0).map_err(|e| e.to_val(ctx))?;
        let target = arg_opt_str(ctx, args, 1).map_err(|e| e.to_val(ctx))?;
        let caller = arg_opt_str(ctx, args, 2).map_err(|e| e.to_val(ctx))?;
        let mut st = enter_scopes.0.borrow_mut();
        st.in_flight.insert(id, ToolScopeEntry { target, caller, deadline: rune::time::Instant::now() + TOOL_TIMEOUT });
        st.active.push(id);
        Ok(Val::UNDEFINED)
    });
    let leave_scopes = scopes.clone();
    let leave_sync = ctx.new_local_fn("opencode.tool.leaveSync", move |ctx, args| {
        let id = arg_u64(args, 0).map_err(|e| e.to_val(ctx))?;
        let mut st = leave_scopes.0.borrow_mut();
        if let Some(pos) = st.active.iter().rposition(|&x| x == id) {
            st.active.remove(pos);
        }
        Ok(Val::UNDEFINED)
    });
    let finish_scopes = scopes;
    let finish = ctx.new_local_fn("opencode.tool.finish", move |ctx, args| {
        let id = arg_u64(args, 0).map_err(|e| e.to_val(ctx))?;
        let ok = args.get(1).as_bool().unwrap_or(false);
        let value = arg_val(args, 2);
        {
            let mut st = finish_scopes.0.borrow_mut();
            st.in_flight.remove(&id);
            if let Some(pos) = st.active.iter().rposition(|&x| x == id) {
                st.active.remove(pos);
            }
        }
        let Some((call, _)) = cx::with_app(|app| app.plugins.mcp_calls.borrow_mut().remove(&id)).flatten() else {
            return Ok(Val::UNDEFINED);
        };
        call.respond(tool_result(ctx, ok, value));
        Ok(Val::UNDEFINED)
    });
    let f_val = opencode_plugin_runtime::chunk::eval_call(ctx, "=opencode.tool", TOOL_JS, &[enter, leave_sync, finish])?;
    let f = JsFn::pin(ctx, f_val).ok_or_else(|| JsError::runtime("opencode.tool: wrapper not callable"))?;
    ctx.set_user_data(ToolWrapper(f.clone()));
    Ok(f)
}

fn tool_result(ctx: &mut HostCtx<'_>, ok: bool, value: Val) -> McpResult {
    if !ok {
        let msg = if value.is_nullish() { "The tool failed".to_owned() } else { ctx.format_val(value) };
        return McpResult::error(msg);
    }
    if value.is_str() {
        return McpResult::text(ctx.to_string_lossy(value).unwrap_or_default());
    }
    let data = Data::from_val(ctx, value);
    if let (Some(text), Some(image), Some(mime)) = (data.get("text").as_str(), data.get("image").as_str(), data.get("mimeType").as_str()) {
        return McpResult::with_image(text, image, mime);
    }
    McpResult::json(data.to_json())
}

const TOOL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum McpWake {
    #[default]
    Idle,
    Armed(rune::time::Instant),
}

thread_local! {
    static MCP_WAKE: std::cell::Cell<McpWake> = const { std::cell::Cell::new(McpWake::Idle) };
}

pub fn expire_calls(app: &mut App, tx: &mut Tx) -> bool {
    let now = rune::time::Instant::now();
    let mut calls = app.plugins.mcp_calls.borrow_mut();
    let ids: Vec<u64> = calls.iter().filter(|(_, (_, at))| *at <= now).map(|(id, _)| *id).collect();
    let late: Vec<McpCall> = ids.into_iter().filter_map(|id| calls.remove(&id)).map(|(call, _)| call).collect();
    let next = calls.values().map(|(_, at)| *at).min();
    MCP_WAKE.with(|cell| match (cell.get(), next) {
        (_, None) => cell.set(McpWake::Idle),
        (McpWake::Armed(prev), Some(at)) if prev > now && prev <= at => {}
        (_, Some(at)) => {
            cell.set(McpWake::Armed(at));
            tx.wake_after(at.saturating_duration_since(now));
        }
    });
    let any = !late.is_empty();
    for call in late {
        call.respond(McpResult::error("The tool didn't answer in time"));
    }
    any
}

fn effective_keybind(c: &Cmd) -> Option<&Keybind> {
    crate::keymap::overrides::command(c.id).or(c.keybind.as_ref())
}

pub fn key(app: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let plain = !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt);
    if !plain {
        crate::plugin_host::runtime::boot::adopt_later_kinds(app, &["Command"]);
    }
    let hits: Vec<&'static str> = all(app)
        .into_iter()
        .filter(|c| offered(app, c) && effective_keybind(c).is_some_and(|k| k.matches_tx(ev, tx)) && (!plain || c.editable || tx.focused().is_none()))
        .map(|c| c.id)
        .collect();
    hits.into_iter().any(|id| run(app, id, None, tx))
}

pub fn takes_chord(app: &App, ev: &KeyEvent, tx: &Tx) -> bool {
    if !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt) {
        return false;
    }
    all(app).iter().any(|c| {
        if c.id.starts_with("browser.") && dormant::recorded_fn(app, "browser", "commands", c.id, "enabled") {
            return false;
        }
        offered(app, c) && effective_keybind(c).is_some_and(|k| k.matches_tx(ev, tx))
    })
}

pub fn panel_key(app: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt) {
        return false;
    }
    let panels: Vec<&str> = panels::providers(app).iter().map(|p| p.plugin).collect();
    let hits: Vec<&'static str> = all(app)
        .into_iter()
        .filter(|c| {
            offered(app, c)
                && panels.iter().any(|p| c.id.strip_prefix(*p).is_some_and(|r| r.starts_with('.')))
                && effective_keybind(c).is_some_and(|k| k.matches_tx(ev, tx))
        })
        .map(|c| c.id)
        .collect();
    hits.into_iter().any(|id| run(app, id, None, tx))
}


pub type MenuItem = (&'static str, String, Option<String>, Option<String>, i64);

pub fn menu_items(app: &App, menu: &str) -> Vec<MenuItem> {
    app.plugins
        .listed()
        .flat_map(|(_, p)| p.half.contribs.borrow().menu_items.iter().filter(|c| c.spec.menu.as_str() == menu).map(|c| (c.key, c.spec.title.clone(), c.spec.description.clone(), c.spec.icon.clone(), c.spec.order.unwrap_or(0))).collect::<Vec<_>>())
        .collect()
}

pub fn panel_menu_items(app: &App, i: usize, session: &str) -> Vec<crate::panels::PanelLauncherDesc> {
    let p = &app.plugins.list[i];
    let asleep = |key: &str| dormant::recorded_fn(app, &p.manifest.id, "menu_items", key, "when");
    let items: Vec<_> = p.half.contribs.borrow().menu_items.iter().filter(|c| c.spec.menu == opencode_plugin_spec::MenuName::SessionPanel && !asleep(c.key)).map(|c| (c.key, c.spec.clone(), c.f("when").cloned(), c.f("opened").cloned(), c.f("detail").cloned())).collect();
    let session_arg = [Data::String(session.to_owned())];
    items
        .into_iter()
        .filter(|(key, _, when, _, _)| when.as_ref().is_none_or(|f| panels::answer(app, i, &format!("when:{key}:{session}"), f, &session_arg) == Some(Data::Bool(true))))
        .map(|(key, s, _, opened, detail)| {
            let ask = |what: &str, f: &JsFn| panels::answer(app, i, &format!("{what}:{key}:{session}"), f, &session_arg);
            let opened = opened.as_ref().and_then(|f| ask("opened", f));
            let detail = match detail.as_ref().and_then(|f| ask("detail", f)) {
                Some(Data::String(d)) => Some(d),
                _ => s.description.clone(),
            };
            let icon = crate::plugin_host::icons::resolve(&p.manifest.id, s.icon.as_deref().unwrap_or("plus"));
            crate::panels::PanelLauncherDesc::new(intern(&s.id), s.title, icon, s.order.unwrap_or(0) as i32)
                .description(detail)
                .command(s.keybind.as_deref().map(intern))
                .opened(opened == Some(Data::Bool(true)))
        })
        .collect()
}

pub struct MessageMenuItem {
    pub key: &'static str,
    pub title: String,
    pub icon: Option<&'static rune::Icon>,
    pub enabled: bool,
}

fn message_ctx_data(session: &str, message_id: &str, role: &str, text: &str) -> Data {
    map([
        ("sessionId", Data::String(session.to_owned())),
        ("messageId", Data::String(message_id.to_owned())),
        ("role", Data::String(role.to_owned())),
        ("text", Data::String(text.to_owned())),
    ])
}

pub fn message_menu_items(app: &App, session: &str, message_id: &str, role: &str, text: &str) -> Vec<MessageMenuItem> {
    let args = [Data::String(message_id.to_owned()), message_ctx_data(session, message_id, role, text)];
    let mut out = Vec::new();
    for (i, p) in app.plugins.listed() {
        let entries: Vec<_> = p.half.contribs.borrow().menu_items.iter().filter(|c| c.spec.menu == opencode_plugin_spec::MenuName::SessionMessage).map(|c| (c.key, c.spec.clone(), c.f("when").cloned(), c.f("enabled").cloned())).collect();
        if entries.is_empty() {
            continue;
        }
        if !p.running() {
            dormant::want_now(app, &p.manifest.id);
            continue;
        }
        let Some(script) = app.plugins.list[i].adopted_script() else { continue };
        let plugin_id = app.plugins.list[i].manifest.id.as_str();
        for (key, spec, when, enabled_fn) in entries {
            if let Some(f) = when
                && !cx::enter(app, || eval_bool(script, &f, &args, false))
            {
                continue;
            }
            let enabled = enabled_fn.map_or(true, |f| cx::enter(app, || eval_bool(script, &f, &args, true)));
            let icon = spec.icon.as_deref().map(|name| crate::plugin_host::icons::resolve(plugin_id, name));
            out.push((spec.order.unwrap_or(0), MessageMenuItem { key, title: spec.title, icon, enabled }));
        }
    }
    out.sort_by_key(|(order, _)| *order);
    out.into_iter().map(|(_, item)| item).collect()
}

pub fn run_message_menu_item(app: &mut App, key: &str, session: &str, message_id: &str, role: &str, text: &str, tx: &mut Tx) -> bool {
    dormant::wake_owners(app, |c| c.menu_items.iter().any(|c| c.key == key));
    let found = app.plugins.running().find_map(|(i, p)| Some((i, p.half.contribs.borrow().menu_items.iter().find(|c| c.key == key)?.f("run")?.clone())));
    let Some((i, f)) = found else { return false };
    let ctx = message_ctx_data(session, message_id, role, text);
    spawn(app, i, &f, &[Data::String(message_id.to_owned()), ctx], tx);
    true
}

pub fn run_menu_item(app: &mut App, key: &str, target: &str, tx: &mut Tx) -> bool {
    dormant::wake_owners(app, |c| c.menu_items.iter().any(|c| c.key == key));
    let found = app.plugins.running().find_map(|(i, p)| Some((i, p.half.contribs.borrow().menu_items.iter().find(|c| c.key == key)?.f("run")?.clone())));
    let Some((i, f)) = found else { return false };
    if target.is_empty() {
        spawn(app, i, &f, &[], tx);
    } else {
        spawn(app, i, &f, &[Data::String(target.to_owned())], tx);
    }
    true
}

pub fn hover_menu_item(app: &mut App, key: &str, target: &str, tx: &mut Tx) {
    dormant::wake_owners(app, |c| c.menu_items.iter().any(|c| c.key == key));
    let found = app.plugins.running().find_map(|(i, p)| Some((i, p.half.contribs.borrow().menu_items.iter().find(|c| c.key == key)?.f("hover")?.clone())));
    if let Some((i, f)) = found {
        spawn(app, i, &f, &[Data::String(target.to_owned())], tx);
    }
}

pub fn open_link(app: &mut App, href: &str, tx: &mut Tx) -> bool {
    crate::plugin_host::runtime::boot::adopt_later_kinds(app, &["LinkHandler"]);
    dormant::wake_owners(app, |c| !c.link_handlers.is_empty());
    let mut handlers: Vec<(usize, i64, JsFn, JsFn)> = app
        .plugins
        .running()
        .flat_map(|(i, p)| p.half.contribs.borrow().link_handlers.iter().filter_map(|c| Some((i, c.spec.priority.unwrap_or(0), c.f("match")?.clone(), c.f("open")?.clone()))).collect::<Vec<_>>())
        .collect();
    handlers.sort_by_key(|h| -h.1);
    let args = [map([("href", Data::String(href.to_owned()))])];
    for (i, _, matches, open) in handlers {
        let Some(script) = app.plugins.list[i].adopted_script() else { continue };
        if cx::enter(app, || eval_bool(script, &matches, &args, false)) {
            spawn(app, i, &open, &args, tx);
            return true;
        }
    }
    false
}

pub fn run_code_block_action(app: &mut App, key: &str, code: &str, language: &str, tx: &mut Tx) {
    dormant::wake_owners(app, |c| c.code_block_actions.iter().any(|c| c.key == key));
    let found = app.plugins.running().find_map(|(i, p)| Some((i, p.half.contribs.borrow().code_block_actions.iter().find(|c| c.key == key)?.f("run")?.clone())));
    if let Some((i, f)) = found {
        spawn(app, i, &f, &[map([("code", Data::String(code.to_owned())), ("language", Data::String(language.to_owned()))])], tx);
    }
}

pub fn mcp_tools(app: &App) -> Vec<(String, String, serde_json::Value)> {
    let window = app.plugins.listed().flat_map(|(_, p)| tools(&p.half.contribs.borrow()));
    let app_tools = app_half::each(|a| Some(tools(&a.half.contribs.borrow()))).into_iter().flatten();
    let dormant = dormant::each_app_half(|_, c| Some(tools(c))).into_iter().flatten();
    window.chain(app_tools).chain(dormant).collect()
}

fn tools(contribs: &plugin::Contribs) -> Vec<(String, String, serde_json::Value)> {
    contribs.mcp_tools.iter().map(|c| (c.spec.name.clone(), c.spec.description.clone(), serde_json::Value::Object(c.spec.input_schema.clone().into_iter().collect()))).collect()
}

pub fn mcp_call(app: &mut App, call: McpCall, session: &str, directory: &str, tx: &mut Tx) -> Option<McpCall> {
    dormant::wake_owners(app, |c| c.mcp_tools.iter().any(|t| t.spec.name == call.name));
    let found = app.plugins.running().find_map(|(i, p)| Some((i, p.half.contribs.borrow().mcp_tools.iter().find(|c| c.spec.name == call.name)?.f("call")?.clone())));
    let Some((i, f)) = found else { return Some(call) };
    let Some(script) = app.plugins.list[i].adopted_script() else { return Some(call) };
    let wrap = match script.with_ctx(tool_wrapper) {
        Some(Ok(w)) => w,
        _ => {
            call.respond(McpResult::error("The plugin isn't running"));
            return None;
        }
    };
    let input = json_to_data(&call.arguments);
    let caller = call.session_id.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| session.to_owned());
    let context = map([("sessionId", Data::String(session.to_owned())), ("directory", Data::String(directory.to_owned()))]);
    let id = app.plugins.next_mcp_call.get() + 1;
    app.plugins.next_mcp_call.set(id);
    app.plugins.mcp_calls.borrow_mut().insert(id, (call, rune::time::Instant::now() + TOOL_TIMEOUT));
    let spawn_res = cx::enter(app, || {
        script.spawn_fn_with(&wrap, move |ctx| vec![f.val(ctx), Val::num(id as f64), input.to_val(ctx), context.to_val(ctx), ctx.new_str(&caller)], Some(&mut *tx))
    });
    if let Err(e) = spawn_res
        && let Some((call, _)) = app.plugins.mcp_calls.borrow_mut().remove(&id)
    {
        call.respond(McpResult::error(e.message));
    }
    super::requests::carry_out(app, tx);
    expire_calls(app, tx);
    None
}

thread_local! {
    static MENUBAR_ENABLED_CACHE: RefCell<HashMap<&'static str, bool>> = RefCell::new(HashMap::new());
}

pub(crate) fn replace_menubar_enabled_cache(entries: HashMap<&'static str, bool>) {
    MENUBAR_ENABLED_CACHE.with_borrow_mut(|m| *m = entries);
}

#[derive(Clone, Debug)]
pub struct MenubarRow {
    pub key: &'static str,
    pub menu: String,
    pub label: String,
    pub order: i64,
    pub enabled: bool,
    pub after: Option<String>,
    pub bind: Option<String>,
}

pub(crate) fn eval_menubar_enabled(
    app: Option<&App>,
    script: &Script,
    key: &'static str,
    static_enabled: Option<bool>,
    enabled_fn: Option<&JsFn>,
    updater_on: bool,
) -> bool {
    if key == "updater.check" {
        return updater_on;
    }
    if let Some(f) = enabled_fn {
        if let Some(a) = app {
            let val = cx::enter(a, || eval_bool(script, f, &[], true));
            MENUBAR_ENABLED_CACHE.with_borrow_mut(|m| { m.insert(key, val); });
            return val;
        }
        if let Some(cached) = MENUBAR_ENABLED_CACHE.with_borrow(|m| m.get(key).copied()) {
            return cached;
        }
        return eval_bool(script, f, &[], true);
    }
    static_enabled.unwrap_or(true)
}

pub fn menubar_items_in(app: Option<&App>) -> Vec<MenubarRow> {
    let updater_on = crate::updater::shared_enabled();
    let running = app_half::each(|a| {
        let snapshot: Vec<_> = a.half.contribs.borrow().menubar_items.iter().map(|c| (c.key, c.spec.clone(), c.f("enabled").cloned())).collect();
        let rows = snapshot
            .into_iter()
            .map(|(key, spec, enabled_fn)| MenubarRow {
                key,
                menu: spec.menu.as_str().to_owned(),
                label: spec.label,
                order: spec.order.unwrap_or(0),
                enabled: eval_menubar_enabled(app, &a.script, key, spec.enabled, enabled_fn.as_ref(), updater_on),
                after: spec.after,
                bind: spec.bind,
            })
            .collect::<Vec<_>>();
        Some(rows)
    })
    .into_iter()
    .flatten();
    let dormant = dormant::each_app_half(|_, c| {
        let rows = c
            .menubar_items
            .iter()
            .map(|c| MenubarRow {
                key: c.key,
                menu: c.spec.menu.as_str().to_owned(),
                label: c.spec.label.clone(),
                order: c.spec.order.unwrap_or(0),
                enabled: if c.key == "updater.check" { updater_on } else { c.spec.enabled.unwrap_or(true) },
                after: c.spec.after.clone(),
                bind: c.spec.bind.clone(),
            })
            .collect::<Vec<_>>();
        Some(rows)
    })
    .into_iter()
    .flatten();
    running.chain(dormant).collect()
}

pub fn run_menubar(app: &mut App, key: &str, tx: &mut Tx) -> bool {
    if key == "updater.check" && services::app::channel() != opencode_plugin_spec::Channel::Beta {
        crate::updater::check_with_dialog(app);
        return true;
    }
    dormant::wake_owners(app, |c| c.menubar_items.iter().any(|c| c.key == key));
    let updater_on = crate::updater::shared_enabled();
    let found = app_half::each(|a| {
        let (item_key, static_enabled, enabled_fn, run_fn) = {
            let contribs = a.half.contribs.borrow();
            let item = contribs.menubar_items.iter().find(|c| c.key == key)?;
            (item.key, item.spec.enabled, item.f("enabled").cloned(), item.f("run")?.clone())
        };
        if !eval_menubar_enabled(Some(app), &a.script, item_key, static_enabled, enabled_fn.as_ref(), updater_on) {
            return None;
        }
        Some((a.half.id.clone(), run_fn))
    })
    .into_iter()
    .next();
    let Some((plugin_id, f)) = found else { return false };
    if let Some(target) = app_half::find(&plugin_id) {
        cx::enter(app, || target.script.spawn_fn(&f, &[], Some(&mut *tx)).ok());
    }
    super::requests::carry_out(app, tx);
    true
}

pub fn run_command(app: &mut App, id: &str, tx: &mut Tx) -> bool {
    run(app, id, None, tx)
}

pub fn run_slash(app: &mut App, id: &str, input: &str, tx: &mut Tx) -> bool {
    run(app, id, Some(input), tx)
}

pub struct SlashCommand {
    pub id: &'static str,
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub args: bool,
}

pub fn slash_commands(app: &App) -> Vec<SlashCommand> {
    all(app).into_iter().filter(|c| offered(app, c)).filter_map(|c| Some(SlashCommand { id: c.id, name: c.slash?, title: c.title, description: c.description, args: c.slash_args })).collect()
}

pub fn commands(app: &App, only_offered: bool) -> Vec<(Option<i64>, crate::commands::Command)> {
    all(app)
        .into_iter()
        .filter(|c| !only_offered || offered(app, c))
        .map(|c| {
            (
                c.order,
                crate::commands::Command {
                    id: c.id,
                    title: c.title,
                    description: c.description,
                    slash: c.slash,
                    keys: None,
                    chord: c.keybind.as_ref().and_then(|k| k.chords().first().copied()),
                    section: c.section,
                    hidden: c.hidden,
                    follows: c.follows,
                    featured: c.featured,
                    run: crate::commands::Run::Plugin(c.id),
                },
            )
        })
        .collect()
}