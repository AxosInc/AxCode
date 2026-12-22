
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use opencode_storage::{BootPacket, Lookup, plugin_namespace};
use rune::Tx;

use crate::App;

pub const MAX_SESSIONS: usize = 50;

thread_local! {
    static STORES: RefCell<Stores> = RefCell::default();
}

#[derive(Default)]
struct Stores {
    boot: Option<Arc<BootPacket>>,
    provisional: Vec<(String, String)>,
    recent: HashMap<String, HashMap<String, Vec<String>>>,
    waiting: Vec<(String, String, String)>,
    load_in_flight: std::collections::HashSet<String>,
}

pub fn key(name: &str, session: &str) -> String {
    if session.is_empty() { name.to_owned() } else { format!("{name}@{session}") }
}

pub fn begin() {
    if let Some(boot) = crate::storage::boot_packet() {
        STORES.with_borrow_mut(|s| s.boot.get_or_insert(boot).clone());
    }
}

pub fn text(plugin: &str, ns: &str, key: &str) -> Option<Arc<str>> {
    if let Lookup::Ready(v) = crate::storage::plugin_value(ns, key) {
        return v;
    }
    if let Some(Lookup::Ready(v)) = STORES.with_borrow(|s| s.boot.as_ref().map(|b| b.plugin_value(ns, key))) {
        return v;
    }
    if crate::storage::need() {
        if !crate::storage::is_loaded(ns) {
            load_now(ns);
        }
        if let Lookup::Ready(v) = crate::storage::plugin_value(ns, key) {
            return v;
        }
    }
    STORES.with_borrow_mut(|s| s.provisional.push((plugin.to_owned(), key.to_owned())));
    None
}

pub fn set(ns: &str, key: &str, json: String) -> bool {
    let same = match crate::storage::plugin_value(ns, key) {
        Lookup::Ready(v) => v.is_some_and(|v| *v == *json),
        Lookup::Pending => STORES.with_borrow(|s| s.boot.as_ref().is_some_and(|b| matches!(b.plugin_value(ns, key), Lookup::Ready(Some(v)) if *v == *json))),
    };
    if same {
        return false;
    }
    crate::storage::set(ns, key, json);
    true
}

pub fn touch(plugin: &str, ns: &str, name: &str, key: &str) {
    if STORES.with_borrow(|s| s.recent.get(ns).and_then(|r| r.get(name)).and_then(|l| l.first()).is_some_and(|k| k == key)) {
        return;
    }
    if !crate::storage::is_loaded(ns) {
        STORES.with_borrow_mut(|s| s.waiting.push((plugin.to_owned(), name.to_owned(), key.to_owned())));
        return;
    }
    move_first(plugin, ns, name, key);
}

fn move_first(plugin: &str, ns: &str, name: &str, key: &str) {
    let index = format!("{}recent:{name}", opencode_storage::HOST_KEY_PREFIX);
    let (changed, evicted) = STORES.with_borrow_mut(|s| {
        let list = s.recent.entry(ns.to_owned()).or_default().entry(name.to_owned()).or_insert_with(|| stored_order(ns, name, &index));
        if list.first().map(String::as_str) == Some(key) {
            return (None, Vec::new());
        }
        list.retain(|k| k != key);
        list.insert(0, key.to_owned());
        let evicted = if list.len() > MAX_SESSIONS { list.split_off(MAX_SESSIONS) } else { Vec::new() };
        (Some(serde_json::to_string(list).unwrap_or_default()), evicted)
    });
    if let Some(order) = changed {
        crate::storage::set(ns, &index, order);
    }
    for gone in evicted {
        crate::storage::delete(ns, &gone);
        crate::plugin_host::services::store::store_changed(plugin, &gone);
    }
}

fn stored_order(ns: &str, name: &str, index: &str) -> Vec<String> {
    let prefix = format!("{name}@");
    let keys: Vec<String> = crate::storage::items(ns).unwrap_or_default().into_iter().map(|(k, _)| k).filter(|k| k.starts_with(&prefix)).collect();
    let saved: Vec<String> = crate::storage::json(ns, index).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    let mut list: Vec<String> = saved.into_iter().filter(|k| keys.contains(k)).collect();
    let rest: Vec<String> = keys.into_iter().filter(|k| !list.contains(k)).collect();
    list.extend(rest);
    list
}

pub fn load(app: &App, ids: Vec<String>, boot_done: bool, then: impl FnOnce(&mut App, &mut Tx) + Send + 'static) {
    let deliver = app.deliverer();
    let names: Vec<String> = ids.iter().map(|id| plugin_namespace(id)).collect();
    crate::storage::load_state(
        names,
        Box::new(move || {
            deliver(Box::new(move |app: &mut App, tx: &mut Tx| {
                loaded(boot_done);
                then(app, tx);
            }))
        }),
    );
}

fn loaded(boot_done: bool) {
    let waiting = STORES.with_borrow_mut(|s| std::mem::take(&mut s.waiting));
    let (ready, later): (Vec<_>, Vec<_>) = waiting.into_iter().partition(|(p, _, _)| crate::storage::is_loaded(&plugin_namespace(p)));
    for (plugin, name, key) in ready {
        move_first(&plugin, &plugin_namespace(&plugin), &name, &key);
    }
    let provisional = STORES.with_borrow_mut(|s| {
        s.waiting.extend(later);
        if boot_done {
            s.boot = None;
        }
        std::mem::take(&mut s.provisional)
    });
    for (plugin, key) in provisional {
        crate::plugin_host::services::store::store_changed(&plugin, &key);
    }
}

fn load_now(ns: &str) {
    if !STORES.with_borrow_mut(|s| s.load_in_flight.insert(ns.to_owned())) {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    crate::storage::load_state(
        vec![ns.to_owned()],
        Box::new(move || {
            if tx.send(()).is_err() {
                crate::storage::wake_all();
            }
        }),
    );
    if rx.recv_timeout(Duration::from_secs(2)).is_ok() {
        STORES.with_borrow_mut(|s| s.load_in_flight.remove(ns));
    }
}

pub fn answers_for(id: &str) -> bool {
    crate::storage::is_loaded(&plugin_namespace(id)) || answers()
}

pub fn answers() -> bool {
    STORES.with_borrow(|s| s.boot.as_ref().is_some_and(|b| b.plugins_covered())) || crate::storage::in_memory()
}