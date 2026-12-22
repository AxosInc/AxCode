
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use opencode_kit::servers::TabKey;
use opencode_storage::Lookup;
use rune::Tx;

use crate::RestoreHost;
use crate::places::{Settle, SettleEffect, SettleEvent};

const STEPS: usize = 32;
const BYTES: usize = 64 * 1024;
const SETTLE: f64 = 1.0;

type DoneHistory = (String, u64, Option<String>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Draft {
    Asked,
    Empty,
    Written { len: (usize, usize), print: u64 },
}

#[derive(Default)]
pub struct Kept {
    drafts: HashMap<String, Draft>,
    candidate: Settle<(String, u64)>,
    print: Option<Print>,
    done: Arc<Mutex<Vec<DoneHistory>>>,
    sent: HashMap<String, u64>,
    writes: u64,
}

struct Print {
    key: String,
    version: u64,
    len: (usize, usize),
    range: (usize, usize),
    text: String,
    id: u64,
}

pub fn poll_undo(host: &mut dyn RestoreHost, now: f64, tx: &mut Tx) {
    store_done_histories(host);
    if !host.persists() || host.window_id().is_empty() || host.composer().is_secure() {
        return;
    }
    let Some(key) = host.restore().shown.clone() else { return };
    let doc = undo_document(host.window_id(), &crate::draft_tab_key(host, &key));
    let restored = matches!(
        host.restore().undo.drafts.get(&key),
        Some(Draft::Empty | Draft::Written { .. })
    );
    if !restored && !take_back_history(host, &key, &doc) {
        return;
    }
    let len = host.composer().history_len();
    let p = print(host, &key);
    let (unchanged, step_closed) = match host.restore().undo.drafts.get(&key).copied() {
        Some(Draft::Written { len: written_len, print: written_print }) => {
            (written_print == p || (len == (0, 0) && written_len == (0, 0)), written_len != len)
        }
        Some(Draft::Empty | Draft::Asked) | None => (len == (0, 0), len != (0, 0)),
    };
    if unchanged {
        if !host.restore().undo.candidate.is_idle() {
            host.restore_mut().undo.candidate.step(SettleEvent::Matched);
        }
        return;
    }
    if !step_closed {
        if let Some(at) = host.restore().undo.candidate.wake_if(|(k, pr)| *k == key && *pr == p, now, SETTLE) {
            return tx.wake_at(at);
        }
        match host.restore_mut().undo.candidate.step(SettleEvent::Changed { value: (key.clone(), p), now, delay: SETTLE }) {
            SettleEffect::Ready(_) => {}
            SettleEffect::WakeAt(at) => return tx.wake_at(at),
            SettleEffect::None => return,
        }
    }
    let edit = host.composer().clone();
    let waker = host.waker();
    let (write, done) = {
        let kept = &mut host.restore_mut().undo;
        kept.writes += 1;
        let write = kept.writes;
        kept.sent.insert(doc.clone(), write);
        kept.drafts.insert(key, Draft::Written { len, print: p });
        kept.candidate.step(SettleEvent::Matched);
        (write, kept.done.clone())
    };
    host.run_background(Box::new(move || {
        let value = edit.history_json(STEPS, BYTES).map(|v| v.to_string());
        if let Ok(mut d) = done.lock() {
            d.push((doc, write, value));
        }
        if let Some(w) = waker {
            w();
        }
    }));
}

fn store_done_histories(host: &mut dyn RestoreHost) {
    let done = std::mem::take(&mut *host.restore().undo.done.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    if done.is_empty() {
        return;
    }
    for (doc, write, value) in done {
        if host.restore().undo.sent.get(&doc) == Some(&write) {
            host.restore_mut().undo.sent.remove(&doc);
            host.storage_set_doc(&doc, value);
        }
    }
}

fn print(host: &mut dyn RestoreHost, key: &str) -> u64 {
    let version = host.composer_version();
    let (len, range) = (host.composer().history_len(), host.composer().range());
    let hit = match &host.restore().undo.print {
        Some(p) if p.key == key && p.version == version => Some((p.id, false)),
        Some(p) if p.key == key && p.len == len && p.range == range && p.text == host.composer().text => Some((p.id, true)),
        _ => None,
    };
    if let Some((id, bump)) = hit {
        if bump && let Some(p) = &mut host.restore_mut().undo.print {
            p.version = version;
        }
        return id;
    }
    let text = host.composer().text.clone();
    let kept = &mut host.restore_mut().undo;
    kept.writes += 1;
    let id = kept.writes;
    kept.print = Some(Print { key: key.to_owned(), version, len, range, text, id });
    id
}

fn take_back_history(host: &mut dyn RestoreHost, key: &str, doc: &str) -> bool {
    let stored = match host.storage_doc(doc) {
        Lookup::Ready(text) => text,
        Lookup::Pending => {
            if host.storage_is_ready()
                && !matches!(host.restore().undo.drafts.get(key), Some(Draft::Asked))
                && let Some(w) = host.waker()
            {
                host.restore_mut().undo.drafts.insert(key.to_owned(), Draft::Asked);
                host.storage_load_docs(&[doc], Box::new(move || w()));
            }
            return false;
        }
    };
    if let Some(v) = stored.as_deref().and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok())
        && host.composer().history_len() == (0, 0)
    {
        host.composer_mut().restore_history_json(&v);
    }
    let state = if stored.is_some() {
        let p = print(host, key);
        let len = host.composer().history_len();
        Draft::Written { len, print: p }
    } else {
        Draft::Empty
    };
    host.restore_mut().undo.drafts.insert(key.to_owned(), state);
    true
}

pub(crate) fn forget_undo(host: &mut dyn RestoreHost, tab: &TabKey) {
    let window_id = host.window_id();
    if !window_id.is_empty() {
        let doc = undo_document(window_id, tab);
        host.restore_mut().undo.sent.remove(&doc);
        host.storage_set_doc(&doc, None);
    }
    let encoded = tab.encode();
    let keys: Vec<String> = host.restore().undo.drafts.keys().cloned().collect();
    let gone: Vec<String> = keys.into_iter().filter(|k| crate::draft_tab_key(host, k).encode() == encoded).collect();
    if !gone.is_empty() {
        let undo = &mut host.restore_mut().undo;
        for k in gone {
            undo.drafts.remove(&k);
        }
    }
}

pub fn undo_document(window: &str, tab: &TabKey) -> String {
    format!("{}:undo:{}", opencode_storage::window_namespace(window), tab.encode())
}