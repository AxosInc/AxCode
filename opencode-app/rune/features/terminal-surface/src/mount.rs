
use rune::machine::Effects;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mount {
    Live { connection: u32 },
    Failed { connection: u32 },
    Unmounted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MountEvent {
    Sync { shown: bool, connection: u32 },
    Failed { shown: bool, connection: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MountEffect {
    Mount,
}

impl Mount {
    pub fn step(&mut self, event: MountEvent) -> Effects<MountEffect> {
        let (next, effects) = match (*self, event) {
            (Mount::Live { connection: was }, MountEvent::Failed { shown: true, connection }) if connection > was => {
                (Mount::Live { connection }, Effects::one(MountEffect::Mount))
            }
            (Mount::Live { connection }, MountEvent::Failed { shown: true, .. }) => (Mount::Failed { connection }, Effects::none()),
            (Mount::Live { .. }, MountEvent::Failed { shown: false, .. }) => (Mount::Unmounted, Effects::none()),
            (Mount::Failed { .. }, MountEvent::Sync { shown: false, .. }) => (Mount::Unmounted, Effects::none()),
            (Mount::Failed { connection: was }, MountEvent::Sync { shown: true, connection }) if connection > was => {
                (Mount::Live { connection }, Effects::one(MountEffect::Mount))
            }
            (Mount::Unmounted, MountEvent::Sync { shown: true, connection }) => (Mount::Live { connection }, Effects::one(MountEffect::Mount)),
            (same, _) => (same, Effects::none()),
        };
        *self = next;
        effects
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    #[default]
    Unmeasured,
    Fitted { cols: u16, rows: u16, cell_px: (u32, u32) },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextDrag {
    #[default]
    Idle,
    Selecting { anchor: (u16, u32) },
    Extending,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeScroll {
    pub dir: i8,
    pub due: f64,
    pub block: bool,
}