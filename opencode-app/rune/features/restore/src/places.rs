
use std::collections::HashMap;

use rune::Tx;
use serde_json::{Map, Value, json};
use opencode_ui::scroller::Place;

use crate::{RestoreHost, RestoreRoute};

const KEY: &str = "rune.timeline";
const SETTLE: f64 = 0.25;
const OPENED: usize = 200;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Settle<T> {
    #[default]
    Idle,
    Waiting { value: T, since: f64 },
}

pub(crate) enum SettleEvent<T> {
    Matched,
    Changed { value: T, now: f64, delay: f64 },
}

pub(crate) enum SettleEffect<T> {
    None,
    WakeAt(f64),
    Ready(T),
}

impl<T: PartialEq> Settle<T> {
    pub(crate) fn is_idle(&self) -> bool {
        matches!(self, Self::Idle)
    }

    pub(crate) fn wake_if(&self, same: impl FnOnce(&T) -> bool, now: f64, delay: f64) -> Option<f64> {
        match self {
            Self::Waiting { value, since } if same(value) && now - *since + 1e-9 < delay => Some(*since + delay),
            _ => None,
        }
    }

    pub(crate) fn step(&mut self, event: SettleEvent<T>) -> SettleEffect<T> {
        match (std::mem::take(self), event) {
            (_, SettleEvent::Matched) => SettleEffect::None,
            (Self::Waiting { value: prev, since }, SettleEvent::Changed { value, now, delay }) if prev == value => {
                if now - since + 1e-9 >= delay {
                    SettleEffect::Ready(value)
                } else {
                    *self = Self::Waiting { value: prev, since };
                    SettleEffect::WakeAt(since + delay)
                }
            }
            (_, SettleEvent::Changed { value, now, delay }) => {
                *self = Self::Waiting { value, since: now };
                SettleEffect::WakeAt(now + delay)
            }
        }
    }
}

#[derive(Default)]
pub struct Kept {
    written: Option<Value>,
    candidate: Settle<Value>,
    order: Vec<String>,
}

pub fn restore_places(host: &mut dyn RestoreHost) {
    let window_id = host.window_id().to_owned();
    if window_id.is_empty() {
        return;
    }
    let Some(v) = host
        .storage_window_rows(&window_id)
        .get(KEY)
        .and_then(|t| serde_json::from_str::<Value>(t).ok())
    else {
        return;
    };
    let places: Vec<Place> = v["places"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(session, p)| {
            Some(Place {
                session: session.clone(),
                row: p[0].as_str()?.to_owned(),
                at: p[1].as_f64()? as f32,
                far: p[2].as_bool().unwrap_or(false),
            })
        })
        .collect();
    let touched: Vec<(String, bool)> = v["opened"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| Some((d[0].as_str()?.to_owned(), d[1].as_bool()?)))
        .collect();
    host.kept_places_mut().order = touched.iter().map(|(k, _)| k.clone()).collect();
    host.restore_expanded(touched);
    host.restore_places(places);
    if let RestoreRoute::Session { id, .. } = host.route() {
        host.reopen_place(&id);
    }
    host.kept_places_mut().written = Some(v);
}

pub fn land_place(host: &mut dyn RestoreHost, id: &str, tx: &mut Tx) -> bool {
    let Some(row) = host.place_due_row(id).map(str::to_owned) else { return false };
    if !host.timeline_has_row(id, &row) {
        return false;
    }
    host.land_place(id, tx);
    true
}

pub fn poll_places(host: &mut dyn RestoreHost, now: f64, tx: &mut Tx) -> bool {
    let changed = poll_due(host, now, tx);
    write_places(host, now, tx);
    changed
}

fn poll_due(host: &mut dyn RestoreHost, now: f64, tx: &mut Tx) -> bool {
    if let RestoreRoute::Session { id, .. } = host.route()
        && host.place_due(&id)
    {
        if land_place(host, &id, tx) {
            return true;
        }
        if host.wait_place(&id, now) {
            host.read_toward_place(&id, tx);
            tx.wake_at(now + 0.25);
            return false;
        }
        return true;
    }
    false
}

fn write_places(host: &mut dyn RestoreHost, now: f64, tx: &mut Tx) {
    if !host.persists() || host.window_id().is_empty() {
        return;
    }
    let value = timeline_json(host);
    let empty_unwritten = host.kept_places().written.is_none()
        && value["places"].as_object().is_some_and(Map::is_empty)
        && value["opened"].as_array().is_some_and(Vec::is_empty);
    if empty_unwritten {
        host.kept_places_mut().written = Some(value);
        return;
    }
    if host.kept_places().written.as_ref() == Some(&value) {
        if !host.kept_places().candidate.is_idle() {
            host.kept_places_mut().candidate.step(SettleEvent::Matched);
        }
        return;
    }
    if let Some(at) = host.kept_places().candidate.wake_if(|v| *v == value, now, SETTLE) {
        tx.wake_at(at);
        return;
    }
    match host.kept_places_mut().candidate.step(SettleEvent::Changed { value, now, delay: SETTLE }) {
        SettleEffect::Ready(value) => {
            crate::doc::save_window_key(host, KEY, &value);
            host.kept_places_mut().written = Some(value);
            crate::preview::preview_place(host);
        }
        SettleEffect::WakeAt(at) => tx.wake_at(at),
        SettleEffect::None => {}
    }
}

fn timeline_json(host: &mut dyn RestoreHost) -> Value {
    let shown = host.route().session_id().map(str::to_owned);
    let tab_ids = host.session_tab_ids();
    let sessions: Vec<&str> = tab_ids.iter().map(String::as_str).chain(shown.as_deref()).collect();
    let places: Map<String, Value> = host
        .timeline_places(&sessions)
        .into_iter()
        .map(|p| (p.session, json!([p.row, p.at, p.far])))
        .collect();
    let touched: HashMap<String, bool> = host.touched_expanded().into_iter().collect();
    let opened: Vec<Value> = {
        let order = &mut host.kept_places_mut().order;
        order.retain(|k| touched.contains_key(k));
        let mut fresh: Vec<&String> = touched.keys().filter(|k| !order.contains(k)).collect();
        fresh.sort();
        order.extend(fresh.into_iter().cloned());
        let from = order.len().saturating_sub(OPENED);
        order[from..].iter().filter_map(|k| touched.get(k).map(|&v| json!([k, v]))).collect()
    };
    json!({ "places": places, "opened": opened })
}