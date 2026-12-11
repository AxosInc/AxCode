
use opencode_kit::servers::ServerKey;
use rune::machine::Effects;

use super::StepMode;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Frame {
    pub mode: StepMode,
    pub query: String,
    pub active: Option<String>,
}

pub(crate) enum Event {
    Drilled { project: String, server: Option<ServerKey>, active: Option<String> },
    Servers { active: Option<String> },
    Others { active: Option<String> },
    BranchChosen(String),
    Back,
    Key(KeyDown),
}

pub(crate) struct KeyDown {
    pub key: Pressed,
    pub at_start: bool,
    pub at_end: bool,
    pub empty: bool,
    pub active: Option<Lit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pressed {
    Forward,
    Backward,
    Backspace,
    Escape,
    Other,
}

pub(crate) enum Lit {
    Project { id: String, server: Option<ServerKey>, key: String, drillable: bool },
    Other,
    Add,
    Row,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    Focus(Option<String>),
    Query(String),
    CreateFrom { project: String, server: Option<ServerKey>, directory: String, branch: String },
    Close,
}

pub(crate) fn step(mode: &mut StepMode, query: &str, history: &mut Vec<Frame>, event: Event) -> (Effects<Effect>, bool) {
    match event {
        Event::Drilled { project, server, active } => {
            if !matches!(mode, StepMode::Projects | StepMode::Others) {
                return (Effects::none(), false);
            }
            (enter(mode, query, history, active, StepMode::Worktrees { project, server, direct: false, base: None }), false)
        }
        Event::BranchChosen(branch) => {
            let StepMode::Branches { project, server, directory, .. } = &*mode else { return (Effects::none(), false) };
            (Effects::one(Effect::CreateFrom { project: project.clone(), server: server.clone(), directory: directory.clone(), branch }), true)
        }
        Event::Servers { active } => {
            if *mode == StepMode::Servers {
                return (Effects::none(), false);
            }
            (enter(mode, query, history, active, StepMode::Servers), false)
        }
        Event::Others { active } => {
            if *mode != StepMode::Projects {
                return (Effects::none(), false);
            }
            (enter(mode, query, history, active, StepMode::Others), false)
        }
        Event::Back => (back(mode, history), false),
        Event::Key(k) => key(mode, query, history, k),
    }
}

fn key(mode: &mut StepMode, query: &str, history: &mut Vec<Frame>, k: KeyDown) -> (Effects<Effect>, bool) {
    if k.key == Pressed::Forward && k.at_end {
        match k.active {
            Some(Lit::Project { id, server, key, drillable: true }) => return (step(mode, query, history, Event::Drilled { project: id, server, active: Some(key) }).0, true),
            Some(Lit::Other) if *mode == StepMode::Projects => return (step(mode, query, history, Event::Others { active: Some("other".into()) }).0, true),
            Some(Lit::Add) => return (step(mode, query, history, Event::Servers { active: Some("+add".into()) }).0, true),
            _ => {}
        }
    }
    if *mode == StepMode::Projects {
        return (Effects::none(), false);
    }
    if k.key == Pressed::Escape && matches!(mode, StepMode::Worktrees { direct: true, .. } | StepMode::Branches { direct: true, .. }) {
        return (Effects::one(Effect::Close), true);
    }
    if (k.key == Pressed::Backward && k.at_start) || (k.key == Pressed::Backspace && k.empty) || k.key == Pressed::Escape {
        return (back(mode, history), true);
    }
    (Effects::none(), false)
}

fn enter(mode: &mut StepMode, query: &str, history: &mut Vec<Frame>, active: Option<String>, next: StepMode) -> Effects<Effect> {
    let from = std::mem::replace(mode, next);
    history.push(Frame { mode: from, query: query.to_owned(), active });
    Effects::two(Effect::Query(String::new()), Effect::Focus(None))
}

fn back(mode: &mut StepMode, history: &mut Vec<Frame>) -> Effects<Effect> {
    let Some(top) = history.pop() else { return Effects::none() };
    *mode = top.mode;
    Effects::two(Effect::Query(top.query), Effect::Focus(top.active))
}