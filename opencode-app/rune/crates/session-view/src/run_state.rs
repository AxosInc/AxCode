
use opencode_kit::model::{Message, Part, Retry, ToolStatus, Transcript};

use crate::TimelineHost;
use crate::working::Waiting;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionRunState {
    Idle,
    Running(LiveActivity),
    Stopping,
    Interrupted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveActivity {
    Working,
    Preparing(&'static str),
    Thinking,
    WaitingShell,
    WaitingScript,
    WaitingSubagents { count: usize },
    WaitingUser(Waiting),
    Retrying,
}

impl LiveActivity {
    pub fn words(self) -> &'static str {
        match self {
            LiveActivity::Preparing(words) => words,
            LiveActivity::Thinking => opencode_i18n::t!("ui.sessionTurn.status.thinking"),
            LiveActivity::WaitingUser(Waiting::Approval) => opencode_i18n::t!("session.timeline.status.waitingApproval"),
            LiveActivity::WaitingUser(Waiting::Answer) => opencode_i18n::t!("session.timeline.status.waitingAnswer"),
            LiveActivity::WaitingShell => opencode_i18n::t!("session.timeline.status.waitingShell"),
            LiveActivity::WaitingSubagents { count: 1 } => opencode_i18n::t!("rune.session.status.waitingSubagent"),
            LiveActivity::WaitingSubagents { count: 2.. } => opencode_i18n::t!("rune.session.status.waitingSubagents"),
            LiveActivity::Working | LiveActivity::WaitingScript | LiveActivity::WaitingSubagents { count: 0 } | LiveActivity::Retrying => {
                opencode_i18n::t!("session.timeline.status.working")
            }
        }
    }
}

impl SessionRunState {
    pub fn is_running(self) -> bool {
        matches!(self, SessionRunState::Running(_))
    }
    pub fn activity(self) -> Option<LiveActivity> {
        match self {
            SessionRunState::Running(activity) => Some(activity),
            _ => None,
        }
    }
    pub fn stopped(self) -> bool {
        matches!(self, SessionRunState::Stopping | SessionRunState::Interrupted)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnTailState {
    Live(LiveActivity),
    Completed,
    Interrupted,
}

impl TurnTailState {
    pub fn of(run: SessionRunState, busy: bool, message: &Message) -> TurnTailState {
        if busy {
            return TurnTailState::Live(run.activity().unwrap_or(LiveActivity::Working));
        }
        if aborted(message) || run.stopped() { TurnTailState::Interrupted } else { TurnTailState::Completed }
    }
    pub fn status(self) -> Option<LiveActivity> {
        match self {
            TurnTailState::Live(a) => Some(a),
            _ => None,
        }
    }
}

pub fn aborted(message: &Message) -> bool {
    matches!(message, Message::Assistant(a) if a.failure.as_ref().is_some_and(|f| crate::timeline::interrupted(&f.kind)))
}

pub fn open_retry<'a>(t: &'a Transcript, revert: Option<&str>) -> Option<&'a Retry> {
    let visible = &t.messages[..t.visible_len(revert)];
    visible.iter().rev().find_map(|m| match m {
        Message::Assistant(a) => Some(a),
        _ => None,
    }).filter(|a| a.completed.is_none()).and_then(|a| a.retry.as_ref())
}

pub fn derive<S: TimelineHost>(s: &S, session: &str) -> SessionRunState {
    if s.is_session_stopped(session) {
        return SessionRunState::Interrupted;
    }
    if s.is_session_live(session) || s.with_transcript(session, |t| s.timeline_busy(t)) == Some(true) {
        return SessionRunState::Running(activity(s, session));
    }
    let revert = s.session_revert(session);
    let stopped = s.with_transcript(session, |t| {
        let visible = &t.messages[..t.visible_len(revert)];
        visible.iter().rev().find(|m| !matches!(m, Message::Notice(_))).is_some_and(aborted)
    });
    if stopped == Some(true) { SessionRunState::Interrupted } else { SessionRunState::Idle }
}

fn activity<S: TimelineHost>(s: &S, session: &str) -> LiveActivity {
    if let Some(words) = s.working_label_for(session) {
        return LiveActivity::Preparing(words);
    }
    if let Some(w) = s.session_waiting(session) {
        return LiveActivity::WaitingUser(w);
    }
    let revert = s.session_revert(session);
    if s.with_transcript(session, |t| open_retry(t, revert).is_some()) == Some(true) {
        return LiveActivity::Retrying;
    }
    if crate::working::thinking(s, session) {
        return LiveActivity::Thinking;
    }
    let step = s.with_transcript(session, |t| {
        let visible = &t.messages[..t.visible_len(revert)];
        let Some(Message::Assistant(a)) = visible.iter().rev().find(|m| matches!(m, Message::Assistant(_))) else { return None };
        if a.parts.iter().any(is_waiting_shell) {
            return Some((Call::Shell, 0));
        }
        let last = a.parts.last().and_then(running)?;
        let subagents = a.parts.iter().filter(|p| matches!(running(p), Some(Call::Subagent))).count();
        Some((last, subagents))
    }).flatten();
    match step {
        Some((Call::Shell, _)) => return LiveActivity::WaitingShell,
        Some((Call::Script, _)) => return LiveActivity::WaitingScript,
        Some((Call::Subagent, count)) => return LiveActivity::WaitingSubagents { count },
        Some((Call::Other, _)) | None => {}
    }
    match s.subagents_awaited(session) {
        0 => LiveActivity::Working,
        count => LiveActivity::WaitingSubagents { count },
    }
}

enum Call {
    Shell,
    Script,
    Subagent,
    Other,
}

fn is_waiting_shell(p: &Part) -> bool {
    let Part::Tool { name, status, metadata, .. } = p else { return false };
    if !matches!(status, ToolStatus::Running | ToolStatus::Pending) {
        return false;
    }
    if crate::activity::rules::current_name(name) == "shell" {
        return true;
    }
    name == "execute"
        && *status == ToolStatus::Running
        && metadata["toolCalls"]
            .as_array()
            .is_some_and(|calls| {
                calls.iter().any(|item| {
                    crate::turns::codemode::normalized_tool_name(item)
                        .is_some_and(|(tool, st)| tool == "shell" && st == ToolStatus::Running)
                })
            })
}

fn running(p: &Part) -> Option<Call> {
    let Part::Tool { name, status: ToolStatus::Running | ToolStatus::Pending, input, metadata, .. } = p else { return None };
    Some(match crate::activity::rules::current_name(name) {
        "shell" => Call::Shell,
        "subagent" if input["background"].as_bool() == Some(true) => return None,
        "subagent" => Call::Subagent,
        "execute" if metadata["background"] == true => Call::Script,
        _ => Call::Other,
    })
}