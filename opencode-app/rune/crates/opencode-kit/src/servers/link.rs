
use rune::machine::Effects;

use crate::wire_error::{WireError, WireKind};

pub const QUIET: f64 = 2.0;
pub const SUSPECT_FOR: f64 = 45.0 + QUIET;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Link {
    #[default]
    Connecting,
    Online,
    Reopening { since: f64, shown: bool },
    Suspect { since: f64, shown: bool },
    Slow { since: f64 },
    Offline { since: f64, why: Offline },
    Intercepted { since: f64 },
    SignedOut,
    Incompatible,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offline {
    Refused,
    Silent,
}

#[derive(Clone, Debug)]
pub enum Event {
    StreamUp,
    StreamDown { now: f64, error: Option<WireError> },
    Unreachable { now: f64 },
    FirstReadsSlow { now: f64 },
    Healthy { compatible: bool },
    Unauthorized,
    NetworkChanged,
    CallFailed { now: f64 },
    Heard,
    Unanswered { now: f64, error: Option<WireError> },
    Tick { now: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    Repaint,
    WakeAt(f64),
    Reconnect,
}

impl Link {
    pub fn step(&mut self, event: Event) -> Effects<Effect> {
        use Effect::*;
        let before = self.clone();
        let effects = match (&*self, event) {
            (_, Event::StreamUp) | (Link::Connecting | Link::Offline { .. } | Link::SignedOut | Link::Incompatible, Event::Healthy { compatible: true }) => {
                *self = Link::Online;
                Effects::none()
            }
            (_, Event::Healthy { compatible: false }) => {
                *self = Link::Incompatible;
                Effects::none()
            }
            (_, Event::Unauthorized) => {
                *self = Link::SignedOut;
                Effects::none()
            }
            (_, Event::StreamDown { now, error }) => match error.as_ref().map(|e| &e.kind) {
                Some(WireKind::Redirected { .. } | WireKind::NotOpenCode { .. }) => {
                    *self = Link::Intercepted { since: now };
                    Effects::none()
                }
                Some(WireKind::Status { status: 401 | 403, .. }) => {
                    *self = Link::SignedOut;
                    Effects::none()
                }
                Some(WireKind::Unreachable(_)) if !matches!(self, Link::Online | Link::Suspect { .. }) => {
                    *self = Link::Offline { since: now, why: Offline::Refused };
                    Effects::none()
                }
                _ if matches!(self, Link::Suspect { .. }) => {
                    let Link::Suspect { shown, .. } = *self else { return Effects::none() };
                    *self = Link::Reopening { since: now, shown };
                    if shown { Effects::none() } else { Effects::one(WakeAt(now + QUIET)) }
                }
                _ if matches!(self, Link::Online | Link::Connecting) => {
                    *self = Link::Reopening { since: now, shown: false };
                    Effects::one(WakeAt(now + QUIET))
                }
                Some(WireKind::TimedOut) => {
                    *self = Link::Offline { since: now, why: Offline::Silent };
                    Effects::none()
                }
                _ => Effects::none(),
            },
            (_, Event::Unreachable { now }) => {
                *self = Link::Offline { since: now, why: Offline::Refused };
                Effects::none()
            }
            (Link::Online | Link::Connecting, Event::FirstReadsSlow { now }) => {
                *self = Link::Slow { since: now };
                Effects::none()
            }
            (Link::SignedOut | Link::Incompatible, Event::Unanswered { .. }) => Effects::none(),
            (_, Event::Unanswered { now, error }) => {
                let why = if matches!(error.as_ref().map(|e| &e.kind), Some(WireKind::Unreachable(_))) { Offline::Refused } else { Offline::Silent };
                *self = Link::Offline { since: now, why };
                Effects::none()
            }
            (Link::Offline { .. } | Link::Intercepted { .. } | Link::Reopening { .. } | Link::Suspect { .. } | Link::Slow { .. } | Link::Connecting, Event::NetworkChanged) => {
                *self = Link::Connecting;
                Effects::one(Reconnect)
            }
            (Link::Online, Event::CallFailed { now }) => {
                *self = Link::Suspect { since: now, shown: false };
                Effects::one(WakeAt(now + QUIET))
            }
            (Link::Suspect { .. }, Event::Heard) => {
                *self = Link::Online;
                Effects::none()
            }
            (Link::Suspect { since, shown }, Event::Tick { now }) => {
                let (since, shown) = (*since, *shown);
                if now + 1e-3 >= since + SUSPECT_FOR {
                    *self = Link::Online;
                    return Effects::one(Repaint);
                }
                if shown || now + 1e-3 < since + QUIET {
                    return Effects::one(WakeAt(if shown { since + SUSPECT_FOR } else { since + QUIET }));
                }
                *self = Link::Suspect { since, shown: true };
                Effects::one(WakeAt(since + SUSPECT_FOR))
            }
            (Link::Reopening { since, shown: false }, Event::Tick { now }) => {
                let since = *since;
                if now + 1e-3 < since + QUIET {
                    Effects::one(WakeAt(since + QUIET))
                } else {
                    *self = Link::Reopening { since, shown: true };
                    Effects::none()
                }
            }
            _ => Effects::none(),
        };
        if *self != before {
            let mut e = effects;
            e.extend(std::iter::once(Repaint));
            return e;
        }
        effects
    }

    pub fn shown(&self) -> bool {
        !matches!(self, Link::Online | Link::Connecting | Link::Reopening { shown: false, .. } | Link::Suspect { shown: false, .. })
    }

    pub fn reconnecting(&self) -> bool {
        matches!(self, Link::Reopening { shown: true, .. } | Link::Suspect { shown: true, .. })
    }

    pub fn ticks(&self) -> bool {
        matches!(self, Link::Reopening { shown: false, .. } | Link::Suspect { .. })
    }

    pub fn dropped(&self) -> bool {
        matches!(self, Link::Reopening { .. } | Link::Offline { .. } | Link::Intercepted { .. })
    }
}
