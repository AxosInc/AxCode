
use super::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modality {
    Pointer,
    Keyboard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryFocus {
    First,
    Last,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Pointer,
    Keyboard(EntryFocus),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    Agent,
    Effort,
    Speed,
    Project,
}

impl MenuKind {
    pub fn kind(self) -> Kind {
        match self {
            Self::Agent => Kind::Agent,
            Self::Effort => Kind::Effort,
            Self::Speed => Kind::Speed,
            Self::Project => Kind::Project,
        }
    }

    pub fn from_kind(kind: Kind) -> Option<Self> {
        match kind {
            Kind::Agent => Some(Self::Agent),
            Kind::Effort => Some(Self::Effort),
            Kind::Speed => Some(Self::Speed),
            Kind::Project => Some(Self::Project),
            Kind::Model => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Closed,
    Model,
    Menu {
        kind: MenuKind,
        modality: Modality,
        active: Option<String>,
    },
}

impl State {
    pub fn kind(&self) -> Option<Kind> {
        match self {
            Self::Closed => None,
            Self::Model => Some(Kind::Model),
            Self::Menu { kind, .. } => Some(kind.kind()),
        }
    }

    pub fn menu_active(&self) -> Option<&str> {
        match self {
            Self::Menu { active, .. } => active.as_deref(),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseReason {
    Picked,
    Escape,
    Tab,
    Outside,
    Replaced,
}

pub enum Event<'a> {
    Open {
        kind: Kind,
        gesture: Gesture,
        items: &'a [String],
    },
    Close(CloseReason),
    Hover(String),
    Step {
        step: i64,
        items: &'a [String],
    },
    Jump {
        last: bool,
        items: &'a [String],
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    FocusModelSearch,
    Focus {
        key: String,
        ring: bool,
        scroll_option: Option<String>,
    },
    ReturnTrigger {
        key: &'static str,
        ring: bool,
    },
    FocusComposer,
    LeaveFocus,
}

pub fn step(state: &mut State, event: Event<'_>) -> Effect {
    match event {
        Event::Open { kind, gesture, items } => {
            if state.kind() == Some(kind) {
                return step(state, Event::Close(CloseReason::Escape));
            }
            match MenuKind::from_kind(kind) {
                None => {
                    *state = State::Model;
                    Effect::FocusModelSearch
                }
                Some(mk) => {
                    let modality = match gesture {
                        Gesture::Pointer => Modality::Pointer,
                        Gesture::Keyboard(_) => Modality::Keyboard,
                    };
                    let active = match gesture {
                        Gesture::Pointer => None,
                        Gesture::Keyboard(EntryFocus::First) => items.first().cloned(),
                        Gesture::Keyboard(EntryFocus::Last) => items.last().cloned(),
                    };
                    let (key, ring) = match (&active, modality) {
                        (Some(k), Modality::Keyboard) => (format!("option-{k}"), true),
                        _ => (format!("picker-{}", kind.key()), false),
                    };
                    let scroll_option = active.clone();
                    *state = State::Menu { kind: mk, modality, active };
                    Effect::Focus { key, ring, scroll_option }
                }
            }
        }
        Event::Close(reason) => {
            let prev = std::mem::take(state);
            match prev {
                State::Closed => Effect::None,
                State::Model => match reason {
                    CloseReason::Replaced => Effect::LeaveFocus,
                    CloseReason::Picked | CloseReason::Escape | CloseReason::Tab | CloseReason::Outside => Effect::FocusComposer,
                },
                State::Menu { kind: MenuKind::Project, .. } => match reason {
                    CloseReason::Replaced | CloseReason::Outside => Effect::LeaveFocus,
                    CloseReason::Picked | CloseReason::Escape | CloseReason::Tab => Effect::FocusComposer,
                },
                State::Menu { kind, modality, .. } => match reason {
                    CloseReason::Outside | CloseReason::Replaced => Effect::LeaveFocus,
                    CloseReason::Picked | CloseReason::Escape | CloseReason::Tab => Effect::ReturnTrigger {
                        key: kind.kind().key(),
                        ring: modality == Modality::Keyboard,
                    },
                },
            }
        }
        Event::Hover(key) => match state {
            State::Menu { active, .. } => {
                *active = Some(key.clone());
                Effect::Focus { key: format!("option-{key}"), ring: false, scroll_option: None }
            }
            _ => Effect::None,
        },
        Event::Step { step: delta, items } => match state {
            State::Menu { active, .. } if !items.is_empty() => {
                let len = items.len();
                let next_idx = match active.as_ref().and_then(|cur| items.iter().position(|k| k == cur)) {
                    Some(at) => (at as i64 + delta).rem_euclid(len as i64) as usize,
                    None if delta >= 0 => 0,
                    None => len - 1,
                };
                let key = items[next_idx].clone();
                *active = Some(key.clone());
                Effect::Focus { key: format!("option-{key}"), ring: true, scroll_option: Some(key) }
            }
            _ => Effect::None,
        },
        Event::Jump { last, items } => match state {
            State::Menu { active, .. } => {
                let Some(key) = (if last { items.last() } else { items.first() }).cloned() else {
                    return Effect::None;
                };
                *active = Some(key.clone());
                Effect::Focus { key: format!("option-{key}"), ring: true, scroll_option: Some(key) }
            }
            _ => Effect::None,
        },
    }
}