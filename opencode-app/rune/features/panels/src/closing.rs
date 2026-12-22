
use std::time::Duration;

use crate::SessionPane;
use crate::state::ResolvedEntry;
use crate::view::SIDE_REST;

#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    Sliding { session_id: String, entry: Box<ResolvedEntry>, until: f64 },
}

pub enum Event {
    LastTabClosed { session_id: String, entry: Box<ResolvedEntry>, at: f64 },
    Frame { clock: f64, shut: bool },
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    WakeAfter(Duration),
    Redraw,
}

impl State {
    pub fn step(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::LastTabClosed { session_id, entry, at } => {
                *self = State::Sliding { session_id, entry, until: at + SIDE_REST };
                vec![Effect::WakeAfter(Duration::from_secs_f64(SIDE_REST))]
            }
            Event::Frame { clock, shut } => match self {
                State::Sliding { until, .. } if clock >= *until || !shut => {
                    *self = State::Idle;
                    vec![Effect::Redraw]
                }
                _ => Vec::new(),
            },
        }
    }

    pub fn session(&self) -> Option<&str> {
        match self {
            State::Sliding { session_id, .. } => Some(session_id),
            State::Idle => None,
        }
    }

    pub fn held(&self, session: &str, pane: SessionPane) -> Option<&ResolvedEntry> {
        match self {
            State::Sliding { session_id, entry, .. } if session_id == session && entry.pane == pane => Some(entry),
            _ => None,
        }
    }
}