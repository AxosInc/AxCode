
use rune::Easing;

pub const EASE_OUT: Easing = Easing::EASE_OUT;

pub fn css_ease_in_out(t: f64) -> f64 {
    f64::from(Easing::EASE_IN_OUT.eval(t.clamp(0.0, 1.0) as f32))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tween {
    At(f64),
    Moving { from: f64, to: f64, since: f64, secs: f64, easing: Easing },
}

impl Tween {
    pub fn value(&self, now: f64) -> f64 {
        match *self {
            Tween::At(v) => v,
            Tween::Moving { from, to, since, secs, easing } => {
                let t = ((now - since) / secs).clamp(0.0, 1.0);
                from + (to - from) * f64::from(easing.eval(t as f32))
            }
        }
    }

    pub fn target(&self) -> f64 {
        match *self {
            Tween::At(v) | Tween::Moving { to: v, .. } => v,
        }
    }

    pub fn set(&mut self, to: f64, now: f64, secs: f64, easing: Easing) {
        if self.target() == to {
            return;
        }
        let from = self.value(now);
        *self = Tween::Moving { from, to, since: now, secs, easing };
    }

    pub fn moving(&self, now: f64) -> bool {
        matches!(*self, Tween::Moving { since, secs, .. } if now - since < secs)
    }
}

pub fn due(elapsed: f64, at: f64) -> bool {
    elapsed >= at - 1e-9
}