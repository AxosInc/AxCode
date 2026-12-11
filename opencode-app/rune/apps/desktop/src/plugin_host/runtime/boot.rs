
pub(crate) use opencode_plugin_runtime::boot::{Boot, BootEffect, BootEvent, Doze};
use opencode_plugin_spec::Manifest;
use rune::{Tx, Waker};

use super::{app_half, dormant, first_screen, hot, plugin, sources};
use crate::App;
use crate::plugin_host::{
    Half, Hot, Life, LifeEvent, Plugin, Tier, Trust, contrib, drive, process, servers, services, stores, tasks,
};

pub fn boot_builtin(app: &mut App, id: &str) {
    if app.plugins.waker.is_none() {
        app.plugins.waker = (*app.waker).clone();
    }
    if app.plugins.find(id).is_some_and(|i| app.plugins.list[i].running()) {
        return;
    }
    if app.plugins.find(id).is_some() {
        dormant::wake(app, id, dormant::Why::Use);
        if app.plugins.find(id).is_some_and(|i| app.plugins.list[i].running()) {
            return;
        }
    }
    stores::begin();
    if let Some(found) = sources::builtins().into_iter().find(|f| f.manifest.id == id) {
        adopt_one(app, found, None);
    }
}

pub fn setup(app: &mut App, waker: Waker) {
    let host = &mut app.plugins;
    host.shared.images.borrow_mut().start(waker.clone());
    host.shared.videos.borrow_mut().start(waker.clone());
    host.shared.audio.borrow_mut().start(waker.clone());
    host.waker = Some(waker);
    if host.boot.is_started() || crate::flag("--no-plugins") {
        return;
    }
    stores::begin();
    if crate::headless() && !crate::realtime() {
        crate::storage::join_for_headless();
    }
    let known = refresh_records(app) || (crate::storage::need() && refresh_records(app));
    services::process::init_resolver();
    process::warm();
    servers::read_own_version(app);
    crate::servers::refresh(app);
    let builtins = sources::builtins();
    app.plugins.dormant.ensure_read();
    let first = (!crate::headless()).then(|| {
        first_screen::plugins(app, |id| {
            let found = builtins.iter().find(|f| f.manifest.id == id)?;
            let hash = sources::files_hash(id, &found.origin, found.tier)?;
            app.plugins.dormant.kept(id, &hash).cloned()
        })
    });
    let (now, later): (Vec<_>, Vec<_>) = builtins
        .into_iter()
        .partition(|f| first.as_ref().is_none_or(|ids| ids.contains(&f.manifest.id.as_str())));
    let start_now = known && stores::answers();
    let doze = if known && first.is_some() { Doze::Owed } else { Doze::Done };
    let (adopt_now, later) = if start_now {
        (now, later)
    } else {
        let mut queued = now;
        queued.extend(later);
        (Vec::new(), queued)
    };
    app.plugins.boot.step(BootEvent::Start { later, doze });
    if !adopt_now.is_empty() {
        adopt(app, adopt_now);
    }
    if app.active_session_id().is_some_and(|session| dormant::shows_launchers(app, session)) {
        doze_owed(app);
    }
    if crate::headless() {
        let found = sources::folders();
        if start_now {
            adopt(app, found);
        } else {
            app.plugins.boot.extend_later(found);
        }
        folders_read(app);
        app.plugins.boot.step(BootEvent::FoldersLoaded);
        if !start_now {
            start_later(app);
        }
    }
}

fn refresh_records(app: &mut App) -> bool {
    let Some((overrides, trusted)) = crate::storage::plugin_records() else { return false };
    app.plugins.disabled = overrides.into_iter().filter(|(_, on)| !on).map(|(id, _)| id).collect();
    app.plugins.trusted = trusted;
    true
}

pub(super) type SaveRecordCallback = Box<dyn FnOnce(&mut App, &mut Tx, Result<(), String>) + Send>;

pub(super) fn save_record(
    app: &App,
    id: &str,
    then: Option<SaveRecordCallback>,
) {
    let record = opencode_storage::PluginRecord {
        enabled: app.plugins.disabled.contains(id).then_some(false),
        trusted: app.plugins.trusted.get(id).cloned(),
    };
    let (deliver, who) = (app.deliverer(), id.to_owned());
    let line = format!(
        "{} enabled={} trusted={}",
        who,
        record.enabled.is_none(),
        record.trusted.as_deref().map_or("none", |h| &h[..h.len().min(12)])
    );
    eprintln!("plugins: record saving: {line}");
    crate::storage::plugin_record(
        id,
        record,
        Box::new(move |result| {
            let result = result.map_err(|e| e.0);
            match &result {
                Ok(()) => eprintln!("plugins: record saved: {line}"),
                Err(e) => eprintln!("plugins: record not saved: {line}: {e}"),
            }
            if let Some(then) = then {
                deliver(Box::new(move |app: &mut App, tx: &mut Tx| then(app, tx, result)));
            }
        }),
    );
}

fn start_later(app: &mut App) {
    let ids: Vec<String> = app
        .plugins
        .list
        .iter()
        .map(|p| p.manifest.id.clone())
        .chain(app.plugins.boot.later().iter().map(|f| f.manifest.id.clone()))
        .collect();
    stores::load(app, ids, true, |app, tx| {
        refresh_records(app);
        settle_later(app);
        if app.kernel.slots.get(&crate::switcher::SWITCHER).is_open() {
            adopt_later_kinds(app, &["Command"]);
        }
        if app.settings_open() {
            dormant::wake_settings(app);
        }
        if let Some(sid) = app.active_session_id().map(str::to_owned) {
            let tab_plugins: Vec<String> = app
                .kernel
                .slots
                .get(&crate::panels::SIDE)
                .sessions
                .get(&sid)
                .map(|st| {
                    st.tab_state
                        .tabs
                        .all
                        .iter()
                        .filter_map(|k| crate::panels::tabs::split_panel_key(k).map(|(p, _)| p.to_owned()))
                        .collect()
                })
                .unwrap_or_default();
            for id in tab_plugins {
                adopt_later_id(app, &id);
                dormant::wake(app, &id, dormant::Why::Use);
            }
        }
        if let Some(kind) = app.composer_ext.pickers.open() {
            crate::plugin_host::notify_picker_after_boot(app, kind, tx);
        }
        #[cfg(target_arch = "wasm32")]
        {
            next_later(app, PAGE_LATER_AFTER);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            start_one_later(app, tx);
        }
    });
}

fn settle_later(app: &mut App) {
    if crate::flag("--plugins-eager") {
        return;
    }
    for found in app.plugins.boot.take_later() {
        let hash = (found.tier == Tier::Bundled)
            .then(|| sources::files_hash(&found.manifest.id, &found.origin, found.tier))
            .flatten();
        match hash.and_then(|h| app.plugins.dormant.record(&found.manifest.id, &h)) {
            Some(record) => adopt_one(app, found, Some(record)),
            None => app.plugins.boot.push_later(found),
        }
    }
}

pub(in crate::plugin_host) fn adopt_later_kinds(app: &mut App, kinds: &[&str]) -> bool {
    if app.plugins.boot.later().is_empty() {
        return false;
    }
    if !refresh_records(app) && !(crate::storage::need() && refresh_records(app)) {
        return false;
    }
    let later = app.plugins.boot.take_later();
    let mut now = Vec::new();
    let mut keep = Vec::with_capacity(later.len());
    for found in later {
        let contrib_kinds = sources::contributions(&found.manifest.id);
        if found.tier != Tier::Bundled || kinds.iter().any(|k| contrib_kinds.contains(k)) {
            now.push(found);
        } else {
            keep.push(found);
        }
    }
    app.plugins.boot.set_later(keep);
    let any = !now.is_empty();
    if any {
        adopt(app, now);
    }
    any
}

pub(in crate::plugin_host) fn adopt_later_signal(app: &mut App, signal: &str) -> bool {
    if app.plugins.boot.later().is_empty() {
        return false;
    }
    if !refresh_records(app) && !(crate::storage::need() && refresh_records(app)) {
        return false;
    }
    let later = app.plugins.boot.take_later();
    let mut now = Vec::new();
    let mut keep = Vec::with_capacity(later.len());
    for found in later {
        if found.tier != Tier::Bundled || sources::signals(&found.manifest.id).contains(&signal) {
            now.push(found);
        } else {
            keep.push(found);
        }
    }
    app.plugins.boot.set_later(keep);
    let any = !now.is_empty();
    if any {
        adopt(app, now);
    }
    any
}

pub fn ensure_plugin_running(app: &mut App, id: &str) -> bool {
    if app.plugins.find(id).is_some_and(|i| app.plugins.list[i].running()) {
        return true;
    }
    if !app.plugins.boot.is_started() {
        return false;
    }
    doze_owed(app);
    if let Some(i) = app.plugins.find(id) {
        if app.plugins.list[i].running() {
            return true;
        }
        return matches!(app.plugins.list[i].life, Life::Dormant)
            && dormant::wake(app, id, dormant::Why::Use);
    }
    adopt_later_id(app, id)
        && app.plugins.find(id).is_some_and(|i| app.plugins.list[i].running())
}

pub(in crate::plugin_host) fn adopt_later_id(app: &mut App, id: &str) -> bool {
    if !app.plugins.boot.later().iter().any(|f| f.manifest.id == id) {
        return false;
    }
    if !refresh_records(app) && !(crate::storage::need() && refresh_records(app)) {
        return false;
    }
    let later = app.plugins.boot.take_later();
    let mut now = Vec::new();
    let mut keep = Vec::with_capacity(later.len());
    for found in later {
        if found.manifest.id == id {
            now.push(found);
        } else {
            keep.push(found);
        }
    }
    app.plugins.boot.set_later(keep);
    if now.is_empty() {
        return false;
    }
    adopt(app, now);
    true
}

pub(super) fn background(id: &str) -> bool {
    match id {
        "updater" => true,
        "pairing" => stores::text("pairing", "plugin.pairing", "keepScreenActive").is_some_and(|v| &*v == "true"),
        _ => false,
    }
}

#[cfg(target_arch = "wasm32")]
const PAGE_LATER_AFTER: std::time::Duration = std::time::Duration::from_millis(400);

#[cfg(target_arch = "wasm32")]
const PAGE_IDLE: std::time::Duration = std::time::Duration::from_secs(1);

#[cfg(target_arch = "wasm32")]
fn next_later(app: &App, after: std::time::Duration) {
    let deliver = app.deliverer();
    let _ = rune::task::spawn_after("plugin-later", after, move || deliver(Box::new(start_one_later)));
}

pub fn doze_owed(app: &mut App) {
    if !matches!(app.plugins.boot, Boot::Started { doze: Doze::Owed, .. }) {
        return;
    }
    if !app.plugins.boot.step(BootEvent::Doze).contains(&BootEffect::Doze) {
        return;
    }
    rune::marks::mark("plugins.doze");
    settle_later(app);
    if app.settings_open() {
        dormant::wake_settings(app);
    }
    rune::marks::mark("plugins.dozed");
}

pub fn first_frame(app: &mut App) -> bool {
    doze_owed(app);
    if app.active_session_id().is_some() && dormant::want_pills(app)
        && let Some(wake) = &*app.waker
    {
        wake();
    }
    let later = !app.plugins.boot.later().is_empty();
    let effects = app.plugins.boot.step(BootEvent::FirstFrame);
    for effect in effects {
        match effect {
            BootEffect::Doze => {}
            BootEffect::StartLater => start_later(app),
            BootEffect::ReadFolders => spawn_read_folders(app),
        }
    }
    later
}

fn start_one_later(app: &mut App, tx: &mut Tx) {
    if app.plugins.boot.later().is_empty() {
        return;
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(wait) = rune::last_input()
        .map(|at| PAGE_IDLE.saturating_sub(at.elapsed()))
        .filter(|w| !w.is_zero())
    {
        next_later(app, wait);
        return;
    }
    if tx.input_waiting() {
        app.later(Box::new(start_one_later));
        return;
    }
    let Some(first) = app.plugins.boot.later().first() else { return };
    if let Some(entry) = first.manifest.app.clone()
        && !app_half::runs(&first.manifest.id)
        && stores::answers_for(&first.manifest.id)
    {
        let files = first.origin.files();
        let (manifest, catalogs) = (first.manifest.clone(), first.origin.catalogs(&files));
        let sources = sources::scripts(&first.origin, &files, &manifest.id, &entry);
        app_half::ensure(app, first.tier, &manifest, &files, catalogs, sources);
        app.later(Box::new(start_one_later));
        tx.instant();
        return;
    }
    let Some(found) = app.plugins.boot.pop_front_later() else { return };
    adopt(app, vec![found]);
    if !app.plugins.boot.later().is_empty() {
        #[cfg(target_arch = "wasm32")]
        next_later(app, std::time::Duration::ZERO);
        #[cfg(not(target_arch = "wasm32"))]
        app.later(Box::new(start_one_later));
    }
    tx.instant();
}

fn spawn_read_folders(app: &mut App) {
    let deliver = app.deliverer();
    tasks::run(move || {
        let found = sources::folders();
        deliver(Box::new(move |app: &mut App, tx: &mut Tx| {
            adopt(app, found);
            folders_read(app);
            app.plugins.boot.step(BootEvent::FoldersLoaded);
            tx.instant();
        }));
    });
}

fn adopt(app: &mut App, found: Vec<sources::Found>) {
    for found in found {
        adopt_one(app, found, None);
    }
}

fn adopt_one(app: &mut App, found: sources::Found, record: Option<dormant::Record>) {
    let builtins: Vec<&str> = sources::builtin_ids().collect();
    let id = found.manifest.id.clone();
    let shadows = found.tier == Tier::User && builtins.contains(&id.as_str());
    let existing = app.plugins.find(&id);
    let replaces = existing.filter(|&i| app.plugins.list[i].tier > found.tier);
    if existing.is_some() && replaces.is_none() && !shadows {
        return;
    }
    let trust = Trust::at_launch(
        found.tier.needs_trust(),
        found.hash.as_deref().unwrap_or_default(),
        app.plugins.trusted.get(&id),
    );
    let first = if let Some(e) = found.error {
        LifeEvent::Refuse(e)
    } else if shadows || id == "opencode" {
        LifeEvent::Refuse("A built-in plugin already has this id".to_owned())
    } else if !runs_here(&found.manifest) {
        LifeEvent::Refuse("Not for this operating system".to_owned())
    } else if app.plugins.disabled.contains(&id) {
        LifeEvent::Disable
    } else if !trust.allows() {
        LifeEvent::NeedTrust
    } else {
        LifeEvent::Load
    };
    let plugin = Plugin {
        manifest: found.manifest,
        origin: found.origin,
        tier: found.tier,
        life: Life::Discovered,
        trust,
        hot: Hot::Idle,
        half: Half::new(&id, plugin::Kind::Window, found.tier),
    };
    let i = match replaces {
        Some(i) => {
            dormant::forget(app, &id);
            drive(app, i, LifeEvent::Disable);
            app_half::stop(&id);
            app.plugins.list[i] = plugin;
            i
        }
        None => {
            app.plugins.list.push(plugin);
            app.plugins.list.len() - 1
        }
    };
    match (first, record) {
        (LifeEvent::Load, Some(record)) => dormant::doze(app, i, record, background(&id)),
        (first, _) => drive(app, i, first),
    }
}

fn folders_read(app: &mut App) {
    if crate::flag("--plugin-hot") || (cfg!(debug_assertions) && !crate::headless()) {
        let dirs = app
            .plugins
            .list
            .iter()
            .enumerate()
            .filter_map(|(i, p)| Some((i, p.origin.dir()?.to_owned())))
            .collect();
        app.plugins.watcher = hot::spawn(dirs, app.plugins.waker.clone());
    }
    if crate::flag("--plugin-index") {
        contrib::print_index(app);
    }
}

fn runs_here(m: &Manifest) -> bool {
    opencode_plugin_runtime::boot::runs_here(m, services::app::channel())
}