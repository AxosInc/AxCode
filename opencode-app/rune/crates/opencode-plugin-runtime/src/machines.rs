
use std::rc::Rc;

use rune_psychoscript::Script;

use crate::hot::Prepared;


pub enum Life {
    Discovered,
    Refused(String),
    AwaitingTrust,
    Disabled,
    Dormant,
    Loading,
    Running(Script),
    Reloading(Script),
    Errored { error: String, script: Script },
}

pub enum LifeEvent {
    Refuse(String),
    NeedTrust,
    Disable,
    Doze,
    Sleep,
    Load,
    Started(Script),
    StartFailed(Script, String),
    Reload,
    Reloaded(Result<(), String>),
}

pub enum LifeEffect {
    Start,
    Stop(Script),
    Report(String),
}

impl Life {
    pub fn step(self, event: LifeEvent) -> (Life, Vec<LifeEffect>) {
        use Life as L;
        use LifeEffect as F;
        use LifeEvent as E;
        match (self, event) {
            (L::Discovered, E::Refuse(why)) => (L::Refused(why), vec![]),
            (L::Discovered | L::Disabled, E::NeedTrust) => (L::AwaitingTrust, vec![]),
            (L::Running(s) | L::Reloading(s) | L::Errored { script: s, .. }, E::NeedTrust) => (L::AwaitingTrust, vec![F::Stop(s)]),
            (L::Discovered | L::AwaitingTrust | L::Dormant, E::Disable) => (L::Disabled, vec![]),
            (L::Discovered, E::Doze) => (L::Dormant, vec![]),
            (L::Running(s), E::Sleep) => (L::Discovered, vec![F::Stop(s)]),
            (L::Running(s) | L::Reloading(s) | L::Errored { script: s, .. }, E::Disable) => (L::Disabled, vec![F::Stop(s)]),
            (L::Discovered | L::AwaitingTrust | L::Disabled | L::Dormant, E::Load) => (L::Loading, vec![F::Start]),
            (L::Errored { script, .. }, E::Load | E::Reload) => (L::Loading, vec![F::Stop(script), F::Start]),
            (L::Loading, E::Started(s)) => (L::Running(s), vec![]),
            (L::Loading, E::StartFailed(script, error)) => (L::Errored { error: error.clone(), script }, vec![F::Report(error)]),
            (L::Running(s), E::Reload) => (L::Reloading(s), vec![]),
            (L::Reloading(s), E::Reloaded(Ok(()))) => (L::Running(s), vec![]),
            (L::Reloading(s), E::Reloaded(Err(e))) => (L::Running(s), vec![F::Report(e)]),
            (state, _) => (state, vec![]),
        }
    }

    pub fn script(&self) -> Option<&Script> {
        match self {
            Life::Running(s) | Life::Reloading(s) | Life::Errored { script: s, .. } => Some(s),
            _ => None,
        }
    }

    pub fn running(&self) -> bool {
        matches!(self, Life::Running(_) | Life::Reloading(_))
    }

    pub fn listed(&self) -> bool {
        self.running() || matches!(self, Life::Dormant)
    }

    pub fn label(&self) -> &str {
        match self {
            Life::Discovered => "Found",
            Life::Refused(_) => "Not loaded",
            Life::AwaitingTrust => "Waiting for your OK",
            Life::Disabled => "Off",
            Life::Dormant => "On",
            Life::Loading => "Loading",
            Life::Running(_) => "On",
            Life::Reloading(_) => "Reloading",
            Life::Errored { .. } => "Failed",
        }
    }

    pub fn why(&self) -> Option<&str> {
        match self {
            Life::Refused(why) | Life::Errored { error: why, .. } => Some(why),
            _ => None,
        }
    }
}


#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trust {
    NotNeeded,
    Unknown { hash: String },
    Deferred { hash: String },
    Granting { hash: String },
    Granted { hash: String },
    GrantedThisRun { hash: String },
}

pub enum TrustEvent {
    Accept,
    Later,
    Ask,
    Saved(Result<(), String>),
    Revoke,
    FilesChanged(String),
}

pub enum TrustEffect {
    Save(String),
    Forget,
    Load,
    Report(String),
}

impl Trust {
    pub fn at_launch(needs_trust: bool, hash: &str, saved: Option<&String>) -> Trust {
        match (needs_trust, saved) {
            (false, _) => Trust::NotNeeded,
            (true, Some(s)) if s == hash => Trust::Granted { hash: hash.to_owned() },
            (true, _) => Trust::Unknown { hash: hash.to_owned() },
        }
    }

    pub fn step(self, event: TrustEvent) -> (Trust, Vec<TrustEffect>) {
        use Trust as T;
        use TrustEffect as F;
        use TrustEvent as E;
        match (self, event) {
            (T::Unknown { hash } | T::Deferred { hash }, E::Accept) => (T::Granting { hash: hash.clone() }, vec![F::Save(hash)]),
            (T::Granting { hash }, E::Saved(Ok(()))) => (T::Granted { hash }, vec![F::Load]),
            (T::Granting { hash }, E::Saved(Err(e))) => (
                T::GrantedThisRun { hash },
                vec![
                    F::Load,
                    F::Report(format!("Couldn't save that you enabled this plugin ({e}); it runs now and asks again next launch")),
                ],
            ),
            (T::Unknown { hash }, E::Later) => (T::Deferred { hash }, vec![]),
            (T::Deferred { hash }, E::Ask) => (T::Unknown { hash }, vec![]),
            (T::Granting { hash } | T::Granted { hash } | T::GrantedThisRun { hash }, E::Revoke) => (T::Unknown { hash }, vec![F::Forget]),
            (T::NotNeeded, E::FilesChanged(_)) => (T::NotNeeded, vec![]),
            (T::Granted { hash: old }, E::FilesChanged(hash)) if old == hash => (T::Granted { hash }, vec![]),
            (T::GrantedThisRun { hash: old }, E::FilesChanged(hash)) if old == hash => (T::GrantedThisRun { hash }, vec![]),
            (_, E::FilesChanged(hash)) => (T::Unknown { hash }, vec![]),
            (state, _) => (state, vec![]),
        }
    }

    pub fn allows(&self) -> bool {
        matches!(self, Trust::NotNeeded | Trust::Granted { .. } | Trust::GrantedThisRun { .. })
    }
}


pub enum Hot {
    Idle,
    Compiling,
    Failed(String),
}

pub enum HotEvent {
    Changed,
    Compiled(Result<Box<Prepared>, String>),
}

pub enum HotEffect {
    Prewarm,
    Swap(Box<Prepared>),
    Report(String),
}

impl Hot {
    pub fn step(self, event: HotEvent) -> (Hot, Vec<HotEffect>) {
        match (self, event) {
            (_, HotEvent::Changed) => (Hot::Compiling, vec![HotEffect::Prewarm]),
            (_, HotEvent::Compiled(Ok(p))) => (Hot::Idle, vec![HotEffect::Swap(p)]),
            (_, HotEvent::Compiled(Err(e))) => (Hot::Failed(e.clone()), vec![HotEffect::Report(e)]),
        }
    }
}


#[derive(Clone)]
pub struct Body {
    pub text: Rc<str>,
    pub items: Option<Rc<Items>>,
    pub generation: i64,
}

#[derive(Debug)]
pub struct Items {
    pub list: Vec<Item>,
    pub rest: serde_json::Value,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub id: String,
    pub kind: String,
    pub created: Option<f64>,
    pub text: String,
}

pub struct Fetched {
    pub text: String,
    pub items: Option<Items>,
}

#[derive(Default)]
pub enum Ticket {
    #[default]
    Empty,
    Loading { version: u64, attempt: u64, last: Option<Body> },
    Ready { version: u64, body: Body },
    Failed { version: u64, error: String, last: Option<Body> },
}

pub enum TicketEvent {
    Ask { version: u64, attempt: u64 },
    Land { attempt: u64, generation: i64, answer: Result<Fetched, String> },
}

pub enum TicketEffect {
    Fetch(u64),
}

impl Ticket {
    pub fn step(self, event: TicketEvent) -> (Ticket, Vec<TicketEffect>) {
        use Ticket as T;
        match (self, event) {
            (T::Loading { version, attempt, last }, TicketEvent::Ask { version: v, .. }) if v == version => {
                (T::Loading { version, attempt, last }, vec![])
            }
            (T::Ready { version, body }, TicketEvent::Ask { version: v, .. }) if v == version => (T::Ready { version, body }, vec![]),
            (T::Failed { version, error, last }, TicketEvent::Ask { version: v, .. }) if v == version => {
                (T::Failed { version, error, last }, vec![])
            }
            (state, TicketEvent::Ask { version: v, attempt }) => {
                (T::Loading { version: v, attempt, last: state.body().cloned() }, vec![TicketEffect::Fetch(attempt)])
            }
            (T::Loading { version, attempt, last }, TicketEvent::Land { attempt: a, generation, answer }) if a == attempt => {
                let generation = generation.max(last.as_ref().map_or(0, |b| b.generation) + 1);
                match answer {
                    Ok(f) => (
                        T::Ready {
                            version,
                            body: Body { text: f.text.into(), items: f.items.map(Rc::new), generation },
                        },
                        vec![],
                    ),
                    Err(error) => (
                        T::Failed {
                            version,
                            error,
                            last: last
                                .map(|b| Body { generation, ..b })
                                .or(Some(Body { text: "".into(), items: None, generation })),
                        },
                        vec![],
                    ),
                }
            }
            (state, TicketEvent::Land { .. }) => (state, vec![]),
        }
    }

    pub fn body(&self) -> Option<&Body> {
        match self {
            Ticket::Empty => None,
            Ticket::Loading { last, .. } | Ticket::Failed { last, .. } => last.as_ref(),
            Ticket::Ready { body, .. } => Some(body),
        }
    }

    pub fn generation(&self) -> (i64, bool) {
        (self.body().map_or(0, |b| b.generation), matches!(self, Ticket::Loading { .. }))
    }
}


pub const PROJECT_REQUEST_TTL_MS: u64 = 30_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum ProjectRequest {
    #[default]
    Idle,
    Waiting { attempt: rune::machine::Attempt, server: String, title: String, due: f64 },
}

pub enum ProjectRequestEvent {
    Request { server: String, title: String, listed: bool, now: f64 },
    Listed { server: String },
    Expire { attempt: rune::machine::Attempt },
}

#[derive(Debug, PartialEq)]
pub enum ProjectRequestEffect {
    OpenPicker { server: String, title: String },
    ScheduleExpire(f64),
}

impl ProjectRequest {
    fn attempt(&self, last: rune::machine::Attempt) -> rune::machine::Attempt {
        match self {
            ProjectRequest::Idle => last,
            ProjectRequest::Waiting { attempt, .. } => *attempt,
        }
    }

    pub fn waiting(&self) -> Option<&str> {
        match self {
            ProjectRequest::Waiting { server, .. } => Some(server),
            ProjectRequest::Idle => None,
        }
    }
}

pub fn step_project_request(state: &mut ProjectRequest, last: &mut rune::machine::Attempt, event: ProjectRequestEvent) -> Vec<ProjectRequestEffect> {
    match event {
        ProjectRequestEvent::Request { server, title, listed: true, .. } => {
            *last = state.attempt(*last);
            *state = ProjectRequest::Idle;
            vec![ProjectRequestEffect::OpenPicker { server, title }]
        }
        ProjectRequestEvent::Request { server, title, listed: false, now } => {
            let attempt = rune::machine::Attempt(state.attempt(*last).0 + 1);
            *last = attempt;
            let due = now + PROJECT_REQUEST_TTL_MS as f64 / 1000.0;
            *state = ProjectRequest::Waiting { attempt, server, title, due };
            vec![ProjectRequestEffect::ScheduleExpire(due)]
        }
        ProjectRequestEvent::Listed { server } => match std::mem::take(state) {
            ProjectRequest::Waiting { attempt, server: waiting, title, .. } if waiting == server => {
                *last = attempt;
                vec![ProjectRequestEffect::OpenPicker { server, title }]
            }
            other => {
                *state = other;
                Vec::new()
            }
        },
        ProjectRequestEvent::Expire { attempt } => {
            if matches!(state, ProjectRequest::Waiting { attempt: a, .. } if *a == attempt) {
                *last = attempt;
                *state = ProjectRequest::Idle;
            }
            Vec::new()
        }
    }
}