
use std::collections::BTreeMap;
use std::time::Duration;

pub use opencode_plugin_runtime::dormant::{Asleep, Record, Wait, Why};
use opencode_plugin_runtime::dormant::{Records, RecordsEffect, RecordsEvent, contribs_of, parse_records, record_kinds};
use rune::Tx;

use super::plugin::Contribs;
use crate::App;
use crate::plugin_host::{Life, LifeEvent, Overlay, PluginHost, Tier, bump, drive, tasks};

const KEPT_EVENTS: usize = 256;

#[derive(Default)]
pub struct Dormant {
    pub asleep: BTreeMap<String, Asleep>,
    records: Records,
    pub catch_up: BTreeMap<String, Vec<(String, String, serde_json::Value)>>,
    asked: std::cell::RefCell<Vec<(String, Wait)>>,
    watchdog_retries: BTreeMap<String, u8>,
}

impl Dormant {
    pub(super) fn ensure_read(&mut self) {
        if self.records.is_unread() {
            let found = read_file();
            self.records.step(RecordsEvent::Loaded(found));
        }
    }

    pub fn kept(&self, id: &str, hash: &str) -> Option<&Record> {
        let locale = opencode_i18n::locale().id();
        self.records.get(id).filter(|r| r.hash == hash && r.locale == locale)
    }

    pub fn record(&mut self, id: &str, hash: &str) -> Option<Record> {
        self.ensure_read();
        let locale = opencode_i18n::locale().id();
        self.records.get(id).filter(|r| r.hash == hash && r.locale == locale).cloned()
    }
}

const RECORDS: (&str, &str) = (crate::storage::DEV, "plugins.contributions");

fn panel_rows(record: &Record) -> impl Iterator<Item = &opencode_plugin_runtime::dormant::Entry> {
    record.window.get("menu_items").into_iter().flatten().filter(|e| e.spec.get("menu").and_then(|v| v.as_str()) == Some("session.panel"))
}

fn is_new_tab_slot(e: &opencode_plugin_runtime::dormant::Entry) -> bool {
    matches!(e.spec.get("at").and_then(|v| v.as_str()), Some("session.panel.new" | "session.panel.new.list"))
}

pub(super) fn launcher_needs(record: &Record) -> bool {
    let asks = |e: &opencode_plugin_runtime::dormant::Entry, name: &str| e.fns.iter().any(|f| f == name);
    let panel = record.window.get("panels").is_some_and(|es| es.iter().any(|e| !asks(e, "list") && asks(e, "enabled") && e.spec.get("launcher").and_then(|v| v.as_bool()) != Some(false)));
    let new_tab_slot = record.window.get("slots").is_some_and(|es| es.iter().any(is_new_tab_slot));
    panel || new_tab_slot || panel_rows(record).any(|e| asks(e, "when"))
}
fn read_file() -> Option<BTreeMap<String, Record>> {
    let text = crate::storage::text(RECORDS.0, RECORDS.1)?;
    Some(parse_records(&text))
}

fn forget_old_file() {
    let Some(cache) = crate::dirs::cache() else { return };
    tasks::run(move || {
        for name in ["plugin-contributions.json", "plugin-contributions.json.tmp"] {
            std::fs::remove_file(cache.join(name)).ok();
        }
    });
}

pub fn note_started(app: &mut App, i: usize) {
    let p = &app.plugins.list[i];
    let Some(hash) = super::sources::files_hash(&p.manifest.id, &p.origin, p.tier) else { return };
    let id = p.manifest.id.clone();
    let app_half = super::app_half::each(|a| (*a.half.id == *id).then(|| record_kinds(&a.half.contribs.borrow(), &["menubar_items", "mcp_tools"]))).into_iter().next().unwrap_or_default();
    let vm = p.script().and_then(rune_psychoscript::Script::vm_id);
    let mut signals: Vec<String> = p
        .half
        .signals
        .borrow()
        .keys()
        .filter(|(v, name)| Some(*v) == vm && !name.starts_with("ctx.") && !name.starts_with("editor."))
        .map(|(_, name)| name.clone())
        .collect();
    signals.sort();
    signals.dedup();
    let record = Record {
        hash,
        locale: opencode_i18n::locale().id().to_owned(),
        window: record_kinds(&p.half.contribs.borrow(), &[]),
        app: app_half,
        events: p.half.events.borrow().iter().map(|(_, prefix, _, _)| prefix.clone()).collect(),
        signals,
    };
    let d = &mut app.plugins.dormant;
    d.ensure_read();
    d.records.step(RecordsEvent::Note { id, record });
}

pub fn save(app: &mut App) {
    if !app.plugins.dormant.records.is_dirty() {
        return;
    }
    if let Some(RecordsEffect::Write { json, forget_old_file: clean_old }) = app.plugins.dormant.records.step(RecordsEvent::Save) {
        crate::storage::set(RECORDS.0, RECORDS.1, json);
        if clean_old {
            forget_old_file();
        }
    }
}

pub fn doze(app: &mut App, i: usize, record: Record, background: bool) {
    let p = &app.plugins.list[i];
    let id = p.manifest.id.clone();
    super::sources::intern_icons(&id, &p.origin.files());
    *p.half.contribs.borrow_mut() = contribs_of(&record.window);
    p.half.epoch.set(p.half.epoch.get() + 1);
    let wait = if background { Wait::Idle } else { Wait::FirstUse };
    app.plugins.dormant.asleep.insert(id, Asleep { record, wait, ..Asleep::default() });
    drive(app, i, LifeEvent::Doze);
    let id = app.plugins.list[i].manifest.id.clone();
    let app_half = contribs_of(&app.plugins.dormant.asleep[&id].record.app);
    APP_HALVES.with_borrow_mut(|a| a.push((id, app_half)));
}

pub fn sleep_unused(app: &mut App) {
    if app.other_windows() || app.settings_open() {
        return;
    }
    let running: Vec<(usize, String)> = app.plugins.list.iter().enumerate()
        .filter(|(_, p)| p.tier == Tier::Bundled && matches!(p.life, Life::Running(_)) && !super::boot::background(&p.manifest.id))
        .map(|(i, p)| (i, p.manifest.id.clone()))
        .collect();
    for (i, id) in running {
        if busy(app, i, &id) {
            continue;
        }
        let p = &app.plugins.list[i];
        let Some(hash) = super::sources::files_hash(&id, &p.origin, p.tier) else { continue };
        let Some(record) = app.plugins.dormant.record(&id, &hash) else { continue };
        drive(app, i, LifeEvent::Sleep);
        super::app_half::stop(&id);
        doze(app, i, record, false);
        eprintln!("plugins: {id} sleeps again (nothing shows it)");
    }
}

fn busy(app: &App, i: usize, id: &str) -> bool {
    let half = &app.plugins.list[i].half;
    let overlay = match &app.plugins.overlay {
        Overlay::Popover { plugin, .. } | Overlay::PillMenu { plugin, .. } => &**plugin == id,
        Overlay::Closed => false,
    };
    half.procs.is_busy() || half.sockets.is_busy() || half.watchers.is_busy() || !half.held.borrow().is_empty()
        || app.plugins.shared.audio.borrow().is_busy_for(id)
        || app.plugins.dialog.as_ref().is_some_and(|d| &*d.plugin == id) || overlay
        || super::app_half::each(|a| {
            (&*a.half.id == id).then(|| {
                a.half.procs.is_busy() || a.half.sockets.is_busy() || a.half.watchers.is_busy() || !a.half.held.borrow().is_empty()
            })
        }).into_iter().any(|b| b)
}

fn release_app_half(id: &str) {
    APP_HALVES.with_borrow_mut(|a| {
        if let Some(at) = a.iter().position(|(owner, _)| owner == id) {
            a.remove(at);
        }
    });
}

pub fn close(host: &PluginHost) {
    for id in host.dormant.asleep.keys() {
        release_app_half(id);
    }
}

thread_local! {
    static APP_HALVES: std::cell::RefCell<Vec<(String, Contribs)>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn each_app_half<R>(mut f: impl FnMut(&str, &Contribs) -> Option<R>) -> Vec<R> {
    let running: Vec<String> = super::app_half::each(|a| Some(a.half.id.to_string()));
    APP_HALVES.with_borrow(|a| {
        let mut seen: Vec<&str> = Vec::new();
        let mut out = Vec::new();
        for (id, c) in a {
            if running.contains(id) || seen.contains(&id.as_str()) {
                continue;
            }
            seen.push(id);
            out.extend(f(id, c));
        }
        out
    })
}

fn debug_held(id: &str) -> bool {
    #[cfg(debug_assertions)]
    {
        id == "updater"
            && std::env::var_os("OPENCODE_RUNE_HOLD_UPDATER_DORMANT").is_some()
            && std::env::var_os("RUNE_DIRS_ROOT").is_some()
    }
    #[cfg(not(debug_assertions))]
    {
        let _ = id;
        false
    }
}

pub fn wake(app: &mut App, id: &str, why: Why) -> bool {
    if debug_held(id) {
        return false;
    }
    let Some(i) = app.plugins.find(id).filter(|&i| matches!(app.plugins.list[i].life, Life::Dormant)) else { return false };
    let started = rune::time::Instant::now();
    let asleep = app.plugins.dormant.asleep.remove(id).unwrap_or_default();
    release_app_half(id);
    *app.plugins.list[i].half.contribs.borrow_mut() = Contribs::default();
    drive(app, i, LifeEvent::Load);
    let pending = app.plugins.events.borrow().clone();
    let kept: Vec<_> = asleep.events.into_inner().into_iter().filter(|e| !pending.contains(e)).collect();
    let caught = kept.len();
    if !kept.is_empty() {
        app.plugins.dormant.catch_up.entry(id.to_owned()).or_default().extend(kept);
    }
    let running = app.plugins.list[i].running();
    let when = match why { Why::Use => "first use", Why::Near => "next turn (a session near, or a surface showing it)", Why::Idle => "idle time" };
    eprintln!("plugins: started {id} at its {when} in {} us; {caught} server events kept while it slept go to it", started.elapsed().as_micros());
    rune::marks::mark(Box::leak(format!("plugin.{id}.woke").into_boxed_str()));
    bump();
    running
}

pub fn forget(app: &mut App, id: &str) {
    app.plugins.dormant.catch_up.remove(id);
    if app.plugins.dormant.asleep.remove(id).is_some() {
        if let Some(half) = app.plugins.half(id) {
            *half.contribs.borrow_mut() = Contribs::default();
        }
        release_app_half(id);
    }
}

pub fn wake_owners(app: &mut App, owns: impl Fn(&Contribs) -> bool) -> bool {
    let ids: Vec<String> = app.plugins.dormant.asleep.keys().filter(|id| app.plugins.half(id).is_some_and(|h| owns(&h.contribs.borrow()))).cloned().collect();
    let app_ids: Vec<String> = each_app_half(|id, c| owns(c).then(|| id.to_owned()));
    let mut any = false;
    for id in ids.into_iter().chain(app_ids) {
        any |= wake(app, &id, Why::Use);
    }
    any
}

pub fn wake_signal(app: &mut App, signal: &str) -> bool {
    let ids: Vec<String> = app
        .plugins
        .dormant
        .asleep
        .iter()
        .filter(|(_, a)| a.record.signals.iter().any(|s| s == signal))
        .map(|(id, _)| id.clone())
        .collect();
    let mut any = false;
    for id in ids {
        any |= wake(app, &id, Why::Use);
    }
    any
}

pub fn wake_kind(app: &mut App, kind: &str, fns: &[&str]) -> bool {
    super::boot::doze_owed(app);
    let adopted = match kind {
        "commands" => super::boot::adopt_later_kinds(app, &["Command"]),
        "menu_items" => super::boot::adopt_later_kinds(app, &["MenuItem"]),
        _ => false,
    };
    let ids: Vec<String> = app.plugins.dormant.asleep.iter().filter(|(_, a)| a.record.window.get(kind).is_some_and(|es| es.iter().any(|e| e.fns.iter().any(|f| fns.contains(&f.as_str()))))).map(|(id, _)| id.clone()).collect();
    let mut woke = false;
    for id in ids {
        woke |= wake(app, &id, Why::Use);
    }
    adopted || woke
}

pub fn wake_settings(app: &mut App) -> bool {
    super::boot::doze_owed(app);
    let adopted = super::boot::adopt_later_kinds(app, &["Command", "Setting", "SettingsPage"]);
    let woke = wake_owners(app, |c| !c.settings.is_empty() || !c.settings_pages.is_empty());
    let retried = retry_timed_out_settings(app);
    adopted || woke || retried
}

fn retry_timed_out_settings(app: &mut App) -> bool {
    const MAX_RETRIES: u8 = 1;
    let ids: Vec<(usize, String)> = app
        .plugins
        .list
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            p.tier == Tier::Bundled
                && !app.plugins.disabled.contains(&p.manifest.id)
                && matches!(&p.life, Life::Errored { error, .. } if error.contains("watchdog"))
                && super::sources::contributions(&p.manifest.id).iter().any(|k| matches!(*k, "Setting" | "SettingsPage"))
                && app.plugins.dormant.watchdog_retries.get(&p.manifest.id).copied().unwrap_or(0) < MAX_RETRIES
        })
        .map(|(i, p)| (i, p.manifest.id.clone()))
        .collect();
    let mut any = false;
    for (i, id) in ids {
        let n = app.plugins.dormant.watchdog_retries.entry(id.clone()).or_insert(0);
        *n += 1;
        eprintln!("plugins: retrying {id} on Settings open after startup watchdog (attempt {n}/{MAX_RETRIES})");
        drive(app, i, LifeEvent::Load);
        any = true;
    }
    any
}

pub fn recorded_fn(app: &App, id: &str, kind: &str, key: &str, name: &str) -> bool {
    app.plugins.dormant.asleep.get(id).and_then(|a| a.record.window.get(kind)).is_some_and(|es| es.iter().any(|e| e.key == key && e.fns.iter().any(|f| f == name)))
}

pub fn wake_launchers(app: &mut App) -> bool {
    let adopted = super::boot::adopt_later_kinds(app, &["Panel", "MenuItem", "Slot"]);
    let ids: Vec<String> = app.plugins.dormant.asleep.iter().filter(|(_, a)| launcher_needs(&a.record)).map(|(id, _)| id.clone()).collect();
    let mut woke = false;
    for id in ids {
        woke |= wake(app, &id, Why::Use);
    }
    adopted || woke
}

pub fn want(app: &App, id: &str) {
    if wants(app, id, Wait::Idle) {
        let first = {
            let mut w = app.plugins.dormant.asked.borrow_mut();
            let empty = w.is_empty();
            push_once(&mut w, id, Wait::Idle);
            empty
        };
        if first && let Some(wake) = &*app.waker {
            wake();
        }
    }
}

pub fn want_now(app: &App, id: &str) {
    if wants(app, id, Wait::Next) {
        let first = {
            let mut w = app.plugins.dormant.asked.borrow_mut();
            let empty = w.is_empty();
            push_once(&mut w, id, Wait::Next);
            empty
        };
        if first && let Some(wake) = &*app.waker {
            wake();
        }
    }
}

fn wants(app: &App, id: &str, to: Wait) -> bool {
    if id == "debug" && !super::first_screen::debug_bar_shown() {
        return false;
    }
    app.plugins.dormant.asleep.get(id).is_some_and(|a| a.wait < to)
}

fn push_once(list: &mut Vec<(String, Wait)>, id: &str, to: Wait) {
    match list.iter_mut().find(|(x, _)| x == id) {
        Some((_, w)) => *w = (*w).max(to),
        None => list.push((id.to_owned(), to)),
    }
}

pub(super) fn shows_launchers(app: &App, session: &str) -> bool {
    let side_state = app.kernel.slots.get(&crate::panels::SIDE);
    let session = app.panel_root(session);
    let st = side_state.sessions.get(session);
    let side_open = if app.settings.shared_side_panel {
        side_state.shared_open.unwrap_or(false)
    } else {
        st.is_some_and(|st| st.visibility.open())
    };
    if !side_open {
        return false;
    }
    let has_side_tab = st.is_some_and(|st| {
        st.tab_state.tabs.all.iter().any(|k| st.tab_state.tabs.panes.get(k).copied().unwrap_or(crate::panels::SessionPane::Side) != crate::panels::SessionPane::Bottom)
    });
    !has_side_tab || side_state.adding.iter().any(|n| n.session_id == session)
}

fn for_session(app: &App, session: &str) -> Vec<String> {
    let side = app.kernel.slots.get(&crate::panels::SIDE).sessions.get(app.panel_root(session));
    let with_tabs: Vec<&str> = side.map(|side| side.tab_state.tabs.all.iter().filter_map(|k| crate::panels::tabs::split_panel_key(k).map(|(plugin, _)| plugin)).collect()).unwrap_or_default();
    let files = with_tabs.contains(&"file");
    let on_new_tab = shows_launchers(app, session);
    let has = |a: &Asleep, kind: &str| a.record.window.get(kind).is_some_and(|es| !es.is_empty());

    app.plugins
        .dormant
        .asleep
        .iter()
        .filter(|(id, a)| {
            let non_new_tab_slot = a.record.window.get("slots").is_some_and(|es| es.iter().any(|e| !is_new_tab_slot(e)));
            let slot = non_new_tab_slot && (id.as_str() != "debug" || super::first_screen::debug_bar_shown());
            let launcher = on_new_tab && launcher_needs(&a.record);
            slot || has(a, "composer_pills") || with_tabs.contains(&id.as_str()) || (files && has(a, "file_viewers")) || launcher
        })
        .map(|(id, _)| id.clone())
        .collect()
}

pub fn wake_for_route(app: &mut App, session: &str) {
    if shows_launchers(app, session) {
        super::boot::adopt_later_kinds(app, &["Panel", "MenuItem"]);
    }
    for id in for_session(app, session) {
        wake(app, &id, Why::Use);
    }
}

pub fn near_session(app: &App, session: &str) {
    let mut asked = app.plugins.dormant.asked.borrow_mut();
    for id in for_session(app, session) {
        push_once(&mut asked, &id, Wait::Next);
    }
}

pub fn want_pills(app: &App) -> bool {
    let mut asked = app.plugins.dormant.asked.borrow_mut();
    let ids: Vec<&String> = app.plugins.dormant.asleep.iter().filter(|(_, a)| a.wait < Wait::Next && a.record.window.get("composer_pills").is_some_and(|es| !es.is_empty())).map(|(id, _)| id).collect();
    for id in &ids {
        push_once(&mut asked, id, Wait::Next);
    }
    !ids.is_empty()
}

pub fn buffer_event(app: &App, server_id: &str, ty: &str, data: &serde_json::Value) {
    for a in app.plugins.dormant.asleep.values().filter(|a| a.record.events.iter().any(|p| ty.starts_with(p.as_str()))) {
        let mut events = a.events.borrow_mut();
        if events.len() >= KEPT_EVENTS {
            events.pop_front();
        }
        events.push_back((server_id.to_owned(), ty.to_owned(), data.clone()));
    }
}

pub fn listens(app: &App, ty: &str) -> bool {
    app.plugins.dormant.asleep.values().any(|a| a.record.events.iter().any(|p| ty.starts_with(p.as_str())))
}

pub fn poll(app: &mut App, tx: &mut Tx) -> bool {
    let asked = std::mem::take(&mut *app.plugins.dormant.asked.borrow_mut());
    for (id, to) in asked {
        if let Some(a) = app.plugins.dormant.asleep.get_mut(&id) {
            a.wait = a.wait.max(to);
        }
    }
    if let Some(left) = crate::launch::trace::held() {
        if app.plugins.dormant.asleep.values().any(|a| a.wait > Wait::FirstUse) {
            tx.wake_after(left);
        }
        return false;
    }
    if tx.input_waiting() {
        if app.plugins.dormant.asleep.iter().any(|(id, a)| a.wait == Wait::Next && !debug_held(id)) {
            tx.wake_after(Duration::ZERO);
        } else if app.plugins.dormant.asleep.iter().any(|(id, a)| a.wait == Wait::Idle && !debug_held(id)) {
            tx.wake_after(crate::idle::AFTER);
        }
        return false;
    }
    let due = |wait: Wait| app.plugins.dormant.asleep.iter().find(|(id, a)| a.wait == wait && !debug_held(id)).map(|(id, _)| id.clone());
    if let Some(id) = due(Wait::Next) {
        wake(app, &id, Why::Near);
        if app.plugins.dormant.asleep.iter().any(|(id, a)| a.wait > Wait::FirstUse && !debug_held(id)) {
            tx.wake_after(Duration::ZERO);
        }
        return true;
    }
    let Some(id) = due(Wait::Idle) else { return false };
    let quiet = crate::idle::quiet_for();
    if quiet < crate::idle::AFTER {
        tx.wake_after(crate::idle::AFTER - quiet);
        return false;
    }
    if super::lifecycle::start_app_half(app, &id) {
        tx.wake_after(Duration::ZERO);
        return false;
    }
    wake(app, &id, Why::Idle);
    if app.plugins.dormant.asleep.iter().any(|(id, a)| a.wait > Wait::FirstUse && !debug_held(id)) {
        tx.wake_after(Duration::ZERO);
    }
    true
}

pub fn locale_changed(app: &mut App) {
    for a in app.plugins.dormant.asleep.values_mut() {
        a.wait = a.wait.max(Wait::Idle);
    }
}