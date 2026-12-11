
use rune::Tx;
use rune_psychoscript::{Data, ErrorKind, JsVal, LogLevel, Script};

use super::boot::save_record;
use super::{app_half, dormant, hot, plugin, sources, vm};
use crate::App;
use crate::plugin_host::{
    FlyoutEvent, Hot, HotEffect, Life, LifeEffect, LifeEvent, Origin, Overlay, Trust, TrustEffect, TrustEvent,
    bump, console, cx, epoch, mark, project_request, requests, server_sources, servers, services, stores, tasks,
};

pub fn drive(app: &mut App, i: usize, event: LifeEvent) {
    let life = std::mem::replace(&mut app.plugins.list[i].life, Life::Discovered);
    let (life, effects) = life.step(event);
    app.plugins.list[i].life = life;
    for effect in effects {
        match effect {
            LifeEffect::Start => start(app, i),
            LifeEffect::Stop(script) => stop(app, i, script),
            LifeEffect::Report(e) => console::push(&app.plugins.list[i].manifest.id, LogLevel::Error, &e),
        }
    }
    bump();
}

fn start(app: &mut App, i: usize) {
    if !app.plugins.list[i].manifest.stores.is_empty() && !stores::answers_for(&app.plugins.list[i].manifest.id) {
        let id = app.plugins.list[i].manifest.id.clone();
        stores::load(app, vec![id.clone()], false, move |app, tx| {
            if let Some(i) = app.plugins.find(&id).filter(|&i| matches!(app.plugins.list[i].life, Life::Loading)) {
                start_loaded(app, i);
                rune::Tracked::touch(&app.plugins);
                tx.instant();
            }
        });
        return;
    }
    start_loaded(app, i);
}

pub(super) fn start_app_half(app: &mut App, id: &str) -> bool {
    let Some(i) = app.plugins.find(id) else { return false };
    let p = &app.plugins.list[i];
    let Some(entry) = p.manifest.app.clone() else { return false };
    if app_half::runs(id) || !stores::answers_for(id) {
        return false;
    }
    let files = p.origin.files();
    let catalogs = p.origin.catalogs(&files);
    let manifest = p.manifest.clone();
    let sources = sources::scripts(&p.origin, &files, &manifest.id, &entry);
    app_half::ensure(app, p.tier, &manifest, &files, catalogs, sources);
    true
}

fn start_loaded(app: &mut App, i: usize) {
    if app.plugins.list[i].manifest.id == "pairing"
        && app.settings.keep_screen_active
        && stores::text("pairing", "plugin.pairing", "keepScreenActive").is_none()
    {
        stores::set("plugin.pairing", "keepScreenActive", "true".to_owned());
    }
    let files = app.plugins.list[i].origin.files();
    let p = &app.plugins.list[i];
    let (id, manifest) = (p.manifest.id.clone(), p.manifest.clone());
    let catalogs = p.origin.catalogs(&files);
    *p.half.catalogs.borrow_mut() = catalogs.clone();
    sources::intern_icons(&id, &files);
    if let Some(entry) = &manifest.app {
        app_half::ensure(app, p.tier, &manifest, &files, catalogs, sources::scripts(&p.origin, &files, &manifest.id, entry));
    }
    let folder = p
        .origin
        .dir()
        .and_then(|d| d.file_name())
        .map_or_else(|| id.clone(), |n| n.to_string_lossy().into_owned());
    let sources = sources::scripts(&p.origin, &files, &folder, &manifest.entry);
    let options = vm::options(p.half.clone());
    let script = cx::enter(app, || Script::with_options(&id, sources, options));
    if let Some(w) = app.plugins.waker.clone() {
        script.set_waker(w);
    }
    let half = app.plugins.list[i].half.clone();
    let vm = script.vm_id();
    let adopted = half.adopt(vm);
    services::reap(&half, vm);
    app.plugins.shared.images.borrow_mut().reap_vm(&id, vm);
    app.plugins.shared.videos.borrow_mut().reap_vm(&id, vm);
    app.plugins.shared.audio.borrow_mut().reap_vm(&id, vm);
    services::notifications::reap_window(app, &id, vm);
    services::store::withdraw_owner(&id, plugin::Kind::Window, vm);
    services::browser_contract::revoke_half(&half.token, vm);
    crate::plugin_host::native::embeds::reap_plugin(app, &id, vm);
    crate::plugin_host::aux_windows::reap_plugin(app, &id, vm);
    crate::plugin_host::services::composer_state::reap_plugin(app, &id, vm);
    crate::plugin_host::native::custom_diff::reap_plugin(app, &id, vm);
    crate::plugin_host::ui::virtual_list::clear_plugin(app, &id);
    app.plugins.clear_model_badges(&id, vm);
    let timed_out = script.error().is_some_and(|e| e.kind == ErrorKind::Timeout);
    let event = match (script.error(), adopted) {
        (None, true) => LifeEvent::Started(script),
        (error, _) => {
            let why = error.map_or_else(|| "its setup contributed nothing".to_owned(), |e| e.message);
            LifeEvent::StartFailed(script, why)
        }
    };
    drive(app, i, event);
    if timed_out {
        restart_later(app, &id);
    }
    if app.plugins.list[i].running() {
        dormant::note_started(app, i);
    }
}

const RESTART_AFTER: f64 = 2.0;
const RESTARTS: u32 = 1;

#[derive(Default)]
pub struct Restarts {
    due: Vec<(String, f64)>,
    count: std::collections::BTreeMap<String, u32>,
}

impl Restarts {
    pub fn cancel_all(&mut self) {
        self.due.clear();
    }
}

fn restart_later(app: &mut App, id: &str) {
    let at = *app.clock + RESTART_AFTER;
    let restarts = &mut app.plugins.restarts;
    let n = restarts.count.entry(id.to_owned()).or_insert(0);
    if *n >= RESTARTS {
        return;
    }
    *n += 1;
    restarts.due.push((id.to_owned(), at));
    console::push(id, LogLevel::Warn, "its start ran out of time; starting it again");
    if let Some(w) = app.plugins.waker.clone() {
        w();
    }
}

fn poll_restarts(app: &mut App, tx: &mut Tx) -> bool {
    let now = *app.clock;
    let id = app.plugins.restarts.due.iter().position(|(_, at)| *at <= now).map(|k| app.plugins.restarts.due.remove(k).0);
    if let Some(next) = app.plugins.restarts.due.iter().map(|(_, at)| *at).min_by(f64::total_cmp) {
        tx.wake_at(next.max(now));
    }
    let Some(i) = id.and_then(|id| app.plugins.find(&id)).filter(|&i| matches!(app.plugins.list[i].life, Life::Errored { .. })) else {
        return false;
    };
    drive(app, i, LifeEvent::Load);
    true
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowDisposePhase {
    #[default]
    Running,
    Disposed,
}

pub static WINDOW_DISPOSE: opencode_kernel::Slot<WindowDisposePhase> = opencode_kernel::Slot::new();

fn fire_disposing(app: &App, half: &plugin::Half, script: &Script, reason: opencode_plugin_spec::DisposeReason) {
    let Some(vm) = script.vm_id() else { return };
    let fire = half.fire.borrow().get(&vm).cloned();
    let signal = half.signals.borrow().get(&(vm, "ctx.Disposing".to_owned())).cloned();
    if let (Some(fire), Some(signal)) = (fire, signal) {
        let reason_str = reason.as_str();
        cx::enter(app, || {
            script
                .spawn_fn_with(&fire, move |ctx| vec![signal.val(ctx), ctx.new_str(reason_str)], None)
                .ok();
        });
    }
}

pub fn dispose_window(app: &mut App, reason: opencode_plugin_spec::DisposeReason) {
    let slot = app.kernel.slots.get_mut(&WINDOW_DISPOSE);
    if *slot == WindowDisposePhase::Disposed {
        return;
    }
    *slot = WindowDisposePhase::Disposed;
    for i in 0..app.plugins.list.len() {
        let half = app.plugins.list[i].half.clone();
        if let Some(script) = app.plugins.list[i].script() {
            fire_disposing(app, &half, script, reason);
        }
        services::reap(&half, None);
        services::store::withdraw_owner(&half.id, plugin::Kind::Window, None);
        services::browser_contract::revoke_half(&half.token, None);
    }
    opencode_plugin_runtime::process::flush_detached(std::time::Duration::from_millis(300));
}

fn stop(app: &mut App, i: usize, script: Script) {
    let id = app.plugins.list[i].manifest.id.clone();
    app.plugins.restarts.due.retain(|(k, _)| *k != id);
    let half = app.plugins.list[i].half.clone();
    fire_disposing(app, &half, &script, opencode_plugin_spec::DisposeReason::Disable);
    drop(script);
    half.adopted_vm.set(None);
    *half.contribs.borrow_mut() = plugin::Contribs::default();
    services::reap(&half, None);
    services::store::withdraw_owner(&half.id, plugin::Kind::Window, None);
    services::browser_contract::revoke_half(&half.token, None);
    crate::plugin_host::native::embeds::reap_plugin(app, &half.id, None);
    crate::plugin_host::aux_windows::reap_plugin(app, &half.id, None);
    crate::plugin_host::services::composer_state::reap_plugin(app, &half.id, None);
    crate::plugin_host::native::custom_diff::reap_plugin(app, &half.id, None);
    crate::plugin_host::ui::virtual_list::clear_plugin(app, &half.id);
    app.plugins.clear_model_badges(&half.id, None);
    app.plugins.shared.images.borrow_mut().forget(&half.id);
    app.plugins.shared.videos.borrow_mut().forget(&half.id);
    app.plugins.shared.audio.borrow_mut().forget(&half.id);
    services::notifications::reap_window(app, &half.id, None);
    crate::plugin_host::icons::clear_plugin(&half.id);
    app.plugins.overlay.close_for(&half.id);
    crate::plugin_host::ui::tooltip::clear_plugin(app, &half.id);
    crate::plugin_host::ui::dnd::clear_plugin(app, &half.id);
    crate::plugin_host::ui::split_pane::clear_plugin(app, &half.id);
    services::ui::clear_plugin_scroll(app, &half.id);
    opencode_ui::themes::unregister_plugin(&half.id);
    if app.settings.theme.starts_with(&format!("{}:", half.id)) {
        opencode_ui::themes::set_active(opencode_ui::themes::DEFAULT);
    }
    if app.plugins.dialog.as_ref().is_some_and(|d| d.plugin == half.id) {
        app.plugins.dialog = None;
        opencode_kernel::AppOverlays::on_overlay_closed(app, "plugin.dialog");
    }
    cx::cancel_plugin_requests(app, &half.id, false);
    crate::plugin_host::ui::prompt_dialog::cancel_plugin(app, &half.id, None);
}

pub fn reload(app: &mut App, i: usize, prepared: Option<hot::Prepared>) {
    let p = &app.plugins.list[i];
    if !p.running() && !matches!(p.life, Life::Errored { .. }) {
        return;
    }
    let prepared = match prepared {
        Some(prep) => prep,
        None if p.origin.dir().is_some() => {
            let (origin, manifest, id, deliver) = (p.origin.clone(), p.manifest.clone(), p.manifest.id.clone(), app.deliverer());
            tasks::run(move || {
                let prepared = hot::prepare(&origin, &manifest);
                deliver(Box::new(move |app: &mut App, tx: &mut Tx| {
                    let Some(i) = app.plugins.find(&id) else { return };
                    match prepared {
                        Ok(prep) => reload(app, i, Some(prep)),
                        Err(e) => console::push(&id, LogLevel::Error, &e),
                    }
                    tx.instant();
                }));
            });
            return;
        }
        None => match hot::prepare(&p.origin, &p.manifest) {
            Ok(prep) => prep,
            Err(e) => return console::push(&p.manifest.id, LogLevel::Error, &e),
        },
    };
    if let Origin::Dir { dir, .. } = &p.origin {
        app.plugins.list[i].origin = Origin::Dir { dir: dir.clone(), files: prepared.files.clone().into() };
    }
    if app.plugins.list[i].tier.needs_trust() {
        step_trust(app, i, TrustEvent::FilesChanged(prepared.hash.clone()));
        if !app.plugins.list[i].trust.allows() {
            app_half::stop(&app.plugins.list[i].manifest.id.clone());
            return drive(app, i, LifeEvent::NeedTrust);
        }
    }
    let p = &app.plugins.list[i];
    if matches!(p.life, Life::Errored { .. }) {
        return drive(app, i, LifeEvent::Reload);
    }
    *p.half.catalogs.borrow_mut() = prepared.catalogs;
    sources::intern_icons(&p.manifest.id, &prepared.files);
    drive(app, i, LifeEvent::Reload);
    let p = &app.plugins.list[i];
    let Some(script) = p.script() else { return };
    let half = p.half.clone();
    let result = cx::enter(app, || script.reload_compiled(prepared.sources, prepared.compiled, prepared.compile));
    let vm = script.vm_id();
    let id = app.plugins.list[i].manifest.id.clone();
    let outcome = match result {
        Ok(report) => {
            half.adopt(vm);
            finish_adopted(app, i, vm, None);
            console::reloaded(&id, report);
            Ok(())
        }
        Err(e) => {
            half.made.borrow_mut().take();
            Err(e.message)
        }
    };
    drive(app, i, LifeEvent::Reloaded(outcome));
}

fn finish_adopted(app: &mut App, i: usize, vm: Option<u64>, tx: Option<&mut Tx>) {
    let id = app.plugins.list[i].manifest.id.clone();
    let half = app.plugins.list[i].half.clone();
    services::reap(&half, vm);
    app.plugins.shared.images.borrow_mut().reap_vm(&id, vm);
    app.plugins.shared.videos.borrow_mut().reap_vm(&id, vm);
    app.plugins.shared.audio.borrow_mut().reap_vm(&id, vm);
    services::notifications::reap_window(app, &id, vm);
    services::store::withdraw_owner(&id, plugin::Kind::Window, vm);
    services::browser_contract::revoke_half(&half.token, vm);
    crate::plugin_host::native::embeds::reap_plugin(app, &id, vm);
    crate::plugin_host::aux_windows::reap_plugin(app, &id, vm);
    crate::plugin_host::services::composer_state::reap_plugin(app, &id, vm);
    crate::plugin_host::native::custom_diff::reap_plugin(app, &id, vm);
    crate::plugin_host::ui::virtual_list::clear_plugin(app, &id);
    app.plugins.clear_model_badges(&id, vm);
    crate::plugin_host::ui::tooltip::clear_plugin(app, &id);
    crate::plugin_host::ui::dnd::clear_plugin(app, &id);
    crate::plugin_host::ui::split_pane::clear_plugin(app, &id);
    cx::cancel_plugin_requests(app, &half.id, true);
    crate::plugin_host::ui::prompt_dialog::cancel_plugin(app, &half.id, tx);
    if app.plugins.dialog.as_ref().is_some_and(|d| {
        *d.plugin == *id && !half.contribs.borrow().dialogs.iter().any(|c| c.spec.id == d.id)
    }) {
        app.plugins.dialog = None;
        opencode_kernel::AppOverlays::on_overlay_closed(app, "plugin.dialog");
    }
}

pub(super) fn adopt_card_reload(app: &mut App, half: &std::rc::Rc<plugin::Half>, mut tx: Option<&mut Tx>) {
    let Some(i) = app.plugins.list.iter().position(|p| std::rc::Rc::ptr_eq(&p.half, half)) else {
        half.made.borrow_mut().take();
        return;
    };
    let vm = app.plugins.list[i].script().and_then(Script::vm_id);
    if !half.adopt(vm) {
        return;
    }
    finish_adopted(app, i, vm, tx.as_deref_mut());
    bump();
    rune::Tracked::touch(&app.plugins);
    crate::plugin_host::contrib::sync(app);
    if let Some(tx) = tx {
        tx.instant();
    }
}

pub fn poll(app: &mut App, fresh: bool, tx: &mut Tx) -> bool {
    let entry_epoch = epoch();
    servers::poll_actions(app, tx);
    let now = *app.clock;
    mark(&app.plugins, now);
    let asked = app.plugins.asked.replace(false);
    let mut changed = false;
    let focused_pill = tx.focused().and_then(|k| k.strip_prefix("plugin-titlebar-"));
    if app.plugins.titlebar_focus.as_deref() != focused_pill {
        app.plugins.titlebar_focus = focused_pill.map(str::to_owned);
        changed = true;
    }
    changed |= dormant::poll(app, tx);
    changed |= poll_restarts(app, tx);
    if app.plugins.boot.later().is_empty() {
        dormant::save(app);
    }
    changed |= app_half::poll(app, now, tx);
    #[cfg(feature = "alloc-sites")]
    super::memory::publish_vms(app);
    project_request::poll(app, tx);
    changed |= app.plugins.shared.images.borrow_mut().poll();
    changed |= app.plugins.shared.videos.borrow_mut().poll();
    changed |= app.plugins.shared.audio.borrow_mut().poll();
    let audio_levels = app.plugins.shared.audio.borrow_mut().take_level_updates();
    let video_changes = app.plugins.shared.videos.borrow_mut().take_changed();
    changed |= crate::plugin_host::ui::tooltip::poll(app, tx);
    changed |= crate::plugin_host::native::embeds::poll(app, tx);
    let embed_messages = crate::plugin_host::native::embeds::take_messages(app);
    changed |= crate::plugin_host::services::timeline::poll(app, tx);
    changed |= crate::plugin_host::services::composer_state::poll_route(app);
    if let Overlay::Popover { flyout, .. } = &app.plugins.overlay
        && let Some((attempt, due)) = flyout.due()
        && now + 1e-9 >= due
    {
        requests::step_flyout(app, None, FlyoutEvent::AimDue { attempt }, tx);
        changed = true;
    }
    let saves = app.plugins.watcher.as_ref().map(hot::Watcher::take).unwrap_or_default();
    for (i, event) in saves {
        let hot = std::mem::replace(&mut app.plugins.list[i].hot, Hot::Idle);
        let (hot, effects) = hot.step(event);
        app.plugins.list[i].hot = hot;
        for effect in effects {
            match effect {
                HotEffect::Prewarm => {
                    if let Some(script) = app.plugins.list[i].script() {
                        cx::enter(app, || script.prewarm());
                    }
                }
                HotEffect::Swap(prepared) => reload(app, i, Some(*prepared)),
                HotEffect::Report(e) => console::push(&app.plugins.list[i].manifest.id, LogLevel::Error, &e),
            }
            changed = true;
        }
    }
    let events = std::mem::take(&mut *app.plugins.events.borrow_mut());
    let mut delivered = false;
    for i in 0..app.plugins.list.len() {
        let p = &app.plugins.list[i];
        let Some(vm) = p.script().and_then(Script::vm_id) else { continue };
        let half = p.half.clone();
        let before = half.epoch.get();
        let mut ran = false;
        for (signal, args) in services::process::drain(&half, vm) {
            ran |= fire_value(app, i, signal, args);
        }
        let (watch_events, watch_more) = services::workspace::drain(&half, vm);
        for (signal, args) in watch_events {
            ran |= fire_value(app, i, signal, args);
        }
        let (ws_events, ws_more) = services::websocket::drain(&half, vm);
        for (signal, payload) in ws_events {
            ran |= fire_ws(app, i, signal, payload);
        }
        if (watch_more || ws_more) && let Some(w) = &app.plugins.waker {
            w();
        }
        let caught = if app.plugins.dormant.catch_up.contains_key(&*half.id) {
            app.plugins.dormant.catch_up.remove(&*half.id).unwrap_or_default()
        } else {
            Vec::new()
        };
        let active_srv = (!caught.is_empty() || !events.is_empty())
            .then(|| services::session::server_id(crate::servers::runtime::active(app)));
        for (srv, ty, data) in caught.iter().chain(&events) {
            let listeners: Vec<JsVal> = half
                .events
                .borrow()
                .iter()
                .filter(|(v, prefix, server, _)| {
                    *v == vm
                        && ty.starts_with(prefix.as_str())
                        && match server.as_deref() {
                            Some("*") => true,
                            Some(f) => f == srv,
                            None => active_srv.as_deref() == Some(srv.as_str()),
                        }
                })
                .map(|(_, _, _, s)| s.clone())
                .collect();
            for signal in listeners {
                let event = services::map([
                    ("type", Data::String(ty.clone())),
                    ("data", services::json_to_data(data)),
                    ("serverId", Data::String(srv.clone())),
                ]);
                ran |= fire_value(app, i, signal, Data::List(vec![event]));
            }
        }
        for (plugin_id, handle_id) in &video_changes {
            if *plugin_id == *half.id {
                ran |= fire_named(app, i, "Video.Changed", Data::Integer(i64::from(*handle_id)));
            }
        }
        for lv in &audio_levels {
            if lv.plugin == *half.id && lv.vm == Some(vm) {
                ran |= fire_named(app, i, &format!("Audio.Capture.{}.Level", lv.capture_id), Data::Number(lv.level));
            }
        }
        for (plugin_id, msg_vm, embed_id, payload) in &embed_messages {
            if *plugin_id == half.id && *msg_vm == Some(vm) {
                ran |= fire_named(
                    app,
                    i,
                    "Embeds.Message",
                    Data::List(vec![Data::String(embed_id.clone()), payload.clone()]),
                );
            }
        }
        let cur_closed_seq = services::app_meta::host_window_closed_seq();
        let cur_removed_seq = services::app_meta::workspace_removed_seq();
        let broadcast_pending =
            half.host_window_closed_seq.get() != cur_closed_seq || half.workspace_removed_seq.get() != cur_removed_seq;
        if fresh || changed || delivered || ran || broadcast_pending {
            ran |= services::fire_watched(app, i, vm);
        }
        half.host_window_closed_seq.set(cur_closed_seq);
        half.workspace_removed_seq.set(cur_removed_seq);
        let p = &app.plugins.list[i];
        let Some(script) = p.script() else { continue };
        ran |= cx::enter(app, || script.poll(now, tx));
        delivered |= ran;
        changed |= half.epoch.get() != before || (!half.owns_redraw && ran);
    }
    requests::carry_out(app, tx);
    changed |= crate::plugin_host::aux_windows::sync_renders(app, tx);
    changed |= entry_epoch != epoch();
    if changed {
        rune::Tracked::touch(&app.plugins);
    }
    app.plugins.clock.set(now);
    if app.plugins.synced.get() != epoch() {
        app.plugins.synced.set(epoch());
        crate::plugin_host::contrib::sync(app);
    }
    changed || asked
}

fn fire_value(app: &App, i: usize, signal: JsVal, args: Data) -> bool {
    let p = &app.plugins.list[i];
    let (Some(script), Some(vm)) = (p.script(), p.script().and_then(Script::vm_id)) else { return false };
    let Some(fire) = p.half.fire.borrow().get(&vm).cloned() else { return false };
    let args = match args {
        Data::List(items) => items,
        other => vec![other],
    };
    cx::enter(app, || {
        script
            .spawn_fn_with(
                &fire,
                move |ctx| {
                    let mut vals = Vec::with_capacity(1 + args.len());
                    vals.push(signal.val(ctx));
                    for item in &args {
                        vals.push(item.to_val(ctx));
                    }
                    vals
                },
                None,
            )
            .is_ok()
    })
}

fn fire_ws(app: &App, i: usize, signal: JsVal, payload: opencode_plugin_runtime::websocket::WsPayload) -> bool {
    let p = &app.plugins.list[i];
    let (Some(script), Some(vm)) = (p.script(), p.script().and_then(Script::vm_id)) else { return false };
    let Some(fire) = p.half.fire.borrow().get(&vm).cloned() else { return false };
    cx::enter(app, || {
        script
            .spawn_fn_with(
                &fire,
                move |ctx| {
                    let mut vals = vec![signal.val(ctx)];
                    vals.extend(payload.into_js_args(ctx));
                    vals
                },
                None,
            )
            .is_ok()
    })
}

pub fn fire_named(app: &App, i: usize, name: &str, payload: Data) -> bool {
    let p = &app.plugins.list[i];
    let Some(vm) = p.script().and_then(Script::vm_id) else { return false };
    let Some(signal) = p.half.signals.borrow().get(&(vm, name.to_owned())).cloned() else { return false };
    fire_value(app, i, signal, payload)
}

pub fn toggle(app: &mut App, id: &str, tx: &mut Tx) {
    tx.instant();
    let Some(i) = app.plugins.find(id) else { return };
    let p = &app.plugins.list[i];
    match &p.life {
        Life::Running(_) | Life::Reloading(_) | Life::Errored { .. } | Life::AwaitingTrust | Life::Dormant => {
            dormant::forget(app, id);
            drive(app, i, LifeEvent::Disable);
            app_half::stop(id);
            server_sources::forget(id);
            app.plugins.disabled.insert(id.to_owned());
            step_trust(app, i, TrustEvent::Revoke);
        }
        Life::Disabled => {
            let allows = p.trust.allows();
            app.plugins.disabled.remove(id);
            if allows {
                drive(app, i, LifeEvent::Load);
            } else {
                step_trust(app, i, TrustEvent::Ask);
                drive(app, i, LifeEvent::NeedTrust);
            }
        }
        Life::Discovered | Life::Loading | Life::Refused(_) => return,
    }
    save_record(app, id, None);
}

pub fn step_trust(app: &mut App, i: usize, event: TrustEvent) {
    let trust = std::mem::replace(&mut app.plugins.list[i].trust, Trust::NotNeeded);
    let (trust, effects) = trust.step(event);
    app.plugins.list[i].trust = trust;
    let id = app.plugins.list[i].manifest.id.clone();
    for effect in effects {
        match effect {
            TrustEffect::Save(hash) => {
                app.plugins.disabled.remove(&id);
                app.plugins.trusted.insert(id.clone(), hash);
                let who = id.clone();
                save_record(
                    app,
                    &id,
                    Some(Box::new(move |app: &mut App, tx: &mut Tx, result| {
                        if let Some(i) = app.plugins.find(&who) {
                            step_trust(app, i, TrustEvent::Saved(result));
                        }
                        tx.instant();
                    })),
                );
            }
            TrustEffect::Forget => {
                app.plugins.trusted.remove(&id);
            }
            TrustEffect::Load => drive(app, i, LifeEvent::Load),
            TrustEffect::Report(e) => console::push(&id, LogLevel::Error, &e),
        }
    }
}