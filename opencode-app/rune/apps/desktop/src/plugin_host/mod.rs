
pub mod aux_windows;
mod feature;
pub(crate) mod bridge;
pub mod native;
pub(crate) mod runtime;
pub mod services;
pub(crate) mod ui;

pub use opencode_plugin_runtime::{catalogs, flyout, icons, images, machines, process, tasks};

pub use bridge::{commands, console, cx, project_request, requests, server_sources, servers, stores};
pub(crate) use bridge::contrib;
pub use runtime::{app_half, sources, trust};
#[cfg(not(target_arch = "wasm32"))]
pub use runtime::types;
pub(crate) use runtime::{dormant, memory, plugin, vm};
pub use ui::{panels, surfaces};
pub(crate) use ui::editors;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use opencode_plugin_spec::Manifest;
use rune::Tx;
use rune_psychoscript::{Data, Script};

pub use catalogs::Catalogs;
pub use commands::{commands, key, run_command, run_slash, slash_commands};
pub use contrib::{
    code_block_actions, mcp_call, mcp_tools, mcp_tools_generation, menubar_items_in, open_link, run_menu_item,
    run_menubar, server_menu_items, settings_search,
};
pub use flyout::{Flyout, FlyoutEvent, Overlay};
pub use machines::{Hot, HotEffect, Life, LifeEffect, LifeEvent, Trust, TrustEffect, TrustEvent};
pub use plugin::Half;
pub use runtime::boot::{boot_builtin, doze_owed, ensure_plugin_running, first_frame, setup};
pub use runtime::lifecycle::{dispose_window, drive, fire_named, poll, reload, step_trust, toggle};
pub use servers::{
    ServerRec, all as contributed_servers, authenticating as server_authenticating, changed as servers_changed,
    connect as connect_server, cover as server_cover, row as server_row, stage as servers_stage,
};
pub use sources::{Origin, Tier};
pub use surfaces::{
    dialog_card, dialog_view_in, draft_composer_after_slots, file_viewer, has_live_settings_section, has_slot,
    home_main_slots, message_footer_slots, message_footer_version, message_menu_slots, pill_views, popover_view,
    settings_page, settings_page_actions, settings_page_icon, settings_page_ids, settings_page_key,
    settings_page_title, settings_pages, sidebar_header_slots, sidebar_items, sidebar_section_slots, slot, slot_with, titlebar_items,
    window_overlay_slots,
};
pub use trust::dialog as trust_dialog;
pub use ui::view::settings_section;

use crate::App;

thread_local! {
    static EPOCH: Cell<u64> = const { Cell::new(0) };
}

pub fn bump() {
    EPOCH.set(EPOCH.get().wrapping_add(1));
}

pub fn epoch() -> u64 {
    EPOCH.get()
}

pub fn surfaces_version(app: &App) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    epoch().hash(&mut h);
    crate::updater::revision(app).hash(&mut h);
    app.plugins.titlebar_hover.hash(&mut h);
    app.plugins.titlebar_drops.hash(&mut h);
    app.plugins.titlebar_focus.hash(&mut h);
    (*app.appearance_state.reduced_motion).hash(&mut h);
    let (mut reads_timeline_active, mut reads_composer_focus) = (false, false);
    for p in app.plugins.list.iter() {
        p.half.surface_version(p.script()).hash(&mut h);
        if !(reads_timeline_active && reads_composer_focus) {
            for deps in p.half.reads.borrow().values() {
                reads_timeline_active |= deps.contains(&cx::Dep::TimelineActive);
                reads_composer_focus |= deps.contains(&cx::Dep::ComposerFocus);
            }
        }
    }
    if reads_timeline_active {
        services::timeline::active_anchor_stamp(app).hash(&mut h);
    }
    if reads_composer_focus {
        let edit = &*app.composer;
        (app.has_composer(), app.settings_open(), edit.focused, edit.is_composing()).hash(&mut h);
    }
    h.finish()
}

pub struct Plugin {
    pub manifest: Manifest,
    pub origin: Origin,
    pub tier: Tier,
    pub life: Life,
    pub trust: Trust,
    pub hot: Hot,
    pub half: Rc<Half>,
}

impl Plugin {
    pub fn running(&self) -> bool {
        self.life.running()
    }

    pub fn script(&self) -> Option<&Script> {
        self.life.script()
    }

    pub fn adopted_script(&self) -> Option<&Script> {
        let script = self.script()?;
        (self.half.adopted_vm.get() == script.vm_id()).then_some(script)
    }
}

pub struct OpenDialog {
    pub plugin: Rc<str>,
    pub id: String,
    pub data: Data,
}

pub struct PluginMetrics {
    pub memory_kb: f64,
    pub render_us: f64,
    pub memo_hit_rate: f64,
}

pub(crate) struct PanelScale(Cell<f32>);

impl Default for PanelScale {
    fn default() -> Self {
        Self(Cell::new(1.0))
    }
}

impl PanelScale {
    pub(crate) fn get(&self) -> f32 {
        self.0.get()
    }

    pub(crate) fn replace(&self, scale: f32) -> f32 {
        self.0.replace(scale)
    }
}

pub(crate) type ModelBadgeMap = HashMap<String, (String, bool, Option<f64>)>;

#[derive(Default)]
pub struct PluginHost {
    pub list: Vec<Plugin>,
    disabled: BTreeSet<String>,
    trusted: BTreeMap<String, String>,
    shared: bridge::shared::Shared,
    checking: HashSet<String>,
    pub cover_visit: servers::CoverVisit,
    boot: runtime::boot::Boot,
    pub dormant: dormant::Dormant,
    pub(crate) restarts: runtime::lifecycle::Restarts,
    pub(crate) model_badges: BTreeMap<String, (u64, ModelBadgeMap)>,
    pub(crate) go_usage: BTreeMap<String, (u64, session_view::pickers::GoUsage)>,
    pub overlay: Overlay,
    pub dialog: Option<OpenDialog>,
    pub titlebar_hover: Option<&'static str>,
    pub titlebar_drops: BTreeMap<&'static str, u32>,
    pub titlebar_focus: Option<String>,
    pub window_blurred: Cell<bool>,
    pub editors: editors::Editors,
    pub waker: Option<rune::Waker>,
    pub dark: Cell<bool>,
    pub aim: flyout::Aim,
    pub force_focus: bool,
    pub asked: Cell<bool>,
    pub(crate) pending_requests: RefCell<Vec<(Rc<str>, cx::Request)>>,
    pub(crate) command_answers: RefCell<HashMap<String, cx::Answer>>,
    pub(crate) panel_answers: RefCell<HashMap<String, panels::AnswerEntry>>,
    pub(crate) panel_listed: RefCell<HashMap<(String, String, String), panels::Listed>>,
    pub(crate) last_usage: RefCell<HashMap<String, services::CachedUsage>>,
    pub(crate) panel_scale: PanelScale,
    pub(crate) panel_width: Cell<f32>,
    pub(crate) last_sidebar_panel_w: Cell<f32>,
    pub(crate) mcp_calls: RefCell<HashMap<u64, (opencode_kit::client_mcp::McpCall, rune::time::Instant)>>,
    pub(crate) next_mcp_call: Cell<u64>,
    events: RefCell<Vec<(String, String, serde_json::Value)>>,
    watcher: Option<runtime::hot::Watcher>,
    pub renders: Cell<u64>,
    pub hits: Cell<u64>,
    pub project: project_request::State,
    pub project_attempt: rune::machine::Attempt,
    clock: Cell<f64>,
    synced: Cell<u64>,
    baseline: RefCell<Vec<(String, (u64, u64))>>,
    mark_hits: Cell<(u64, u64)>,
}

impl PluginHost {
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn model_badge(&self, key: &str) -> Option<(String, bool)> {
        let mut fallback: Option<(String, bool)> = None;
        for (_, badges) in self.model_badges.values() {
            if let Some((label, critical, _)) = badges.get(key) {
                if *critical {
                    return Some((label.clone(), true));
                }
                if fallback.is_none() {
                    fallback = Some((label.clone(), false));
                }
            }
        }
        fallback
    }

    pub fn model_budget_left(&self, key: &str) -> Option<f64> {
        let mut lowest: Option<f64> = None;
        for (_, badges) in self.model_badges.values() {
            if let Some((_, _, Some(left))) = badges.get(key) {
                lowest = Some(lowest.map_or(*left, |cur| cur.min(*left)));
            }
        }
        lowest
    }

    pub fn set_model_badges(&mut self, plugin: &str, vm: u64, badges: ModelBadgeMap) {
        if badges.is_empty() {
            self.model_badges.remove(plugin);
        } else {
            self.model_badges.insert(plugin.to_owned(), (vm, badges));
        }
    }

    pub fn go_usage(&self) -> Option<session_view::pickers::GoUsage> {
        self.go_usage.values().next().map(|(_, go)| *go)
    }

    pub fn set_go_usage(&mut self, plugin: &str, vm: u64, go: Option<session_view::pickers::GoUsage>) {
        match go {
            Some(go) => { self.go_usage.insert(plugin.to_owned(), (vm, go)); }
            None => { self.go_usage.remove(plugin); }
        }
    }

    pub fn clear_model_badges(&mut self, plugin: &str, keep_vm: Option<u64>) {
        if self.model_badges.get(plugin).is_some_and(|(vm, _)| Some(*vm) != keep_vm) {
            self.model_badges.remove(plugin);
        }
        if self.go_usage.get(plugin).is_some_and(|(vm, _)| Some(*vm) != keep_vm) {
            self.go_usage.remove(plugin);
        }
    }

    pub fn half(&self, id: &str) -> Option<&Rc<Half>> {
        self.list.iter().find(|p| &*p.half.id == id).map(|p| &p.half)
    }

    pub fn find(&self, id: &str) -> Option<usize> {
        self.list.iter().position(|p| p.manifest.id == id)
    }

    pub fn is_builtin_plugin(&self, id: &str) -> bool {
        self.list.iter().any(|p| p.half.is_builtin(id) && p.running())
    }

    pub fn is_disabled(&self, id: &str) -> bool {
        self.disabled.contains(id)
    }

    pub fn is_deferred(&self, id: &str) -> bool {
        self.boot.later().iter().any(|f| f.manifest.id == id)
    }

    pub fn plugin_available(&self, id: &str) -> bool {
        if let Some(p) = self.list.iter().find(|p| p.manifest.id == id) {
            return p.life.listed();
        }
        !self.disabled.contains(id)
            && self
                .boot
                .later()
                .iter()
                .any(|f| f.manifest.id == id && f.tier == Tier::Bundled && f.error.is_none())
    }

    pub fn running(&self) -> impl Iterator<Item = (usize, &Plugin)> {
        self.list.iter().enumerate().filter(|(_, p)| p.running())
    }

    pub fn listed(&self) -> impl Iterator<Item = (usize, &Plugin)> {
        self.list.iter().enumerate().filter(|(_, p)| p.life.listed())
    }

    pub fn metrics(&self, id: &str) -> Option<PluginMetrics> {
        let script = self.list.iter().find(|p| p.manifest.id == id)?.script()?;
        let m = script.metrics();
        let calls = m.renders.max(1) as f64;
        Some(PluginMetrics {
            memory_kb: script.memory() as f64 / 1024.0,
            render_us: m.vm_time.as_secs_f64() * 1e6 / m.vm_calls.max(1) as f64,
            memo_hit_rate: self.hits.get() as f64 / (self.hits.get() as f64 + calls),
        })
    }
}

pub fn notify_picker_opening(app: &mut App, kind: crate::pickers::Kind, tx: &mut Tx) {
    notify_picker_inner(app, kind, false, tx);
}

pub(crate) fn notify_picker_after_boot(app: &mut App, kind: crate::pickers::Kind, tx: &mut Tx) {
    notify_picker_inner(app, kind, true, tx);
}

fn notify_picker_inner(app: &mut App, kind: crate::pickers::Kind, only_new: bool, tx: &mut Tx) {
    use std::hash::{Hash, Hasher};
    const SIGNAL: &str = "Composer.PickerChanged";
    let already_running: HashSet<String> = if only_new {
        app.plugins.running().map(|(_, p)| p.manifest.id.clone()).collect()
    } else {
        HashSet::new()
    };
    runtime::boot::doze_owed(app);
    runtime::boot::adopt_later_signal(app, SIGNAL);
    dormant::wake_signal(app, SIGNAL);
    let key = kind.key();
    let payload = Data::String(key.to_owned());
    let mut h = std::hash::DefaultHasher::new();
    Some(key).hash(&mut h);
    let seen_v = h.finish();
    let mut fired = false;
    for i in 0..app.plugins.list.len() {
        let Some(vm) = app.plugins.list[i].script().and_then(Script::vm_id) else { continue };
        if only_new && already_running.contains(&app.plugins.list[i].manifest.id) {
            continue;
        }
        let has_signal = app.plugins.list[i].half.signals.borrow().contains_key(&(vm, SIGNAL.to_owned()));
        if !has_signal {
            continue;
        }
        app.plugins.list[i].half.seen.borrow_mut().insert(SIGNAL.to_owned(), seen_v);
        fired |= fire_named(app, i, SIGNAL, payload.clone());
    }
    if fired {
        requests::carry_out(app, tx);
    }
}

pub fn server_event(app: &mut App, ty: &str, data: &serde_json::Value) {
    let dormant_hit = dormant::listens(app, ty);
    let has_prefix_listener = app.plugins.running().any(|(_, p)| {
        p.half.events.borrow().iter().any(|(_, prefix, _, _)| ty.starts_with(prefix.as_str()))
    });
    if !dormant_hit && !has_prefix_listener {
        return;
    }
    let srv = services::session::server_id(crate::servers::runtime::active(app));
    if dormant_hit {
        dormant::buffer_event(app, &srv, ty, data);
    }
    if !has_prefix_listener {
        return;
    }
    let window_srv = services::session::server_id(&crate::servers::runtime::desired(app));
    let wanted = app.plugins.running().any(|(_, p)| {
        p.half.events.borrow().iter().any(|(_, prefix, server, _)| {
            ty.starts_with(prefix.as_str())
                && match server.as_deref() {
                    Some("*") => true,
                    Some(f) => f == srv,
                    None => srv == window_srv,
                }
        })
    });
    if wanted {
        app.plugins.events.borrow_mut().push((srv, ty.to_owned(), data.clone()));
    }
}

pub fn blur_fields(app: &mut App) {
    for edit in app.plugins.editors.get_mut().values_mut() {
        edit.focused = false;
    }
}

pub fn field_focused(app: &App) -> bool {
    editors::any_focused(app)
}

pub fn key_pressed(app: &mut App, plugin: &str, index: usize, key: &str, tx: &mut Tx) {
    if let Some(i) = app.plugins.find(plugin) {
        fire_named(app, i, &format!("editor.{index}.KeyPressed"), Data::String(key.to_owned()));
    }
    requests::carry_out(app, tx);
}

pub fn submitted(app: &mut App, plugin: &str, index: usize, tx: &mut Tx) {
    let text = editors::text_in(app, plugin, index);
    if let Some(i) = app.plugins.find(plugin) {
        fire_named(app, i, &format!("editor.{index}.Submitted"), Data::String(text));
    }
    requests::carry_out(app, tx);
}

pub fn input_changed(app: &mut App, plugin: &str, index: usize, tx: &mut Tx) {
    let text = editors::text_in(app, plugin, index);
    if let Some(i) = app.plugins.find(plugin) {
        let name = format!("editor.{index}.Changed");
        fire_named(app, i, &name, Data::String(text));
        let p = &app.plugins.list[i];
        services::sync_editor_watches(app, p, index);
    }
    requests::carry_out(app, tx);
}

pub fn print_index(app: &App) {
    for p in &app.plugins.list {
        eprintln!(
            "plugin index: plugin: {} {} (contract {}, {}, {}) from {}",
            p.manifest.id,
            p.manifest.version,
            p.manifest.contract,
            p.tier.label(),
            p.life.label(),
            p.origin.describe()
        );
        if let Some(e) = p.life.why() {
            eprintln!("plugin index: error: {}: {e}", p.manifest.id);
        }
        let c = p.half.contribs.borrow();
        for x in &c.panels {
            eprintln!(
                "plugin index: panel: {} {}{}",
                x.key,
                x.spec.title,
                if x.spec.launcher == Some(false) { ", no launcher" } else { "" }
            );
        }
        for x in &c.commands {
            eprintln!(
                "plugin index: command: {} {} [{}] section {:?}{}",
                x.key,
                x.spec.title,
                x.spec.bind.as_deref().unwrap_or_default(),
                x.spec.section,
                if x.spec.hidden == Some(true) { ", hidden" } else { "" }
            );
        }
        for x in &c.slots {
            eprintln!("plugin index: slot: {} {} (order {})", x.key, x.spec.at, x.spec.order.unwrap_or(0));
        }
        for x in &c.popovers {
            eprintln!("plugin index: popover: {}", x.key);
        }
        for x in &c.settings {
            eprintln!("plugin index: setting: {} {}", x.key, x.spec.title);
        }
    }
}

impl Drop for PluginHost {
    fn drop(&mut self) {
        dormant::close(self);
        if !crate::flag("--plugin-metrics") {
            return;
        }
        for p in &self.list {
            let Some(s) = p.script() else { continue };
            let m = s.metrics();
            let base = self.baseline.borrow().iter().find(|(id, _)| *id == p.manifest.id).map(|(_, b)| *b);
            let (calls, renders) = base.map_or((m.vm_calls, m.renders), |b| (m.vm_calls - b.0, m.renders - b.1));
            eprintln!(
                "plugin metrics: {} vm_calls {} renders {} rows {} vm_time_us {:.0} heap_kb {:.0} reloads {} | since mark: vm_calls {calls} renders {renders}",
                p.manifest.id,
                m.vm_calls,
                m.renders,
                m.rows,
                m.vm_time.as_secs_f64() * 1e6,
                s.memory() as f64 / 1024.0,
                m.reloads,
            );
        }
        let (hits, misses) = (self.hits.get(), self.renders.get());
        let mark = self.mark_hits.get();
        eprintln!(
            "plugin metrics: surfaces memo hits {hits} misses {misses} | since mark: hits {} misses {}",
            hits - mark.0,
            misses - mark.1
        );
    }
}

pub(super) fn mark(host: &PluginHost, now: f64) {
    if !host.baseline.borrow().is_empty() || host.mark_hits.get() != (0, 0) {
        return;
    }
    let Some(from) = crate::arg("--plugin-metrics-from").and_then(|s| s.parse::<f64>().ok()) else { return };
    if now < from {
        return;
    }
    let base = host
        .list
        .iter()
        .filter_map(|p| Some((p.manifest.id.clone(), p.script().map(|s| (s.metrics().vm_calls, s.metrics().renders))?)))
        .collect();
    *host.baseline.borrow_mut() = base;
    host.mark_hits.set((host.hits.get(), host.renders.get()));
    eprintln!("plugin metrics: mark at {now:.2} s");
}

#[cfg(not(target_arch = "wasm32"))]
pub use feature::finish_app_quit;
pub use feature::{PluginHostFeature, browser_import_site, dialog_key, on_app_before_quit, on_host_window_closed, popover_key, workspace_removed};