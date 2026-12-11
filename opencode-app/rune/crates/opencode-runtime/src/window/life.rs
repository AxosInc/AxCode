
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Life {
    #[default]
    Open,
    Torn,
    Settings,
    Closing,
    Closed,
    Kept,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LifeEvent {
    Kept,
    Closing { keep: bool },
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LifeEffect {
    None,
    SaveIds,
    Forget,
    Keep,
}

impl Life {
    pub fn step(self, event: LifeEvent) -> (Life, LifeEffect) {
        match (self, event) {
            (Life::Torn, LifeEvent::Kept) => (Life::Open, LifeEffect::SaveIds),
            (Life::Torn, LifeEvent::Closing { .. }) | (Life::Open, LifeEvent::Closing { keep: false }) => (Life::Closing, LifeEffect::Forget),
            (Life::Open, LifeEvent::Closing { keep: true }) => (Life::Kept, LifeEffect::Keep),
            (Life::Settings, LifeEvent::Closing { .. }) => (Life::Closing, LifeEffect::Keep),
            (Life::Closing, LifeEvent::Closed) => (Life::Closed, LifeEffect::None),
            (state, _) => (state, LifeEffect::None),
        }
    }

    pub fn saved(self) -> bool {
        self == Life::Open
    }

    pub fn listed(self) -> bool {
        matches!(self, Life::Open | Life::Kept)
    }

    pub fn is_settings(self) -> bool {
        self == Life::Settings
    }
}