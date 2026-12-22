
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use opencode_kit::model::{Message, Transcript, preview};
use opencode_kit::servers::ServerKey;

use crate::{RestoreHost, RestoreRoute};

const BYTES: usize = 48 * 1024;
const PLACE_BYTES: usize = 12 * 1024;

#[derive(Default)]
pub struct Previews(HashMap<String, (u64, Option<usize>)>);

pub fn stamp(messages: &[Message]) -> u64 {
    let mut h = DefaultHasher::new();
    messages.len().hash(&mut h);
    if let Some(last) = messages.last() {
        last.id().hash(&mut h);
        match last {
            Message::Assistant(a) => (a.completed, a.parts.len(), a.error.is_some()).hash(&mut h),
            Message::Note { failed, step, .. } => (failed, step.completed).hash(&mut h),
            _ => {}
        }
    }
    h.finish()
}

fn turn_of(messages: &[Message], at: usize) -> usize {
    if messages.is_empty() {
        return 0;
    }
    messages[..=at.min(messages.len() - 1)].iter().rposition(|m| matches!(m, Message::User { .. })).unwrap_or(0)
}

pub fn encode(messages: &[Message], turn: Option<usize>) -> Vec<u8> {
    let users: Vec<usize> = messages.iter().enumerate().filter(|(_, m)| matches!(m, Message::User { .. })).map(|(i, _)| i).collect();
    let start = users.len().checked_sub(2).map_or(0, |i| users[i]);
    if let Some(place) = turn.filter(|&t| t < start) {
        let turn = users.iter().copied().rev().find(|&u| u < place).unwrap_or(place);
        let own = users.iter().copied().find(|&u| u > place).unwrap_or(messages.len());
        if let Some(bytes) = preview::encode_prefix_within(&messages[turn..], own - turn, PLACE_BYTES, BYTES) {
            return bytes;
        }
    }
    preview::encode_suffix_within(&messages[start..], BYTES)
}

pub(crate) fn take_boot_preview(host: &mut dyn RestoreHost, server: &ServerKey, id: &str) -> bool {
    let Some((_, bytes)) = host.storage_boot_preview(server.as_str(), id) else { return false };
    let Some(messages) = preview::decode(&bytes) else { return false };
    if messages.is_empty() {
        return false;
    }
    rune::marks::mark("state.preview");
    host.restore_mut().previews.0.insert(id.to_owned(), (stamp(&messages), None));
    host.insert_transcript(id.to_owned(), Transcript { session: id.to_owned(), messages });
    true
}

fn place_turn(host: &dyn RestoreHost, id: &str, messages: &[Message]) -> Option<usize> {
    let (row, _) = host.timeline_place(id)?;
    host.timeline_row_message(id, &row).map(|at| turn_of(messages, at))
}

const OLDER: &str = "rune.preview.older";

pub(crate) fn older(host: &dyn RestoreHost, id: &str) -> bool {
    host.storage_json(crate::GLOBAL, OLDER).is_none_or(|v| v[id].as_bool() == Some(true))
}

fn write_preview(host: &mut dyn RestoreHost, server: &str, id: &str, msg_stamp: u64, turn: Option<usize>) {
    if host.restore().previews.0.get(id) == Some(&(msg_stamp, turn)) {
        return;
    }
    let (bytes, older): (Arc<[u8]>, bool) = {
        let Some(t) = host.transcript(id) else { return };
        let bytes = encode(&t.messages, turn);
        let older = preview::count(&bytes).is_none_or(|n| n < t.messages.len()) || host.more_above(id);
        (Arc::from(bytes), older)
    };
    let updated = host.session_updated(id).unwrap_or(0);
    host.storage_set_preview(server, id, Some((updated, bytes)));
    host.restore_mut().previews.0.insert(id.to_owned(), (msg_stamp, turn));
    let tabs = host.session_tab_ids();
    host.storage_update_json(crate::GLOBAL, OLDER, &mut |map| {
        map.retain(|session, _| session == id || tabs.contains(session));
        if older {
            map.insert(id.to_owned(), true.into());
        } else {
            map.remove(id);
        }
    });
}

pub fn preview_place(host: &mut dyn RestoreHost) {
    let RestoreRoute::Session { server, id } = host.route() else { return };
    let (msg_stamp, turn) = {
        let Some(t) = host.transcript(&id) else { return };
        let streaming = matches!(t.messages.last(), Some(Message::Assistant(a)) if a.completed.is_none());
        if streaming || t.messages.is_empty() || host.is_cold_transcript(&id) || host.has_pages_gap(&id) {
            return;
        }
        (stamp(&t.messages), place_turn(host, &id, &t.messages))
    };
    write_preview(host, server.as_str(), &id, msg_stamp, turn);
}

pub fn poll_preview(host: &mut dyn RestoreHost, now: bool) {
    let RestoreRoute::Session { server, id } = host.route() else { return };
    let (msg_stamp, turn, copy) = {
        let Some(t) = host.transcript(&id) else { return };
        let streaming = matches!(t.messages.last(), Some(Message::Assistant(a)) if a.completed.is_none());
        if (streaming && !now) || t.messages.is_empty() || host.has_pages_gap(&id) {
            return;
        }
        let msg_stamp = stamp(&t.messages);
        let cold = host.is_cold_transcript(&id);
        let copy = (!streaming && !cold && crate::copies::copy_due(host, &id, msg_stamp)).then(|| {
            rune::marks::mark("state.copy.encode");
            let bytes = crate::copies::encode(&t.messages);
            rune::marks::mark("state.copy.encoded");
            bytes
        });
        let kept = host.restore().previews.0.get(&id).copied();
        let turn = if now || kept.is_none_or(|(s, _)| s != msg_stamp) {
            place_turn(host, &id, &t.messages)
        } else {
            kept.and_then(|(_, turn)| turn)
        };
        (msg_stamp, turn, copy)
    };
    write_preview(host, server.as_str(), &id, msg_stamp, turn);
    if let Some(bytes) = copy {
        crate::copies::store_copy(host, &server, &id, msg_stamp, bytes);
    }
}