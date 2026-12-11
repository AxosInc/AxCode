
use std::collections::{BTreeSet, VecDeque};
use std::time::Duration;

use rune::time::Instant;

use super::types::{
    AttachOutcome, ControlFrame, REGISTER_TIMEOUT_MS, RETRY_BASE_MS, RETRY_MAX_MS,
    STREAM_CAPABILITY, new_connection_id,
};

pub const MAX_IN_FLIGHT_COMMANDS: usize = 16;
const MAX_RECENT_REQUESTS: usize = 256;
const MIN_EVENT_RETRY_INTERVAL: Duration = Duration::from_millis(1_000);
const PLUGINS_POLL: Duration = Duration::from_millis(100);
const PLUGINS_WAIT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginsPoll {
    Asked,
    Waiting { next_at: Instant },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockReason {
    Replaced,
    Missing,
    RemoteUnproxied,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum AttachState {
    #[default]
    Idle,
    Connecting {
        attempt: u64,
        connection_id: String,
        failures: u32,
        deadline: Instant,
        plugin_updated: bool,
        after_load: bool,
    },
    Loading {
        attempt: u64,
        failures: u32,
        until: Instant,
        poll: PluginsPoll,
    },
    Attached {
        attempt: u64,
        connection_id: String,
        capabilities: Vec<String>,
        stream_active: bool,
        in_flight: BTreeSet<String>,
        recent: VecDeque<String>,
        published_hash: Option<u64>,
    },
    Backoff {
        attempt: u64,
        failures: u32,
        next_at: Instant,
    },
    Unavailable,
    Unsupported,
    Blocked { reason: BlockReason },
    Closed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttachEvent {
    EnsureAttached,
    RequireRemoteProxy,
    ServerConnected,
    PluginUpdated,
    Control { frame: ControlFrame },
    AttachEnded { attempt: u64, outcome: AttachOutcome },
    StreamActivated { attempt: u64 },
    StreamEnded { attempt: u64, replaced: bool, reason: String },
    PluginsListed { attempt: u64, any: bool },
    Tick,
    CommandFinished { request_id: String },
    StateChanged { hash: u64 },
    SessionCreated,
    SessionMoved,
    Take,
    Released,
    Dispose,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttachEffect {
    StartAttach { attempt: u64, connection_id: String },
    ListPlugins { attempt: u64 },
    AbortAttach { attempt: u64 },
    ActivateTunnel { attempt: u64, connection_id: String, capabilities: Vec<String> },
    SendState { connection_id: String },
    FetchCommand { connection_id: String, request_id: String },
    CancelCommands { request_ids: Vec<String> },
    ScheduleTimer { at: Instant },
    SettlePromptGates,
    SetMcpSuppressed { suppressed: bool },
}

#[derive(Clone, Debug, Default)]
pub struct AttachMachine {
    pub state: AttachState,
    next_attempt: u64,
    last_attach_at: Option<Instant>,
    rapid_retries: u32,
    ever_attached: bool,
}

impl AttachMachine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_attached(&self) -> bool {
        matches!(self.state, AttachState::Attached { .. })
    }

    pub fn suppresses_local_mcp(&self) -> bool {
        match self.state {
            AttachState::Attached { .. }
            | AttachState::Blocked { reason: BlockReason::Replaced } => true,
            AttachState::Connecting { failures, .. }
            | AttachState::Loading { failures, .. }
            | AttachState::Backoff { failures, .. } => self.ever_attached && failures <= 2,
            AttachState::Idle
            | AttachState::Unavailable
            | AttachState::Unsupported
            | AttachState::Blocked {
                reason: BlockReason::Missing | BlockReason::RemoteUnproxied,
            }
            | AttachState::Closed => false,
        }
    }

    pub fn is_connecting(&self) -> bool {
        matches!(self.state, AttachState::Connecting { .. })
    }

    pub fn should_suppress_mcp(&self) -> bool {
        self.is_attached()
    }

    pub fn prompt_gate_settled(&self) -> bool {
        matches!(
            self.state,
            AttachState::Attached { .. }
                | AttachState::Backoff { .. }
                | AttachState::Unavailable
                | AttachState::Unsupported
                | AttachState::Blocked { .. }
                | AttachState::Closed
        )
    }

    pub fn connection_id(&self) -> Option<&str> {
        match &self.state {
            AttachState::Connecting { connection_id, .. }
            | AttachState::Attached { connection_id, .. } => Some(connection_id.as_str()),
            _ => None,
        }
    }

    pub fn attempt(&self) -> Option<u64> {
        match &self.state {
            AttachState::Connecting { attempt, .. }
            | AttachState::Loading { attempt, .. }
            | AttachState::Attached { attempt, .. } => Some(*attempt),
            _ => None,
        }
    }

    pub fn capabilities(&self) -> &[String] {
        match &self.state {
            AttachState::Attached { capabilities, .. } => capabilities.as_slice(),
            _ => &[],
        }
    }

    pub fn advertises_stream(&self) -> bool {
        self.capabilities().iter().any(|c| c == STREAM_CAPABILITY)
    }

    pub fn is_request_in_flight(&self, connection_id: &str, request_id: &str) -> bool {
        matches!(
            &self.state,
            AttachState::Attached { connection_id: cur, in_flight, .. }
                if cur == connection_id && in_flight.contains(request_id)
        )
    }

    pub fn mark_state_published(&mut self, hash: u64) {
        if let AttachState::Attached { published_hash, .. } = &mut self.state {
            *published_hash = Some(hash);
        }
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        match &self.state {
            AttachState::Connecting { deadline, .. } => Some(*deadline),
            AttachState::Backoff { next_at, .. } => Some(*next_at),
            AttachState::Loading { poll: PluginsPoll::Waiting { next_at }, .. } => Some(*next_at),
            _ => None,
        }
    }

    pub fn step(&mut self, event: AttachEvent, now: Instant) -> Vec<AttachEffect> {
        if matches!(self.state, AttachState::Closed) {
            return Vec::new();
        }
        match event {
            AttachEvent::Dispose => self.dispose(),
            AttachEvent::RequireRemoteProxy => self.block(BlockReason::RemoteUnproxied),
            AttachEvent::EnsureAttached => match &self.state {
                AttachState::Idle | AttachState::Blocked { reason: BlockReason::RemoteUnproxied } => {
                    self.start_attach(now)
                }
                _ => Vec::new(),
            },
            AttachEvent::ServerConnected => match &self.state {
                AttachState::Idle
                | AttachState::Connecting { .. }
                | AttachState::Loading { .. }
                | AttachState::Unavailable
                | AttachState::Unsupported
                | AttachState::Backoff { .. } => self.start_attach(now),
                _ => Vec::new(),
            },
            AttachEvent::PluginUpdated => match &mut self.state {
                AttachState::Connecting { plugin_updated, .. } => {
                    *plugin_updated = true;
                    Vec::new()
                }
                AttachState::Loading { .. }
                | AttachState::Unavailable
                | AttachState::Unsupported
                | AttachState::Backoff { .. } => self.start_attach_throttled(now),
                _ => Vec::new(),
            },
            AttachEvent::SessionCreated => match &self.state {
                AttachState::Blocked { reason: BlockReason::Missing } | AttachState::Idle => {
                    self.start_attach(now)
                }
                _ => Vec::new(),
            },
            AttachEvent::Take | AttachEvent::Released => match &self.state {
                AttachState::Blocked { reason: BlockReason::Replaced } => self.start_attach(now),
                _ => Vec::new(),
            },
            AttachEvent::SessionMoved => match &self.state {
                AttachState::Blocked { .. } => Vec::new(),
                _ => self.start_attach_throttled(now),
            },
            AttachEvent::Control { frame } => self.handle_control(frame),
            AttachEvent::AttachEnded { attempt, outcome } => self.handle_ended(attempt, outcome, now),
            AttachEvent::StreamActivated { attempt } => {
                if let AttachState::Attached { attempt: cur, stream_active, .. } = &mut self.state
                    && *cur == attempt
                {
                    *stream_active = true;
                }
                Vec::new()
            }
            AttachEvent::StreamEnded { attempt, replaced, reason } => {
                let outcome = if replaced {
                    AttachOutcome::Replaced
                } else if reason.is_empty() {
                    AttachOutcome::Closed
                } else {
                    AttachOutcome::Transport(reason)
                };
                self.handle_ended_inner(attempt, outcome, now, true)
            }
            AttachEvent::PluginsListed { attempt, any } => self.handle_plugins_listed(attempt, any, now),
            AttachEvent::Tick => self.handle_tick(now),
            AttachEvent::CommandFinished { request_id } => {
                if let AttachState::Attached { in_flight, recent, .. } = &mut self.state
                    && in_flight.remove(&request_id)
                {
                    record_recent(recent, request_id);
                }
                Vec::new()
            }
            AttachEvent::StateChanged { hash } => {
                if let AttachState::Attached { connection_id, published_hash, .. } = &mut self.state {
                    if *published_hash == Some(hash) {
                        return Vec::new();
                    }
                    *published_hash = Some(hash);
                    return vec![AttachEffect::SendState { connection_id: connection_id.clone() }];
                }
                Vec::new()
            }
        }
    }

    fn start_attach(&mut self, now: Instant) -> Vec<AttachEffect> {
        self.start_attach_with_failures(now, 0)
    }

    fn start_attach_throttled(&mut self, now: Instant) -> Vec<AttachEffect> {
        if let Some(prev) = self.last_attach_at
            && now.saturating_duration_since(prev) < MIN_EVENT_RETRY_INTERVAL
        {
            let mut effects = self.abort_current();
            self.rapid_retries = self.rapid_retries.saturating_add(1);
            let failures = self.rapid_retries;
            let next_at = now + backoff_delay(failures);
            self.state = AttachState::Backoff { attempt: self.next_attempt, failures, next_at };
            effects.push(AttachEffect::ScheduleTimer { at: next_at });
            return effects;
        }
        self.rapid_retries = 0;
        self.start_attach(now)
    }

    fn start_attach_with_failures(&mut self, now: Instant, failures: u32) -> Vec<AttachEffect> {
        self.start_attach_as(now, failures, false)
    }

    fn handle_plugins_listed(&mut self, attempt: u64, any: bool, now: Instant) -> Vec<AttachEffect> {
        let AttachState::Loading { attempt: cur, failures, until, poll } = &mut self.state else {
            return Vec::new();
        };
        if *cur != attempt || *poll != PluginsPoll::Asked {
            return Vec::new();
        }
        if any || now >= *until {
            let failures = *failures;
            return self.start_attach_as(now, failures, true);
        }
        let next_at = now + PLUGINS_POLL;
        *poll = PluginsPoll::Waiting { next_at };
        vec![AttachEffect::ScheduleTimer { at: next_at }]
    }

    fn start_attach_as(&mut self, now: Instant, failures: u32, after_load: bool) -> Vec<AttachEffect> {
        let mut effects = self.abort_current();
        self.next_attempt = self.next_attempt.saturating_add(1);
        self.last_attach_at = Some(now);
        let attempt = self.next_attempt;
        let connection_id = new_connection_id();
        let deadline = now + Duration::from_millis(REGISTER_TIMEOUT_MS);
        self.state = AttachState::Connecting {
            attempt,
            connection_id: connection_id.clone(),
            failures,
            deadline,
            plugin_updated: false,
            after_load,
        };
        effects.push(AttachEffect::StartAttach { attempt, connection_id });
        effects.push(AttachEffect::ScheduleTimer { at: deadline });
        effects
    }

    fn handle_control(&mut self, frame: ControlFrame) -> Vec<AttachEffect> {
        match frame {
            ControlFrame::Foreign | ControlFrame::Unrecognized { .. } => Vec::new(),
            ControlFrame::Incompatible => {
                let mut effects = self.abort_current();
                self.ever_attached = false;
                self.state = AttachState::Unsupported;
                effects.push(AttachEffect::SetMcpSuppressed { suppressed: false });
                effects.push(AttachEffect::SettlePromptGates);
                effects
            }
            ControlFrame::Attached { capabilities } => {
                let AttachState::Connecting { attempt, connection_id, .. } = &self.state else {
                    return Vec::new();
                };
                let (attempt, connection_id) = (*attempt, connection_id.clone());
                self.rapid_retries = 0;
                self.ever_attached = true;
                self.state = AttachState::Attached {
                    attempt,
                    connection_id: connection_id.clone(),
                    capabilities: capabilities.clone(),
                    stream_active: false,
                    in_flight: BTreeSet::new(),
                    recent: VecDeque::new(),
                    published_hash: None,
                };
                vec![
                    AttachEffect::ActivateTunnel {
                        attempt,
                        connection_id: connection_id.clone(),
                        capabilities,
                    },
                    AttachEffect::SetMcpSuppressed { suppressed: true },
                    AttachEffect::SendState { connection_id },
                    AttachEffect::SettlePromptGates,
                ]
            }
            ControlFrame::Command { request_id } => {
                let AttachState::Attached { connection_id, in_flight, recent, .. } = &mut self.state else {
                    return Vec::new();
                };
                if recent.iter().any(|r| r == &request_id)
                    || in_flight.len() >= MAX_IN_FLIGHT_COMMANDS
                    || !in_flight.insert(request_id.clone())
                {
                    return Vec::new();
                }
                vec![AttachEffect::FetchCommand {
                    connection_id: connection_id.clone(),
                    request_id,
                }]
            }
            ControlFrame::Cancel { request_id } => {
                let AttachState::Attached { in_flight, recent, .. } = &mut self.state else {
                    return Vec::new();
                };
                if in_flight.remove(&request_id) {
                    record_recent(recent, request_id.clone());
                    vec![AttachEffect::CancelCommands { request_ids: vec![request_id] }]
                } else {
                    Vec::new()
                }
            }
        }
    }

    fn handle_ended(&mut self, attempt: u64, outcome: AttachOutcome, now: Instant) -> Vec<AttachEffect> {
        self.handle_ended_inner(attempt, outcome, now, false)
    }

    fn handle_ended_inner(
        &mut self,
        attempt: u64,
        outcome: AttachOutcome,
        now: Instant,
        from_stream: bool,
    ) -> Vec<AttachEffect> {
        if !from_stream
            && matches!(
                &self.state,
                AttachState::Attached { attempt: cur, stream_active: true, .. } if *cur == attempt
            )
            && matches!(outcome, AttachOutcome::Closed | AttachOutcome::Transport(_))
        {
            return Vec::new();
        }
        let (matches_attempt, was_attached, prev_failures, saw_plugin_update, in_flight) = match &mut self.state {
            AttachState::Connecting { attempt: cur, failures, plugin_updated, .. } => {
                (*cur == attempt, false, *failures, *plugin_updated, Vec::new())
            }
            AttachState::Attached { attempt: cur, in_flight, .. } => {
                (*cur == attempt, true, 0, false, std::mem::take(in_flight).into_iter().collect())
            }
            _ => (false, false, 0, false, Vec::new()),
        };
        let first_refusal = matches!(self.state, AttachState::Connecting { after_load: false, .. });
        if !matches_attempt {
            return Vec::new();
        }
        let mut effects = Vec::new();
        if !in_flight.is_empty() {
            effects.push(AttachEffect::CancelCommands { request_ids: in_flight });
        }
        match outcome {
            AttachOutcome::Unsupported => {
                self.ever_attached = false;
                self.state = AttachState::Unsupported;
                if was_attached {
                    effects.push(AttachEffect::SetMcpSuppressed { suppressed: false });
                }
            }
            AttachOutcome::Unavailable if saw_plugin_update => {
                effects.extend(self.start_attach_throttled(now));
                return effects;
            }
            AttachOutcome::Unavailable if first_refusal => {
                self.state = AttachState::Loading {
                    attempt,
                    failures: prev_failures,
                    until: now + PLUGINS_WAIT,
                    poll: PluginsPoll::Asked,
                };
                effects.push(AttachEffect::ListPlugins { attempt });
                return effects;
            }
            AttachOutcome::Unavailable => {
                self.ever_attached = false;
                self.state = AttachState::Unavailable;
                if was_attached {
                    effects.push(AttachEffect::SetMcpSuppressed { suppressed: false });
                }
            }
            AttachOutcome::Replaced => {
                self.state = AttachState::Blocked { reason: BlockReason::Replaced };
            }
            AttachOutcome::Missing => {
                self.ever_attached = false;
                self.state = AttachState::Blocked { reason: BlockReason::Missing };
                if was_attached {
                    effects.push(AttachEffect::SetMcpSuppressed { suppressed: false });
                }
            }
            AttachOutcome::Closed | AttachOutcome::Transport(_) => {
                let failures = prev_failures.saturating_add(1);
                let delay = backoff_delay(failures);
                let next_at = now + delay;
                self.state = AttachState::Backoff { attempt, failures, next_at };
                effects.push(AttachEffect::ScheduleTimer { at: next_at });
            }
        }
        effects.push(AttachEffect::SettlePromptGates);
        effects
    }

    fn handle_tick(&mut self, now: Instant) -> Vec<AttachEffect> {
        match &self.state {
            AttachState::Connecting { attempt, failures, deadline, .. } if now >= *deadline => {
                let attempt = *attempt;
                let next_failures = failures.saturating_add(1);
                let next_at = now + backoff_delay(next_failures);
                self.state = AttachState::Backoff { attempt, failures: next_failures, next_at };
                vec![
                    AttachEffect::AbortAttach { attempt },
                    AttachEffect::ScheduleTimer { at: next_at },
                    AttachEffect::SettlePromptGates,
                ]
            }
            AttachState::Backoff { failures, next_at, .. } if now >= *next_at => {
                let prev_failures = *failures;
                self.start_attach_with_failures(now, prev_failures)
            }
            AttachState::Loading { attempt, poll: PluginsPoll::Waiting { next_at }, .. } if now >= *next_at => {
                let attempt = *attempt;
                if let AttachState::Loading { poll, .. } = &mut self.state {
                    *poll = PluginsPoll::Asked;
                }
                vec![AttachEffect::ListPlugins { attempt }]
            }
            _ => Vec::new(),
        }
    }

    fn block(&mut self, reason: BlockReason) -> Vec<AttachEffect> {
        if matches!(self.state, AttachState::Blocked { reason: cur } if cur == reason) {
            return Vec::new();
        }
        let mut effects = self.abort_current();
        self.state = AttachState::Blocked { reason };
        effects.push(AttachEffect::SettlePromptGates);
        effects
    }

    fn dispose(&mut self) -> Vec<AttachEffect> {
        let mut effects = self.abort_current();
        self.ever_attached = false;
        self.state = AttachState::Closed;
        effects.push(AttachEffect::SettlePromptGates);
        effects
    }

    fn abort_current(&mut self) -> Vec<AttachEffect> {
        let mut effects = Vec::new();
        match &mut self.state {
            AttachState::Connecting { attempt, .. } => {
                effects.push(AttachEffect::AbortAttach { attempt: *attempt });
            }
            AttachState::Attached { attempt, in_flight, .. } => {
                let ids: Vec<String> = std::mem::take(in_flight).into_iter().collect();
                if !ids.is_empty() {
                    effects.push(AttachEffect::CancelCommands { request_ids: ids });
                }
                effects.push(AttachEffect::AbortAttach { attempt: *attempt });
                effects.push(AttachEffect::SetMcpSuppressed { suppressed: false });
            }
            _ => {}
        }
        effects
    }
}

fn record_recent(recent: &mut VecDeque<String>, request_id: String) {
    if recent.len() >= MAX_RECENT_REQUESTS {
        recent.pop_front();
    }
    recent.push_back(request_id);
}

fn backoff_delay(failures: u32) -> Duration {
    let shift = failures.saturating_sub(1).min(5);
    let ms = RETRY_BASE_MS.saturating_mul(1u64 << shift).min(RETRY_MAX_MS);
    Duration::from_millis(ms)
}