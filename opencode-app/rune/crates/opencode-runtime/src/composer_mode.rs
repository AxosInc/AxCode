
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    #[default]
    Normal,
    Shell,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Input { bang: bool },
    Shell,
    Normal,
    Escape,
    Backspace { empty: bool },
    Synced(Mode),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    ClosePopovers,
    ClearDraft,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub effects: Vec<Effect>,
    pub handled: bool,
}

impl Step {
    fn none() -> Step {
        Step::default()
    }

    fn took(effects: Vec<Effect>) -> Step {
        Step { effects, handled: true }
    }
}

pub fn step(mode: &mut Mode, event: Event) -> Step {
    match (*mode, event) {
        (Mode::Normal, Event::Input { bang: true }) => {
            *mode = Mode::Shell;
            Step::took(vec![Effect::ClosePopovers, Effect::ClearDraft])
        }
        (_, Event::Input { .. }) => Step::none(),
        (_, Event::Shell) => {
            *mode = Mode::Shell;
            Step { effects: vec![Effect::ClosePopovers], handled: false }
        }
        (_, Event::Normal) => {
            *mode = Mode::Normal;
            Step::none()
        }
        (Mode::Shell, Event::Escape | Event::Backspace { empty: true }) => {
            *mode = Mode::Normal;
            Step::took(Vec::new())
        }
        (Mode::Normal, Event::Escape) | (_, Event::Backspace { .. }) => Step::none(),
        (_, Event::Synced(next)) => {
            *mode = next;
            Step::none()
        }
    }
}