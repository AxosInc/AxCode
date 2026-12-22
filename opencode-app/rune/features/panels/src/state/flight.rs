
use rune::Tx;

use crate::host::PanelsHost;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaneFlight {
    #[default]
    Idle,
    Owed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneFlightEvent {
    Opened,
    PollBegan,
    PollEnded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneFlightEffect {
    Animate,
}

impl PaneFlight {
    pub fn step(&mut self, event: PaneFlightEvent) -> Option<PaneFlightEffect> {
        match event {
            PaneFlightEvent::Opened => {
                *self = Self::Owed;
                None
            }
            PaneFlightEvent::PollBegan => {
                *self = Self::Idle;
                None
            }
            PaneFlightEvent::PollEnded => (std::mem::take(self) == Self::Owed).then_some(PaneFlightEffect::Animate),
        }
    }
}

pub(super) fn step(host: &dyn PanelsHost, event: PaneFlightEvent) -> Option<PaneFlightEffect> {
    let cell = &host.side().pane_flight;
    let mut flight = cell.get();
    let effect = flight.step(event);
    cell.set(flight);
    effect
}

pub fn begin_poll(host: &dyn PanelsHost) {
    step(host, PaneFlightEvent::PollBegan);
}

pub fn end_poll(host: &dyn PanelsHost, tx: &mut Tx) {
    if step(host, PaneFlightEvent::PollEnded) == Some(PaneFlightEffect::Animate) {
        tx.animated();
    }
}