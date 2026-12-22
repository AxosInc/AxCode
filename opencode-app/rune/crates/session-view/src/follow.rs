
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Follow {
    #[default]
    Following,
    Detached { far: bool },
    Anchored { key: String, far: bool },
}

#[derive(Clone, Copy, Debug)]
pub enum Event<'a> {
    AtEnd(bool),
    Far(bool),
    Disclosure { opening: bool, row: &'a str, header: &'a str },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Keep(String),
}

impl Follow {
    pub fn following(&self) -> bool {
        matches!(self, Follow::Following)
    }

    pub fn far(&self) -> bool {
        matches!(self, Follow::Detached { far: true } | Follow::Anchored { far: true, .. })
    }
}

pub fn step(state: Follow, event: Event) -> (Follow, Option<Effect>) {
    match (state, event) {
        (_, Event::AtEnd(true)) => (Follow::Following, None),
        (Follow::Following, Event::AtEnd(false)) => (Follow::Detached { far: false }, None),
        (state, Event::AtEnd(false)) => (state, None),
        (Follow::Following, Event::Far(false)) => (Follow::Following, None),
        (Follow::Following, Event::Far(true)) => (Follow::Detached { far: true }, None),
        (Follow::Detached { .. }, Event::Far(far)) => (Follow::Detached { far }, None),
        (Follow::Anchored { key, .. }, Event::Far(far)) => (Follow::Anchored { key, far }, None),
        (Follow::Following, Event::Disclosure { .. }) => (Follow::Following, None),
        (state, Event::Disclosure { opening, row, header }) => {
            let key = if opening { row } else { header }.to_owned();
            (Follow::Anchored { key: key.clone(), far: state.far() }, Some(Effect::Keep(key)))
        }
    }
}