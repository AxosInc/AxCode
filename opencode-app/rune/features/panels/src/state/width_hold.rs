
use std::cell::{Cell, RefCell};

use crate::SessionPane;
use crate::host::PanelsHost;

#[derive(Default)]
pub struct StripScroll {
    pub x: Cell<f32>,
    pub laid: RefCell<Option<(String, f32, bool)>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum StripWidthHold {
    #[default]
    Released,
    Holding {
        hold: f32,
        pane_w: f32,
        count: usize,
        session_id: String,
    },
}

#[derive(Clone, Debug)]
pub struct MouseClose {
    pub session_id: String,
    pub pane_w: f32,
    pub closed_w: f32,
    pub is_last: bool,
    pub overflowing: bool,
    pub remaining: usize,
    pub gap: f32,
}

pub enum WidthHoldEvent {
    MouseClose(MouseClose),
    Release,
}

impl StripWidthHold {
    pub fn step(&mut self, event: WidthHoldEvent) {
        match event {
            WidthHoldEvent::Release => *self = Self::Released,
            WidthHoldEvent::MouseClose(m) => {
                if m.overflowing || m.remaining == 0 {
                    *self = Self::Released;
                    return;
                }
                let prev_hold = match self {
                    Self::Holding { hold, pane_w, count, session_id }
                        if *session_id == m.session_id
                            && (*pane_w - m.pane_w).abs() < 0.5
                            && *count == m.remaining + 1 =>
                    {
                        *hold
                    }
                    _ => 0.0,
                };
                let freed = if m.is_last { 0.0 } else { m.closed_w + m.gap };
                let hold = (prev_hold + freed).floor().max(0.0);
                *self = if hold > 0.0 {
                    Self::Holding { hold, pane_w: m.pane_w, count: m.remaining, session_id: m.session_id }
                } else {
                    Self::Released
                };
            }
        }
    }

    pub fn active(&self, session_id: &str, pane_w: f32, count: usize) -> f32 {
        match self {
            Self::Holding { hold, pane_w: w, count: c, session_id: sid }
                if sid == session_id && (*w - pane_w).abs() < 0.5 && *c == count =>
            {
                *hold
            }
            _ => 0.0,
        }
    }
}

pub fn release_strip_width_holds(host: &mut dyn PanelsHost) {
    let holds = &mut host.side_mut().width_holds;
    if holds.iter().any(|h| !matches!(h, StripWidthHold::Released)) {
        for h in holds.iter_mut() {
            h.step(WidthHoldEvent::Release);
        }
    }
}

pub fn release_pane_width_hold(host: &mut dyn PanelsHost, pane: SessionPane) -> bool {
    let slot = pane as usize;
    if !matches!(host.side().width_holds[slot], StripWidthHold::Released) {
        host.side_mut().width_holds[slot].step(WidthHoldEvent::Release);
        true
    } else {
        false
    }
}