
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Modality {
    #[default]
    Pointer,
    Keyboard,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub modality: Modality,
    pub origin: Origin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Trigger(String),
    Point { focused: Option<String> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Keys,
    Outside,
    Picked,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    Focus { key: String, ring: bool },
    Blur,
}

pub fn opening(opened: &Opened, surface: &str, lit: Option<String>) -> (String, bool) {
    match (opened.modality, lit) {
        (Modality::Keyboard, Some(key)) => (key, true),
        _ => (surface.to_owned(), false),
    }
}

pub fn closing(opened: Opened, reason: Reason, keys: bool) -> Option<Effect> {
    let keyboard = opened.modality == Modality::Keyboard;
    match (opened.origin, reason) {
        (Origin::Trigger(key), Reason::Picked) => Some(Effect::Focus { key, ring: keyboard }),
        (Origin::Point { focused: Some(key) }, Reason::Picked) => Some(Effect::Focus { key, ring: keys }),
        (Origin::Point { focused: None }, Reason::Picked) => None,
        (Origin::Trigger(key), Reason::Keys) => Some(Effect::Focus { key, ring: keyboard }),
        (Origin::Trigger(key), Reason::Outside) => Some(Effect::Focus { key, ring: false }),
        (Origin::Point { focused: Some(key) }, Reason::Keys) => Some(Effect::Focus { key, ring: true }),
        (Origin::Point { .. }, Reason::Outside) => None,
        (Origin::Point { focused: None }, Reason::Keys) => Some(Effect::Blur),
    }
}