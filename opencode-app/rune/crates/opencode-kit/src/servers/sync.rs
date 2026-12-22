
use rune::machine::{Attempt, Effects};

use super::probe::HttpBase;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StreamStatus {
    Connecting,
    Connected,
    Disconnected,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Connection {
    #[default]
    Idle,
    Disconnected { stale: bool, handshake: bool },
    AwaitingHandshake { stale: bool },
    Live,
    Disposed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConnectionEvent {
    StatusChanged(StreamStatus),
    HandshakeReceived,
    Disposed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConnectionEffect {
    Invalidate,
    Sync { restart: bool },
}

pub fn step_connection(state: &mut Connection, event: ConnectionEvent) -> Effects<ConnectionEffect> {
    use Connection as S;
    if *state == S::Disposed {
        return Effects::none();
    }
    match event {
        ConnectionEvent::Disposed => {
            *state = S::Disposed;
            Effects::none()
        }
        ConnectionEvent::HandshakeReceived => match *state {
            S::Idle => {
                *state = S::Disconnected { stale: false, handshake: true };
                Effects::none()
            }
            S::AwaitingHandshake { stale } => {
                *state = S::Live;
                Effects::one(ConnectionEffect::Sync { restart: stale })
            }
            S::Disconnected { stale, handshake: false } => {
                *state = S::Disconnected { stale, handshake: true };
                Effects::none()
            }
            _ => Effects::none(),
        },
        ConnectionEvent::StatusChanged(StreamStatus::Connected) => match *state {
            S::Idle => {
                *state = S::AwaitingHandshake { stale: false };
                Effects::none()
            }
            S::Disconnected { stale, handshake: true } => {
                *state = S::Live;
                Effects::one(ConnectionEffect::Sync { restart: stale })
            }
            S::Disconnected { stale, handshake: false } => {
                *state = S::AwaitingHandshake { stale };
                Effects::none()
            }
            _ => Effects::none(),
        },
        ConnectionEvent::StatusChanged(_) => {
            if matches!(state, S::Disconnected { .. }) {
                return Effects::none();
            }
            *state = S::Disconnected { stale: *state != S::Idle, handshake: false };
            Effects::one(ConnectionEffect::Invalidate)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Endpoint {
    Idle { http: HttpBase, attempt: Attempt },
    Resolving { http: HttpBase, attempt: Attempt },
    Disposed,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EndpointEvent {
    Reported(HttpBase),
    ResolveStarted,
    ResolveSucceeded { attempt: Attempt, http: HttpBase },
    ResolveFailed { attempt: Attempt },
    Disposed,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EndpointEffect {
    TransportUpdate(HttpBase),
    StreamResync,
}

impl Endpoint {
    pub fn new(http: HttpBase) -> Endpoint {
        Endpoint::Idle { http, attempt: Attempt(0) }
    }

    pub fn resolving(&self) -> Option<Attempt> {
        match self {
            Endpoint::Resolving { attempt, .. } => Some(*attempt),
            _ => None,
        }
    }
}

pub fn step_endpoint(state: &mut Endpoint, event: EndpointEvent) -> Effects<EndpointEffect> {
    let (http, attempt) = match &*state {
        Endpoint::Disposed => return Effects::none(),
        Endpoint::Idle { http, attempt } | Endpoint::Resolving { http, attempt } => (http.clone(), *attempt),
    };
    match event {
        EndpointEvent::Disposed => {
            *state = Endpoint::Disposed;
            Effects::none()
        }
        EndpointEvent::ResolveStarted => {
            *state = Endpoint::Resolving { http, attempt: Attempt(attempt.0 + 1) };
            Effects::none()
        }
        EndpointEvent::Reported(next) => {
            if next == http {
                return Effects::none();
            }
            *state = Endpoint::Idle { http: next.clone(), attempt };
            Effects::two(EndpointEffect::TransportUpdate(next), EndpointEffect::StreamResync)
        }
        EndpointEvent::ResolveSucceeded { attempt: a, .. } | EndpointEvent::ResolveFailed { attempt: a } if state.resolving() != Some(a) => Effects::none(),
        EndpointEvent::ResolveSucceeded { http: next, .. } if next != http => {
            *state = Endpoint::Idle { http: next.clone(), attempt };
            Effects::one(EndpointEffect::TransportUpdate(next))
        }
        EndpointEvent::ResolveSucceeded { .. } | EndpointEvent::ResolveFailed { .. } => {
            *state = Endpoint::Idle { http, attempt };
            Effects::none()
        }
    }
}