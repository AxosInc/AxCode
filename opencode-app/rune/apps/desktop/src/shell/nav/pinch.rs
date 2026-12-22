
use rune::{MagnifyEvent, Tx};

use crate::App;

const THRESHOLD: f32 = 20.0;
const STEP: f32 = 0.2;
const END_S: f64 = 0.16;
pub const MIN: f32 = 0.2;
pub const MAX: f32 = 10.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Gesture {
    #[default]
    Idle,
    Gathering { total: f32 },
    Pinching { start: f32, total: f32 },
}

#[derive(Debug, Default)]
pub struct Pinch {
    gesture: Gesture,
    last: f64,
    level: Option<f32>,
}

impl Pinch {
    pub fn wheel(&mut self, zoom: f32, delta: f32, now: f64) -> Option<f32> {
        if now - self.last > END_S {
            self.gesture = Gesture::Idle;
        }
        self.last = now;
        match self.gesture {
            Gesture::Idle => {
                self.gesture = if delta.abs() < THRESHOLD { Gesture::Gathering { total: delta } } else { Gesture::Pinching { start: zoom, total: 0.0 } };
                None
            }
            _ if delta == 0.0 => None,
            Gesture::Gathering { total } => {
                let total = total + delta;
                self.gesture = if total.abs() < THRESHOLD { Gesture::Gathering { total } } else { Gesture::Pinching { start: zoom, total: 0.0 } };
                None
            }
            Gesture::Pinching { start, total } => {
                let total = total + delta;
                self.gesture = Gesture::Pinching { start, total };
                let target = (start - total / THRESHOLD * STEP).clamp(MIN, MAX);
                (target != zoom).then_some(target)
            }
        }
    }

    pub fn leveled(&mut self) {
        self.gesture = Gesture::Idle;
        self.level = None;
    }
}

fn wheel_pixels(ev: &MagnifyEvent, zoom: f32) -> f32 {
    let pixels = if cfg!(target_os = "macos") && !ev.wheel { -100.0 * (1.0 + ev.delta).max(0.01).ln() } else { -ev.delta * 200.0 };
    pixels / zoom
}

impl App {
    pub fn pinch(&mut self, ev: MagnifyEvent, tx: &mut Tx) -> bool {
        if !self.settings.pinch_zoom {
            return true;
        }
        let delta = wheel_pixels(&ev, *self.zoom);
        if let Some(zoom) = self.gestures.zoom_pinch.wheel(*self.zoom, delta, *self.clock) {
            tx.instant();
            self.gestures.zoom_pinch.level.get_or_insert(*self.zoom);
            *self.zoom = zoom;
        }
        true
    }

    pub fn set_pinch_zoom(&mut self, on: bool, tx: &mut Tx) {
        tx.instant();
        self.change_settings(|s| s.pinch_zoom = on);
        if let Some(level) = self.gestures.zoom_pinch.level.filter(|_| !on) {
            *self.zoom = level;
        }
        if !on {
            self.gestures.zoom_pinch.leveled();
        }
    }
}