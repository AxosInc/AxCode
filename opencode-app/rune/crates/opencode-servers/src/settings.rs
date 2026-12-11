
use opencode_kit::servers::key::ServerKey;
use rune::machine::{Attempt, Effects};

use crate::health::{Health, ProbeResult};
use crate::plugin_server::{PluginStage, PluginStatus};
use crate::registry::ServerConn;

pub const SERVER_RETRY_TIMEOUT_MS: u64 = 35_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reason {
    Offline,
    Incompatible,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Availability {
    Ready { connection: ServerConn, health: Option<Health> },
    Starting,
    Unauthorized { connection: Option<ServerConn> },
    Unreachable { reason: Reason, connection: Option<ServerConn> },
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Input<'a> {
    pub connection: Option<&'a ServerConn>,
    pub source: Option<Option<PluginStage>>,
    pub health: Option<&'a Health>,
    pub signed_out: bool,
}

pub fn availability(input: Input<'_>) -> Availability {
    if let Some(ServerConn::Plugin { status: PluginStatus::Stage(stage), .. }) = input.connection {
        return staged(*stage);
    }
    let Some(conn) = input.connection else {
        if let Some(Some(stage)) = input.source {
            return staged(stage);
        }
        return Availability::Unreachable { reason: Reason::Offline, connection: None };
    };
    let connection = Some(conn.clone());
    match input.health {
        _ if input.signed_out => Availability::Unauthorized { connection },
        Some(Health::Probe(ProbeResult::Unauthorized) | Health::Auth) => Availability::Unauthorized { connection },
        Some(Health::Starting) => Availability::Starting,
        Some(Health::Incompatible) => Availability::Unreachable { reason: Reason::Incompatible, connection },
        Some(Health::Stopped) => Availability::Unreachable { reason: Reason::Stopped, connection },
        Some(Health::Probe(ProbeResult::Unreachable)) => Availability::Unreachable { reason: Reason::Offline, connection },
        health => Availability::Ready { connection: conn.clone(), health: health.cloned() },
    }
}

fn staged(stage: PluginStage) -> Availability {
    match stage {
        PluginStage::Starting => Availability::Starting,
        PluginStage::Auth => Availability::Unauthorized { connection: None },
        PluginStage::Failed => Availability::Unreachable { reason: Reason::Offline, connection: None },
        PluginStage::Stopped => Availability::Unreachable { reason: Reason::Stopped, connection: None },
        PluginStage::Incompatible => Availability::Unreachable { reason: Reason::Incompatible, connection: None },
    }
}

impl Availability {
    pub fn pages_connection(&self) -> Option<&ServerConn> {
        match self {
            Availability::Ready { connection, .. } => Some(connection),
            _ => None,
        }
    }

    pub fn can_index(&self) -> bool {
        matches!(self, Availability::Ready { .. })
    }

    pub fn can_hold_project_route(&self) -> bool {
        matches!(self, Availability::Ready { .. } | Availability::Starting)
    }

    pub fn health(&self) -> Option<Health> {
        match self {
            Availability::Ready { health, .. } => health.clone(),
            Availability::Starting => Some(Health::Starting),
            Availability::Unauthorized { .. } => Some(Health::UNAUTHORIZED),
            Availability::Unreachable { reason: Reason::Offline, .. } => Some(Health::UNREACHABLE),
            Availability::Unreachable { reason: Reason::Incompatible, .. } => Some(Health::Incompatible),
            Availability::Unreachable { reason: Reason::Stopped, .. } => Some(Health::Stopped),
        }
    }

    pub fn unreachable(&self) -> bool {
        matches!(self, Availability::Unreachable { .. } | Availability::Unauthorized { .. })
    }

    pub fn unauthorized_http(&self) -> Option<&ServerConn> {
        match self {
            Availability::Unauthorized { connection: Some(c @ ServerConn::Http { .. }) } => Some(c),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Retry {
    Idle { server: ServerKey, attempt: Attempt },
    Retrying { server: ServerKey, attempt: Attempt },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RetryEvent {
    ServerSynced(ServerKey),
    Clicked,
    Settled { attempt: Attempt },
    TimedOut { attempt: Attempt },
    Disposed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RetryEffect {
    Run { attempt: Attempt, timeout_ms: u64 },
    TimeoutCancel,
}

impl Retry {
    pub fn server(&self) -> &ServerKey {
        match self {
            Retry::Idle { server, .. } | Retry::Retrying { server, .. } => server,
        }
    }

    pub fn new(server: ServerKey) -> Retry {
        Retry::Idle { server, attempt: Attempt(0) }
    }

    pub fn retrying(&self) -> bool {
        matches!(self, Retry::Retrying { .. })
    }

    fn parts(&self) -> (&ServerKey, Attempt) {
        match self {
            Retry::Idle { server, attempt } | Retry::Retrying { server, attempt } => (server, *attempt),
        }
    }
}

pub fn step(state: &mut Retry, event: RetryEvent) -> Effects<RetryEffect> {
    let (server, attempt) = (state.parts().0.clone(), state.parts().1);
    let retrying = state.retrying();
    match event {
        RetryEvent::ServerSynced(next) if next == server => Effects::none(),
        RetryEvent::ServerSynced(next) => {
            *state = Retry::Idle { server: next, attempt };
            if retrying { Effects::one(RetryEffect::TimeoutCancel) } else { Effects::none() }
        }
        RetryEvent::Clicked if retrying => Effects::none(),
        RetryEvent::Clicked => {
            let attempt = Attempt(attempt.0 + 1);
            *state = Retry::Retrying { server, attempt };
            Effects::one(RetryEffect::Run { attempt, timeout_ms: SERVER_RETRY_TIMEOUT_MS })
        }
        _ if !retrying => Effects::none(),
        RetryEvent::Disposed => {
            *state = Retry::Idle { server, attempt };
            Effects::one(RetryEffect::TimeoutCancel)
        }
        RetryEvent::Settled { attempt: a } | RetryEvent::TimedOut { attempt: a } if a != attempt => Effects::none(),
        RetryEvent::Settled { .. } => {
            *state = Retry::Idle { server, attempt };
            Effects::one(RetryEffect::TimeoutCancel)
        }
        RetryEvent::TimedOut { .. } => {
            *state = Retry::Idle { server, attempt };
            Effects::none()
        }
    }
}