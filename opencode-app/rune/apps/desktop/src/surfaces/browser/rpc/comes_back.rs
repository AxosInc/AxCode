
use std::collections::BTreeMap;

use opencode_kit::browser_rpc::{AttachEffect, AttachEvent, AttachMachine, AttachState, BlockReason};
use opencode_kit::model::BrowserGrant;
use opencode_kit::servers::ServerKey;
use rune::time::Instant;

use super::{BROWSER_RPC, BrowserRpcState, apply_batch_effects, session_directory};
use crate::App;

type Key = (ServerKey, String);

pub(super) fn keep_subagents(app: &App, active_server: &ServerKey, open_dirs: &mut BTreeMap<Key, String>) {
    let kept: Vec<Key> = app.kernel.slots.get(&BROWSER_RPC).routed_sessions.iter().filter(|k| k.0 == *active_server && !open_dirs.contains_key(*k)).cloned().collect();
    for key in kept {
        let root = app.panel_root(&key.1);
        if root != key.1 && open_dirs.contains_key(&(active_server.clone(), root.to_owned())) && let Some(dir) = Some(session_directory(app, &key.1, "")).filter(|d| !d.is_empty()) {
            open_dirs.insert(key, dir);
        }
    }
}

pub(super) fn unopened(app: &App, open_dirs: &BTreeMap<Key, String>) -> Vec<Key> {
    open_dirs
        .keys()
        .filter(|k| app.running.contains(&k.1) && app.session(&k.1).is_some_and(|info| info.browser == BrowserGrant::Free))
        .cloned()
        .collect()
}

pub(super) fn released(app: &App) -> Vec<Key> {
    app.kernel
        .slots
        .get(&BROWSER_RPC)
        .sessions
        .iter()
        .filter(|(_, att)| matches!(att.attach.state, AttachState::Blocked { reason: BlockReason::Replaced }))
        .filter(|(k, _)| app.session(&k.1).is_some_and(|info| info.browser == BrowserGrant::Free))
        .map(|(k, _)| k.clone())
        .collect()
}

pub(super) fn wake(attach: &mut AttachMachine, came: bool, released: bool, now: Instant) -> Vec<AttachEffect> {
    let mut effects = attach.step(AttachEvent::EnsureAttached, now);
    if came {
        effects.extend(attach.step(AttachEvent::Take, now));
    }
    if released {
        effects.extend(attach.step(AttachEvent::Released, now));
    }
    effects
}

pub(super) fn came_on_screen(st: &mut BrowserRpcState, routed_now: Option<&Key>) -> Option<Key> {
    if st.on_screen.as_ref() == routed_now {
        return None;
    }
    st.on_screen = routed_now.cloned();
    st.on_screen.clone()
}

pub fn person_came(app: &mut App, session_id: &str) {
    let now = Instant::now();
    let st = app.kernel.slots.get_mut(&BROWSER_RPC);
    let Some((key, att)) = st.sessions.iter_mut().find(|(k, _)| k.1 == session_id) else { return };
    let effects = att.attach.step(AttachEvent::Take, now);
    if !effects.is_empty() {
        let batch = vec![(key.clone(), effects)];
        apply_batch_effects(app, batch, None);
    }
}