
use std::collections::BTreeMap;

use opencode_kit::model::SessionInfo;

use crate::App;

pub fn reconcile(
    current: Option<&BTreeMap<String, i64>>,
    scopes: &[String],
    now_ms: i64,
) -> Option<BTreeMap<String, i64>> {
    if scopes.is_empty() {
        return None;
    }

    let Some(current) = current else {
        return Some(scopes.iter().map(|scope| (scope.clone(), 0)).collect());
    };

    let mut next: Option<BTreeMap<String, i64>> = None;
    for scope in scopes {
        if current.contains_key(scope) {
            continue;
        }
        next.get_or_insert_with(|| current.clone()).insert(scope.clone(), now_ms);
    }
    next
}

pub fn reconcile_app(s: &mut App) -> bool {
    let hydrated = s.kernel.slots.get(&crate::restore::RESTORE).hydrated();
    if !hydrated {
        return false;
    }

    let scopes: Vec<String> = crate::servers::runtime::listed()
        .into_iter()
        .map(|l| l.key.scope().as_str().to_owned())
        .collect();

    let now_ms = *s.now_ms;
    let next = {
        let restore = s.kernel.slots.get(&crate::restore::RESTORE);
        reconcile(restore.inbox_server_cutoffs.as_ref(), &scopes, now_ms)
    };

    let Some(next) = next else {
        return false;
    };

    s.kernel.slots.get_mut(&crate::restore::RESTORE).inbox_server_cutoffs = Some(next);
    true
}

pub fn for_server(s: &App, server: &opencode_kit::servers::ServerKey) -> Option<i64> {
    s.kernel.slots.get(&crate::restore::RESTORE).inbox_server_cutoffs.as_ref()?.get(server.scope().as_str()).copied()
}

pub fn passes(session: &SessionInfo, since: Option<i64>, cutoff: Option<i64>) -> bool {
    let Some(cutoff) = cutoff.filter(|&c| c > 0) else {
        return true;
    };
    let activity = since.unwrap_or(0).max(session.updated).max(session.created);
    activity >= cutoff
}

pub fn archived_passes(session: &SessionInfo, cutoff: Option<i64>) -> bool {
    let Some(cutoff) = cutoff.filter(|&c| c > 0) else {
        return true;
    };
    session.archived.unwrap_or(0) >= cutoff
}