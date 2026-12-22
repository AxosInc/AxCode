
use opencode_kit::client::{Prompt, Write};
use rune::machine::Effects;

use super::send_reason::NO_RECEIPT;

pub const SLOW_SEND: f64 = 5.0;

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq, Hash)]
pub enum AfterCheck {
    Edit,
    Delete,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SlowSend {
    #[default]
    Unstamped,
    Waiting { since: f64 },
    Slow,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Operation {
    #[default]
    #[serde(alias = "MovingHome")]
    Send,
    SendFirst {
        #[serde(default)]
        after: Vec<String>,
    },
    Start(String),
    Worktree {
        project: String,
        from: String,
        branch: Option<String>,
    },
    Revert,
}

impl Operation {
    pub fn creates(&self) -> bool {
        matches!(self, Self::Start(_) | Self::Worktree { .. })
    }

    pub fn into_first(self) -> Self {
        match self {
            Self::Send => Self::SendFirst { after: Vec::new() },
            other => other,
        }
    }

    pub fn into_plain(self) -> Self {
        match self {
            Self::SendFirst { .. } => Self::Send,
            other => other,
        }
    }

    pub fn first_after(&self) -> Option<&[String]> {
        match self {
            Self::SendFirst { after, .. } => Some(after),
            _ => None,
        }
    }

    pub fn first_after_mut(&mut self) -> Option<&mut Vec<String>> {
        match self {
            Self::SendFirst { after, .. } => Some(after),
            _ => None,
        }
    }

    pub fn write(&self, session: String, prompt: Prompt) -> Write {
        match self {
            Self::Send | Self::SendFirst { .. } => Write::Send { session, prompt },
            Self::Start(directory) => Write::StartAs { session, directory: directory.clone(), prompt },
            Self::Worktree { project, from, branch } => {
                Write::StartInNewWorktree { session, project: project.clone(), from: from.clone(), branch: branch.clone(), prompt }
            }
            Self::Revert => Write::SendFromRevert { session, prompt },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Waiting { why: String },
    Sending { by: u64, then: Option<AfterCheck>, handoff: u32, slow: SlowSend },
    Unconfirmed { why: String, then: Option<AfterCheck> },
    Failed { why: String, restored: bool },
    Accepted,
    Preparing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Rejected,
    Unsent,
    Lost,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Arrived,
    Missing,
    NoSession,
    Unknown(&'static str),
}

pub enum Event {
    Send { by: u64, now: f64 },
    Tick { now: f64 },
    NotSent { why: &'static str, handoff: u32 },
    NotSaved { handoff: Option<u32> },
    WriteFailed { why: String, verdict: Verdict },
    Admitted,
    Checked(Found),
    Released { by: u64 },
    Reopened,
    Retry,
    Act(AfterCheck),
    Parked,
    Restored,
    Prepared,
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    Save,
    Check,
    Defer,
    Outbox,
    ShowFailed,
    Restore,
    Run(AfterCheck),
    Accepted { late: bool },
    Slow,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SendState {
    pub phase: Phase,
    pub journaled: bool,
    pub operation: Operation,
    pub handoffs: u32,
}

impl SendState {
    pub fn step(&mut self, event: Event) -> Effects<Effect> {
        step_fields(&mut self.phase, &mut self.operation, &mut self.handoffs, self.journaled, event)
    }
}

pub fn step(s: &mut SendState, event: Event) -> Effects<Effect> {
    s.step(event)
}

pub fn step_fields(phase: &mut Phase, operation: &mut Operation, handoffs: &mut u32, journaled: bool, event: Event) -> Effects<Effect> {
    match (&mut *phase, event) {
        (Phase::Accepted, _) => Effects::none(),
        (Phase::Preparing, Event::Prepared) => {
            *phase = Phase::Waiting { why: String::new() };
            Effects::one(Effect::Save)
        }
        (Phase::Preparing, _) => Effects::none(),
        (_, Event::Admitted) => {
            let late = matches!(&*phase, Phase::Sending { then: Some(_), .. } | Phase::Unconfirmed { then: Some(_), .. });
            *phase = Phase::Accepted;
            Effects::two(Effect::Save, Effect::Accepted { late })
        }
        (Phase::Waiting { .. }, Event::Send { by, now }) => {
            *handoffs += 1;
            *phase = Phase::Sending { by, then: None, handoff: *handoffs, slow: SlowSend::Waiting { since: now } };
            Effects::none()
        }
        (Phase::Sending { slow, .. }, Event::Tick { now }) => match *slow {
            SlowSend::Unstamped => {
                *slow = SlowSend::Waiting { since: now };
                Effects::none()
            }
            SlowSend::Waiting { since } if now + 1e-9 >= since + SLOW_SEND => {
                *slow = SlowSend::Slow;
                Effects::one(Effect::Slow)
            }
            SlowSend::Waiting { .. } | SlowSend::Slow => Effects::none(),
        },
        (Phase::Sending { then, handoff, .. }, Event::NotSent { why, handoff: h }) if *handoff == h => {
            let then = then.take();
            *phase = Phase::Waiting { why: why.into() };
            then.map_or(Effects::none(), |action| Effects::one(Effect::Run(action)))
        }
        (Phase::Sending { then, handoff, .. }, Event::NotSaved { handoff: Some(h) }) if *handoff == h => {
            let then = then.take();
            reject(phase, journaled, "Couldn't save message".into(), then)
        }
        (Phase::Waiting { .. }, Event::NotSaved { handoff: None }) => reject(phase, journaled, "Couldn't save message".into(), None),
        (Phase::Sending { then, .. }, Event::WriteFailed { why, verdict }) => {
            let then = then.take();
            failed(phase, journaled, why, verdict, then)
        }
        (Phase::Sending { by, then, .. }, Event::Released { by: gone }) if *by == gone => {
            *phase = Phase::Unconfirmed { why: String::new(), then: then.take() };
            Effects::two(Effect::Save, Effect::Check)
        }
        (Phase::Sending { then, .. }, Event::Reopened) => {
            *phase = Phase::Unconfirmed { why: String::new(), then: then.take() };
            Effects::none()
        }
        (Phase::Unconfirmed { then, .. }, Event::Checked(found)) => {
            let then = then.take();
            checked(phase, operation, journaled, found, then)
        }
        (Phase::Failed { .. }, Event::Retry) => {
            *phase = Phase::Waiting { why: String::new() };
            Effects::one(Effect::Save)
        }
        (Phase::Waiting { .. } | Phase::Failed { .. }, Event::Act(action)) => Effects::one(Effect::Run(action)),
        (Phase::Sending { then, .. }, Event::Act(action)) => {
            *then = Some(action);
            Effects::one(Effect::Save)
        }
        (Phase::Unconfirmed { then, .. }, Event::Act(action)) => {
            *then = Some(action);
            Effects::two(Effect::Save, Effect::Check)
        }
        (Phase::Waiting { .. } | Phase::Failed { .. }, Event::Parked) => {
            *phase = Phase::Failed { why: "Ready to edit".into(), restored: false };
            Effects::one(Effect::Save)
        }
        (Phase::Failed { restored, .. }, Event::Restored) if journaled => {
            *restored = true;
            Effects::none()
        }
        _ => Effects::none(),
    }
}

fn failed(phase: &mut Phase, journaled: bool, why: String, verdict: Verdict, then: Option<AfterCheck>) -> Effects<Effect> {
    if verdict == Verdict::Rejected || (!journaled && verdict == Verdict::Unsent) {
        return reject(phase, journaled, why, then);
    }
    if !journaled {
        *phase = Phase::Unconfirmed { why, then };
        return Effects::one(Effect::Check);
    }
    let mut effects = Effects::one(Effect::Outbox);
    match (verdict, then) {
        (Verdict::Unsent, Some(action)) => {
            *phase = Phase::Waiting { why };
            effects.push(Effect::Run(action));
        }
        (Verdict::Unsent, None) => *phase = Phase::Waiting { why },
        (_, then) => *phase = Phase::Unconfirmed { why, then },
    }
    effects.push(Effect::Defer);
    effects.push(Effect::Save);
    effects
}

fn reject(phase: &mut Phase, journaled: bool, why: String, then: Option<AfterCheck>) -> Effects<Effect> {
    *phase = Phase::Failed { why, restored: false };
    if !journaled {
        return Effects::one(Effect::ShowFailed);
    }
    Effects::Many(vec![Effect::ShowFailed, then.map_or(Effect::Restore, Effect::Run), Effect::Save])
}

fn checked(phase: &mut Phase, operation: &mut Operation, journaled: bool, found: Found, then: Option<AfterCheck>) -> Effects<Effect> {
    match found {
        Found::Arrived => {
            *phase = Phase::Accepted;
            Effects::two(Effect::Save, Effect::Accepted { late: then.is_some() })
        }
        Found::Missing if !journaled => reject(phase, journaled, String::new(), then),
        Found::Missing if matches!(operation, Operation::Revert) => {
            *operation = Operation::Send;
            reject(phase, journaled, "Check the rewind before resending".into(), then)
        }
        Found::Missing => {
            if operation.creates() {
                *operation = Operation::Send;
            }
            waiting(phase, then)
        }
        Found::NoSession if matches!(operation, Operation::Start(_)) => waiting(phase, then),
        Found::NoSession if journaled => {
            let why = if operation.creates() { "Couldn't confirm the new worktree" } else { "Session not found" };
            reject(phase, journaled, why.into(), then)
        }
        Found::NoSession => {
            *phase = Phase::Unconfirmed { why: String::new(), then };
            Effects::none()
        }
        Found::Unknown(why) => {
            let why = match &*phase {
                Phase::Unconfirmed { why: was, .. } | Phase::Waiting { why: was } if why == NO_RECEIPT && !was.is_empty() => was.clone(),
                _ => why.to_owned(),
            };
            let changed = !matches!(&*phase, Phase::Unconfirmed { why: was, .. } if *was == why);
            *phase = Phase::Unconfirmed { why: if journaled { why } else { String::new() }, then };
            if changed && journaled { Effects::one(Effect::Save) } else { Effects::none() }
        }
    }
}

fn waiting(phase: &mut Phase, then: Option<AfterCheck>) -> Effects<Effect> {
    *phase = Phase::Waiting { why: String::new() };
    match then {
        Some(action) => Effects::two(Effect::Save, Effect::Run(action)),
        None => Effects::one(Effect::Save),
    }
}