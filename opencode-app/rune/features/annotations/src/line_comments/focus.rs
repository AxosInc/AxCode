
use rune::machine::{Attempt, Effects, Seq};

pub const TIMEOUT: f64 = 5.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub file: String,
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Focus {
    #[default]
    Idle,
    Active(Target),
    Pending { attempt: Attempt, due: f64, target: Target, active: Option<Target> },
}

pub enum Event {
    Set(Option<Target>, f64),
    Opened(Target, f64),
    Removed(Target),
    Reset,
    TimedOut { attempt: Attempt, now: f64 },
}

pub enum Effect {
    WakeAt(f64),
}

impl Focus {
    pub fn target(&self) -> Option<&Target> {
        match self {
            Focus::Pending { target, .. } => Some(target),
            _ => None,
        }
    }

    pub fn active(&self) -> Option<&Target> {
        match self {
            Focus::Idle => None,
            Focus::Active(t) => Some(t),
            Focus::Pending { active, .. } => active.as_ref(),
        }
    }

    fn due(&self) -> Option<(Attempt, f64)> {
        match self {
            Focus::Pending { attempt, due, .. } => Some((*attempt, *due)),
            _ => None,
        }
    }

    pub fn deadline(&self) -> Option<(Attempt, f64)> {
        self.due()
    }
}

pub fn step(seq: &mut Seq, f: &mut Focus, event: Event) -> Effects<Effect> {
    match event {
        Event::Set(None, _) => settle(f, f.active().cloned()),
        Event::Set(Some(target), now) => {
            if f.target() == Some(&target) {
                return Effects::none();
            }
            let active = f.active().cloned();
            request(seq, f, target, active, now)
        }
        Event::Opened(target, now) => {
            if f.target() == Some(&target) {
                if let Focus::Pending { active, .. } = f {
                    *active = Some(target);
                }
                return Effects::none();
            }
            request(seq, f, target.clone(), Some(target), now)
        }
        Event::Removed(target) => {
            let active = f.active().filter(|a| *a != &target).cloned();
            if f.target() == Some(&target) {
                settle(f, active)
            } else if f.active() == Some(&target) {
                match f {
                    Focus::Active(_) => settle(f, None),
                    Focus::Pending { active: a, .. } => {
                        *a = None;
                        Effects::none()
                    }
                    Focus::Idle => Effects::none(),
                }
            } else {
                Effects::none()
            }
        }
        Event::Reset => settle(f, None),
        Event::TimedOut { attempt, now } => {
            if !f.due().is_some_and(|(a, due)| a == attempt && now + 1e-3 >= due) {
                return Effects::none();
            }
            settle(f, f.active().cloned())
        }
    }
}

fn request(seq: &mut Seq, f: &mut Focus, target: Target, active: Option<Target>, now: f64) -> Effects<Effect> {
    let due = now + TIMEOUT;
    *f = Focus::Pending { attempt: seq.next(), due, target, active };
    Effects::one(Effect::WakeAt(due))
}

fn settle(f: &mut Focus, active: Option<Target>) -> Effects<Effect> {
    *f = active.map_or(Focus::Idle, Focus::Active);
    Effects::none()
}