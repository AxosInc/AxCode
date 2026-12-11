
use rune::{Color, El, TextStyle, text};

use opencode_kit::model::ToolStatus;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Running,
    Done,
    Failed,
    Steered,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub state: State,
    pub steps: Vec<String>,
    pub taken: usize,
    pub ms: Option<i64>,
    pub result: Option<String>,
    pub error: Option<String>,
}

impl Run {
    pub fn from_status(status: &ToolStatus) -> Self {
        let state = match status {
            ToolStatus::Running | ToolStatus::Pending => State::Running,
            ToolStatus::Error => State::Failed,
            ToolStatus::Completed => State::Done,
        };
        Run { state, steps: Vec::new(), taken: 0, ms: None, result: None, error: None }
    }

    pub fn line(&self) -> String {
        match self.state {
            State::Running => self.steps.last().cloned().unwrap_or_else(|| opencode_i18n::t!("rune.subagent.starting").to_owned()),
            State::Done => self.result.clone().unwrap_or_else(|| opencode_i18n::t!("session.child.status.succeeded").to_owned()),
            State::Failed => self.error.clone().unwrap_or_else(|| opencode_i18n::t!("session.child.status.failed").to_owned()),
            State::Steered => opencode_i18n::t!("rune.subagent.steered").to_owned(),
        }
    }
}

pub fn elapsed(ms: i64) -> String {
    let t = (ms / 1000).max(0);
    match t {
        0..60 => format!("{t}s"),
        60..3600 => format!("{}m {:02}s", t / 60, t % 60),
        _ => format!("{}h {:02}m", t / 3600, t / 60 % 60),
    }
}

pub fn run_time(key: String, ms: i64, font: TextStyle, color: Color) -> El {
    text(elapsed(ms)).key(key).font(font.features("\"tnum\"")).color(color)
}