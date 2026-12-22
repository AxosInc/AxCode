
const IDLE: f64 = 2.5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Overlay {
    #[default]
    Loading,
    Paused,
    Active { due: f64 },
    Idle,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Loaded { paused: bool, now: f64 },
    Playback { paused: bool, now: f64 },
    Moved { now: f64 },
    Left,
    Tick { now: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    WakeAt(f64),
}

impl Overlay {
    pub fn shown(self) -> bool {
        matches!(self, Self::Paused | Self::Active { .. })
    }
}

pub fn step(state: &mut Overlay, event: Event) -> Option<Effect> {
    let active = |now: f64| (Overlay::Active { due: now + IDLE }, Some(Effect::WakeAt(now + IDLE)));
    let (next, effect) = match (*state, event) {
        (Overlay::Loading, Event::Loaded { paused: true, .. }) => (Overlay::Paused, None),
        (Overlay::Loading, Event::Loaded { paused: false, now }) => active(now),
        (Overlay::Paused, Event::Playback { paused: false, now }) => active(now),
        (Overlay::Active { .. } | Overlay::Idle, Event::Playback { paused: true, .. }) => (Overlay::Paused, None),
        (Overlay::Active { .. } | Overlay::Idle, Event::Moved { now }) => active(now),
        (Overlay::Active { .. }, Event::Left) => (Overlay::Idle, None),
        (Overlay::Active { due }, Event::Tick { now }) if now >= due => (Overlay::Idle, None),
        _ => return None,
    };
    *state = next;
    effect
}