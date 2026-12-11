
use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use opencode_kit::servers::ServerKey;
use rune::time::Instant;

use super::session::SessionAttachment;
use crate::App;

pub const COOLDOWN: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HoldState {
    #[default]
    Idle,
    Active,
    Cooldown { until: Instant },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldEvent {
    Sync { ongoing: bool, touched: bool, now: Instant },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HoldEffects {
    pub set_unthrottled: Option<bool>,
    pub wake_at: Option<Instant>,
}

pub fn step(state: &mut HoldState, event: HoldEvent) -> HoldEffects {
    let HoldEvent::Sync { ongoing, touched, now } = event;
    match (*state, ongoing, touched) {
        (HoldState::Idle, true, _) => {
            *state = HoldState::Active;
            HoldEffects { set_unthrottled: Some(true), wake_at: None }
        }
        (HoldState::Active, true, _) => HoldEffects::default(),
        (HoldState::Cooldown { .. }, true, _) => {
            *state = HoldState::Active;
            HoldEffects::default()
        }
        (HoldState::Idle, false, true) => {
            let until = now + COOLDOWN;
            *state = HoldState::Cooldown { until };
            HoldEffects { set_unthrottled: Some(true), wake_at: Some(until) }
        }
        (HoldState::Active | HoldState::Cooldown { .. }, false, true) => {
            let until = now + COOLDOWN;
            *state = HoldState::Cooldown { until };
            HoldEffects { set_unthrottled: None, wake_at: Some(until) }
        }
        (HoldState::Idle, false, false) => HoldEffects::default(),
        (HoldState::Active, false, false) => {
            let until = now + COOLDOWN;
            *state = HoldState::Cooldown { until };
            HoldEffects { set_unthrottled: None, wake_at: Some(until) }
        }
        (HoldState::Cooldown { until }, false, false) if now >= until => {
            *state = HoldState::Idle;
            HoldEffects { set_unthrottled: Some(false), wake_at: None }
        }
        (HoldState::Cooldown { until }, false, false) => {
            HoldEffects { set_unthrottled: None, wake_at: Some(until) }
        }
    }
}

pub(super) fn acquire_now(att: &mut SessionAttachment, app: &mut App, host_id: u64) {
    app.workspace_panes.browser.host.set_tab_unthrottled(host_id, true);
    att.hold_touched.push(host_id);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum RpcWake {
    #[default]
    Idle,
    Armed(Instant),
}

impl RpcWake {
    pub(super) fn step(&mut self, now: Instant, want: Option<Instant>) -> Option<Duration> {
        match (*self, want) {
            (_, None) => {
                *self = Self::Idle;
                None
            }
            (Self::Armed(prev), Some(at)) if prev > now && prev <= at => None,
            (_, Some(at)) => {
                let delay = at.saturating_duration_since(now).max(Duration::from_millis(10));
                *self = Self::Armed(now + delay);
                Some(delay)
            }
        }
    }
}

#[derive(Default)]
pub(super) struct RpcHoldManager {
    states: BTreeMap<u64, HoldState>,
}

impl RpcHoldManager {
    pub fn is_idle(&self) -> bool {
        self.states.is_empty()
    }

    pub fn sync(
        &mut self,
        app: &mut App,
        sessions: &mut BTreeMap<(ServerKey, String), SessionAttachment>,
        now: Instant,
    ) -> Option<Instant> {
        let mut ongoing_tabs: HashSet<u64> = HashSet::new();
        let mut touched_tabs: HashSet<u64> = HashSet::new();
        for att in sessions.values_mut() {
            for hid in att.hold_touched.drain(..) {
                if app.workspace_panes.browser.host.tab(hid).is_some() {
                    touched_tabs.insert(hid);
                }
            }
            for cmd in &att.active_commands {
                ongoing_tabs.insert(cmd.target_host_tab());
            }
            if let Some(rec) = &att.trace_recording
                && rec.auto_stopped.is_none()
            {
                ongoing_tabs.insert(rec.host_id);
            }
            for (&hid, rec) in &att.cpu_started {
                if rec.auto_stopped.is_none() {
                    ongoing_tabs.insert(hid);
                }
            }
            for &hid in att.heap_chunks.keys() {
                ongoing_tabs.insert(hid);
            }
            if app.session_busy(&att.session_id)
                && let Some(wire_id) = att.agent_tab_id.as_deref()
                && let Some(&hid) = att.wire_to_host.get(wire_id)
            {
                ongoing_tabs.insert(hid);
            }
        }

        self.states
            .retain(|&hid, _| app.workspace_panes.browser.host.tab(hid).is_some());
        ongoing_tabs.retain(|&hid| app.workspace_panes.browser.host.tab(hid).is_some());
        touched_tabs.retain(|&hid| app.workspace_panes.browser.host.tab(hid).is_some());

        let mut all_tabs: Vec<u64> = self.states.keys().copied().collect();
        for &hid in ongoing_tabs.iter().chain(touched_tabs.iter()) {
            if !self.states.contains_key(&hid) && !all_tabs.contains(&hid) {
                all_tabs.push(hid);
            }
        }

        let mut earliest_wake: Option<Instant> = None;
        for hid in all_tabs {
            let ongoing = ongoing_tabs.contains(&hid);
            let touched = touched_tabs.contains(&hid);
            let state = self.states.entry(hid).or_default();
            let eff = step(state, HoldEvent::Sync { ongoing, touched, now });
            if let Some(unthrottled) = eff.set_unthrottled {
                app.workspace_panes.browser.host.set_tab_unthrottled(hid, unthrottled);
            }
            if let Some(w) = eff.wake_at {
                earliest_wake = Some(earliest_wake.map_or(w, |cur| cur.min(w)));
            }
            if *state == HoldState::Idle {
                self.states.remove(&hid);
            }
        }
        earliest_wake
    }
}