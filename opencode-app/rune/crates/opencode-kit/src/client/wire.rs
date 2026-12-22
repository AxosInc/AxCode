
use serde_json::Value;

use super::Prompt;
use crate::model::{self, Delivery, Message, ModelRef, Pending, SessionInfo};
use crate::wire_error::WireError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlagsOutcome {
    Loaded { canonical: Option<String>, flags: std::collections::BTreeMap<String, bool> },
    Unsupported,
    Failed,
}

#[derive(Clone)]
pub enum Incoming {
    Sessions(Vec<SessionInfo>),
    Info(SessionInfo),
    LookupMissing(String),
    Inbox { session: String, items: Vec<Value> },
    Worktrees { project: String, directories: Vec<String>, managed: Vec<String> },
    Branches { directory: String, search: String, result: Result<Vec<String>, WireError> },
    InterruptAcknowledged { session: String, interrupted: bool },
    WorktreeCreated { project: String },
    RequestReplied(String),
    PromptAccepted { session: String, id: String },
    Children { parent: String, sessions: Vec<SessionInfo> },
    Messages { session: String, messages: Vec<Message> },
    Event { ty: String, data: Value },
    Status(String),
    StreamDown(WireError),
    Unanswered(WireError),
    Failed(WireError),
    SendFailed { session: String, id: String, error: WireError },
    SessionWrite { data: Value, error: Option<WireError> },
    Pending {
        session: String,
        directory: Option<String>,
        epoch: u64,
        permissions: Result<Vec<Pending>, WireError>,
        forms: Result<Vec<Pending>, WireError>,
    },
    Created(SessionInfo),
    Reconnected,
    Opened,
    Active(Vec<String>),
    ActiveFailed(WireError),
    Projects(Vec<model::Project>),
    DefaultDirectory(String),
    Flags { directory: Option<String>, req: u64, outcome: FlagsOutcome },
    ProjectOpened { location: model::LocationInfo, projects: Vec<model::Project>, session: Option<SessionInfo> },
    Settled { ticket: Ticket, result: Result<Option<SessionInfo>, WireError> },
    #[cfg(not(target_arch = "wasm32"))]
    PromptGate { session: String, directory: String, release: std::sync::mpsc::Sender<()> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ticket {
    pub kind: TicketKind,
    pub session: String,
    pub attempt: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TicketKind {
    Stop,
    Revert,
    Fork,
    Inbox,
    View,
    TakeBack,
}

pub enum Request {
    Session(String),
    Sessions,
    Projects,
    DefaultDirectory,
    Flags { directory: Option<String>, req: u64 },
    Info(String),
    Lookup(String),
    Pending { session: String, directory: Option<String>, epoch: u64 },
    Inbox(String),
    Active,
    Worktrees { project: String, root: String },
    Branches { directory: String, search: String },
    Children(String),
}

pub enum Write {
    Prompt { session: String, text: String },
    Permission { session: String, request: String, decision: String },
    Form { session: String, form: String, answer: Value, directory: Option<String> },
    CancelForm { session: String, form: String, directory: Option<String> },
    Interrupt(String),
    Create { directory: String, text: String },
    Send { session: String, prompt: Prompt },

    Start { directory: String, prompt: Prompt },
    StartAs { session: String, directory: String, prompt: Prompt },
    Cancel { session: String, item: String },
    Deliver { session: String, item: String, delivery: Delivery },
    Shell { session: String, id: Option<String>, command: String },
    Rename { session: String, title: String },
    Delete(String),
    Archive(String),
    Unarchive(String),
    View { session: String, idle: i64 },
    Metadata { session: String, metadata: Value },
    Background { session: String, quiet: bool },
    Compact { session: String, id: String, model: Option<ModelRef> },
    Reload,
    OpenProject { directory: String, start_session: bool },
    RevertStage { session: String, message: String, settle: bool },
    RevertClear(String),
    RevertCommit(String),
    TakeBack { session: String, message: String },
    SendFromRevert { session: String, prompt: Prompt },
    Fork { session: String, before: Option<String> },
    Tracked { ticket: Ticket, write: Box<Write> },
    #[cfg(not(target_arch = "wasm32"))]
    Gated { gate: std::sync::mpsc::Receiver<bool>, write: Box<Write> },
    StartInNewWorktree { session: String, project: String, from: String, branch: Option<String>, prompt: Prompt },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum WriteLane {
    Session(Option<String>),
    Control(String),
}

impl Write {
    pub(super) fn lane(&self) -> WriteLane {
        match self {
            Self::Interrupt(session)
            | Self::Background { session, .. }
            | Self::Permission { session, .. }
            | Self::Form { session, .. }
            | Self::CancelForm { session, .. } => WriteLane::Control(session.clone()),
            Self::Tracked { write, .. } => write.lane(),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Gated { write, .. } => write.lane(),
            _ => WriteLane::Session(self.session().map(str::to_owned)),
        }
    }

    fn session(&self) -> Option<&str> {
        match self {
            Self::Prompt { session, .. } | Self::Permission { session, .. }
            | Self::Form { session, .. } | Self::CancelForm { session, .. }
            | Self::Send { session, .. }
            | Self::StartAs { session, .. } | Self::Cancel { session, .. }
            | Self::Deliver { session, .. } | Self::Shell { session, .. }
            | Self::Rename { session, .. } | Self::View { session, .. }
            | Self::Metadata { session, .. } | Self::Background { session, .. }
            | Self::Compact { session, .. }
            | Self::RevertStage { session, .. } | Self::SendFromRevert { session, .. }
            | Self::TakeBack { session, .. }
            | Self::Fork { session, .. } | Self::StartInNewWorktree { session, .. }
            | Self::Interrupt(session) | Self::Delete(session) | Self::Archive(session)
            | Self::Unarchive(session) | Self::RevertClear(session)
            | Self::RevertCommit(session) => Some(session),
            Self::Tracked { write, .. } => write.session(),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Gated { write, .. } => write.session(),
            Self::Create { .. } | Self::Start { .. } | Self::Reload | Self::OpenProject { .. } => None,
        }
    }
}