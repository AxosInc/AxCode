
use std::cell::RefCell;

use rune::{Anim, AnimExt as _, Curve, Easing, Live};

pub(super) const FADE_OUT: f32 = 0.09;
pub(super) const HANDOFF_DELAY: f32 = 0.09;
pub(super) const FADE_IN: f32 = 0.14;
pub(super) const FADE: f32 = FADE_OUT;

pub struct Fades {
    pub working: Fade,
    pub interrupted: Fade,
    pub footer: Fade,
    pub pending_gate: Live<f32>,
}

impl Default for Fades {
    fn default() -> Self {
        Self {
            working: Fade::default(),
            interrupted: Fade::default(),
            footer: Fade::default(),
            pending_gate: Live::new(1.0),
        }
    }
}

impl Fades {
    pub fn due(&self, now: f64) -> bool {
        self.leaving_until().is_some_and(|u| now >= u)
    }
    pub fn resting(&self) -> bool {
        self.leaving_until().is_none()
    }
    pub fn leaving_until(&self) -> Option<f64> {
        [&self.working, &self.interrupted, &self.footer]
            .into_iter()
            .filter_map(|f| f.leaving_until())
            .reduce(f64::min)
    }
    pub fn settle(&mut self, now: f64) -> bool {
        self.working.settle(now) | self.interrupted.settle(now) | self.footer.settle(now)
    }
    pub fn binding_pending(&self) -> rune::live::Binding<f32> {
        self.pending_gate
            .smooth_with(Anim::from(Curve::tween(FADE_IN, Easing::EASE_OUT)))
            .rest_with(Anim::from(Curve::tween(0.07, Easing::EXIT)))
    }
}

pub struct Fade {
    opacity: Live<f32>,
    state: RefCell<State>,
}

impl Default for Fade {
    fn default() -> Self {
        Self { opacity: Live::new(0.0), state: RefCell::default() }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct State {
    key: String,
    phase: Phase,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Phase {
    #[default]
    Out,
    In,
    Leaving { until: f64 },
}

impl Phase {
    fn opacity(self) -> f32 {
        if self == Phase::In { 1.0 } else { 0.0 }
    }
}

enum Event<'a> {
    Seen { key: &'a str, on: bool, now: f64, reduced: bool, fade_fresh_in: bool },
    Tick { now: f64 },
}

#[derive(Default)]
struct Effects {
    publish: Option<(Option<f32>, f32, bool)>,
    changed: bool,
}

fn same_session(a: &str, b: &str) -> bool {
    let sa = a.split('\u{0}').next().unwrap_or("");
    let sb = b.split('\u{0}').next().unwrap_or("");
    !sa.is_empty() && sa == sb
}

fn step(state: &mut State, event: Event) -> Effects {
    match event {
        Event::Seen { key, on, now, reduced, fade_fresh_in } => {
            let fresh = state.key != key;
            let live_transfer = fresh && on && state.phase == Phase::In && same_session(&state.key, key);
            let smooth_fresh = fresh && !live_transfer && fade_fresh_in && on && !reduced && same_session(&state.key, key);
            let next = match (state.phase, on) {
                (_, true) => Phase::In,
                _ if fresh || reduced => Phase::Out,
                (Phase::In, false) => Phase::Leaving { until: now + f64::from(FADE_OUT) },
                (Phase::Leaving { until }, false) if now < until => Phase::Leaving { until },
                _ => Phase::Out,
            };
            let publish = if smooth_fresh {
                Some((Some(0.0), 1.0, false))
            } else if fresh || next.opacity() != state.phase.opacity() {
                Some((None, next.opacity(), fresh || reduced))
            } else {
                None
            };
            if fresh {
                state.key = key.to_owned();
            }
            let changed = next != state.phase;
            state.phase = next;
            Effects { publish, changed }
        }
        Event::Tick { now } => match state.phase {
            Phase::Leaving { until } if now >= until => {
                state.phase = Phase::Out;
                Effects { publish: None, changed: true }
            }
            _ => Effects::default(),
        },
    }
}

impl Fade {
    pub fn show(&self, key: &str, on: bool, now: f64, reduced: bool) -> bool {
        self.show_with(key, on, now, reduced, false)
    }

    pub fn show_fresh_in(&self, key: &str, on: bool, now: f64, reduced: bool) -> bool {
        self.show_with(key, on, now, reduced, true)
    }

    fn show_with(&self, key: &str, on: bool, now: f64, reduced: bool, fade_fresh_in: bool) -> bool {
        let mut state = self.state.borrow_mut();
        let fx = step(&mut state, Event::Seen { key, on, now, reduced, fade_fresh_in });
        if let Some((from, to, snap)) = fx.publish {
            if let Some(start) = from {
                let _ = self.opacity.snap(start);
            }
            let _ = if snap { self.opacity.snap(to) } else { self.opacity.set(to) };
        }
        state.phase != Phase::Out
    }

    pub fn is_visible_for(&self, key: &str) -> bool {
        let s = self.state.borrow();
        s.key == key && s.phase != Phase::Out
    }



    pub fn binding(&self) -> rune::live::Binding<f32> {
        self.opacity.smooth_with(Curve::tween(FADE_IN, Easing::EASE_OUT)).rest_with(Curve::tween(FADE_OUT, Easing::EXIT))
    }

    pub fn binding_after_fade(&self) -> rune::live::Binding<f32> {
        self.opacity
            .smooth_with(Anim::from(Curve::tween(FADE_IN, Easing::EASE_OUT)).delay(HANDOFF_DELAY))
            .rest_with(Curve::tween(FADE_OUT, Easing::EXIT))
    }

    pub fn binding_working(&self, delay_in: bool) -> rune::live::Binding<f32> {
        let enter = if delay_in {
            Anim::from(Curve::tween(FADE_IN, Easing::EASE_OUT)).delay(HANDOFF_DELAY)
        } else {
            Anim::from(Curve::tween(FADE_IN, Easing::EASE_OUT))
        };
        self.opacity.smooth_with(enter).rest_with(Curve::tween(FADE_OUT, Easing::EXIT))
    }

    fn leaving_until(&self) -> Option<f64> {
        match self.state.borrow().phase {
            Phase::Leaving { until } => Some(until),
            _ => None,
        }
    }

    fn settle(&mut self, now: f64) -> bool {
        let fx = step(self.state.get_mut(), Event::Tick { now });
        fx.changed
    }
}