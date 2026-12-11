
use rune::machine::{Attempt, Effects, Seq};

use crate::draft::SavedDraft;

#[derive(Clone, Debug, PartialEq)]
pub struct Rollback<D = SavedDraft> {
    pub revert: Option<String>,
    pub stopped: Vec<String>,
    pub draft: Option<D>,
    pub toast: Option<u64>,
}

impl<D> Default for Rollback<D> {
    fn default() -> Self {
        Self { revert: None, stopped: Vec::new(), draft: None, toast: None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Operation<D = SavedDraft> {
    Withdraw { message: String, draft: D },
    Rewind { message: String, prior: Option<String>, draft: D, restored: D, rollback: Rollback<D> },
    Redo { rollback: Rollback<D> },
    UndoRewind { prior: Option<String>, rollback: Rollback<D> },
}

impl<D> Operation<D> {
    fn echo(&self) -> Option<Option<String>> {
        match self {
            Operation::Withdraw { .. } => None,
            Operation::Rewind { message, .. } => Some(Some(message.clone())),
            Operation::Redo { .. } => Some(None),
            Operation::UndoRewind { prior, .. } => Some(prior.clone()),
        }
    }

    fn rollback(&self) -> Option<&Rollback<D>> {
        match self {
            Operation::Withdraw { .. } => None,
            Operation::Rewind { rollback, .. } | Operation::Redo { rollback } | Operation::UndoRewind { rollback, .. } => Some(rollback),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Doubt<D = SavedDraft> {
    Rewind { boundary: String, prior: Option<String>, draft: D, restored: D },
    Withdraw { message: String, draft: D },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State<D = SavedDraft> {
    #[default]
    Idle,
    Running { attempt: Attempt, operation: Operation<D>, due: f64, echoed: bool },
    Restored { attempt: Attempt, boundary: String, prior: Option<String>, draft: D },
    Doubtful { attempt: Attempt, doubt: Doubt<D>, due: f64 },
}

#[derive(Clone, Debug)]
pub struct SessionRevert<D = SavedDraft> {
    pub state: State<D>,
    echoes: Vec<Option<String>>,
    seq: Seq,
}

impl<D> Default for SessionRevert<D> {
    fn default() -> Self {
        Self { state: State::Idle, echoes: Vec::new(), seq: Seq::default() }
    }
}

pub enum Event<D = SavedDraft> {
    Requested { operation: Operation<D>, now: f64 },
    ToastUndo { attempt: Attempt, now: f64, rollback: Rollback<D> },
    Succeeded { attempt: Attempt },
    Failed { attempt: Attempt, why: String, now: f64 },
    Due { now: f64 },
    Reported(Option<String>),
    Read(Option<String>),
    Committed,
    Withdrawn { message: String },
}

#[derive(Debug, PartialEq)]
pub enum Effect<D = SavedDraft> {
    Run { attempt: Attempt, operation: Operation<D> },
    Undo { rollback: Option<Rollback<D>>, why: String },
    RestoreMessage { message: String, draft: D },
    RestoreDraft { draft: D },
    DismissToast,
    Land { attempt: Attempt, boundary: String, rolled_back: D, restored: D },
}

pub const TIMEOUT_SECS: f64 = 30.0;
pub const DOUBT_SECS: f64 = 60.0;

impl<D> SessionRevert<D> {
    pub fn running(&self) -> bool {
        matches!(self.state, State::Running { .. })
    }

    pub fn doubtful(&self) -> bool {
        matches!(self.state, State::Doubtful { .. })
    }

    pub fn next_attempt(&self) -> Attempt {
        let mut seq = self.seq;
        seq.next()
    }

    pub fn expected(&self) -> Option<&Option<String>> {
        self.echoes.last()
    }

    pub fn due(&self) -> Option<f64> {
        match self.state {
            State::Running { due, .. } | State::Doubtful { due, .. } => Some(due),
            _ => None,
        }
    }
}

impl<D: Clone> SessionRevert<D> {
    pub fn step(&mut self, event: Event<D>) -> Effects<Effect<D>> {
        match event {
            Event::Requested { operation, now } => {
                if self.running() {
                    return Effects::none();
                }
                self.start(operation, now)
            }
            Event::ToastUndo { attempt, now, rollback } => {
                let (prior, draft) = match &self.state {
                    State::Restored { attempt: a, prior, draft, .. } if *a == attempt => (prior.clone(), draft.clone()),
                    State::Running { attempt: a, operation: Operation::Rewind { prior, draft, .. }, .. } if *a == attempt => (prior.clone(), draft.clone()),
                    _ => return Effects::none(),
                };
                let mut effects = self.start(Operation::UndoRewind { prior, rollback }, now);
                effects.push(Effect::RestoreDraft { draft });
                effects
            }
            Event::Succeeded { attempt } => self.succeed(attempt),
            Event::Failed { attempt, why, now } => self.fail(attempt, why, now),
            Event::Due { now } => match &self.state {
                State::Running { attempt, due, .. } if now + 1e-9 >= *due => self.fail(*attempt, String::new(), now),
                State::Doubtful { due, .. } if now + 1e-9 >= *due => {
                    self.state = State::Idle;
                    Effects::none()
                }
                _ => Effects::none(),
            },
            Event::Reported(boundary) => {
                if let Some(effects) = self.landed_late(&boundary) {
                    return effects;
                }
                if let State::Running { operation, echoed, .. } = &mut self.state
                    && operation.echo().as_ref() == Some(&boundary)
                {
                    *echoed = true;
                }
                if let Some(at) = self.echoes.iter().position(|e| *e == boundary) {
                    self.echoes.drain(..=at);
                    return Effects::none();
                }
                self.restored_replaced()
            }
            Event::Read(boundary) => self.landed_late(&boundary).unwrap_or_default(),
            Event::Committed => {
                let keep = matches!(&self.state, State::Running { operation, .. } if !matches!(operation, Operation::Withdraw { .. }));
                let last = self.echoes.pop();
                self.echoes.clear();
                if keep && let Some(last) = last {
                    self.echoes.push(last);
                }
                if matches!(self.state, State::Doubtful { doubt: Doubt::Rewind { .. }, .. }) {
                    self.state = State::Idle;
                }
                self.restored_replaced()
            }
            Event::Withdrawn { message } => match &self.state {
                State::Doubtful { doubt: Doubt::Withdraw { message: m, draft }, .. } if *m == message => {
                    let draft = draft.clone();
                    self.state = State::Idle;
                    Effects::one(Effect::RestoreMessage { message, draft })
                }
                _ => Effects::none(),
            },
        }
    }

    fn landed_late(&mut self, boundary: &Option<String>) -> Option<Effects<Effect<D>>> {
        let State::Doubtful { attempt, doubt: Doubt::Rewind { boundary: b, prior, draft, restored }, .. } = &self.state else {
            return None;
        };
        if boundary.as_deref() != Some(b.as_str()) {
            return None;
        }
        let (attempt, boundary, rolled_back, restored) = (*attempt, b.clone(), draft.clone(), restored.clone());
        self.state = State::Restored { attempt, boundary: boundary.clone(), prior: prior.clone(), draft: rolled_back.clone() };
        Some(Effects::one(Effect::Land { attempt, boundary, rolled_back, restored }))
    }

    fn start(&mut self, operation: Operation<D>, now: f64) -> Effects<Effect<D>> {
        let attempt = self.seq.next();
        let restored = matches!(self.state, State::Restored { .. });
        if let Some(echo) = operation.echo() {
            self.echoes.push(echo);
        }
        let due = now + TIMEOUT_SECS;
        self.state = State::Running { attempt, operation: operation.clone(), due, echoed: false };
        let mut effects = Effects::one(Effect::Run { attempt, operation });
        if restored {
            effects.push(Effect::DismissToast);
        }
        effects
    }

    fn succeed(&mut self, attempt: Attempt) -> Effects<Effect<D>> {
        let State::Running { attempt: a, operation, .. } = &self.state else { return Effects::none() };
        if *a != attempt {
            return Effects::none();
        }
        match operation.clone() {
            Operation::Withdraw { message, draft } => {
                self.state = State::Idle;
                Effects::one(Effect::RestoreMessage { message, draft })
            }
            Operation::Rewind { message, prior, draft, .. } => {
                self.state = State::Restored { attempt, boundary: message, prior, draft };
                Effects::none()
            }
            Operation::Redo { .. } | Operation::UndoRewind { .. } => {
                self.state = State::Idle;
                Effects::none()
            }
        }
    }

    fn fail(&mut self, attempt: Attempt, why: String, now: f64) -> Effects<Effect<D>> {
        let State::Running { attempt: a, operation, echoed, .. } = &self.state else { return Effects::none() };
        if *a != attempt {
            return Effects::none();
        }
        if *echoed {
            return self.succeed(attempt);
        }
        let operation = operation.clone();
        if let Some(echo) = operation.echo()
            && let Some(at) = self.echoes.iter().rposition(|e| *e == echo)
        {
            self.echoes.remove(at);
        }
        let rollback = operation.rollback().cloned();
        let due = now + DOUBT_SECS;
        self.state = match operation {
            Operation::Rewind { message, prior, draft, restored, .. } => {
                State::Doubtful { attempt, doubt: Doubt::Rewind { boundary: message, prior, draft, restored }, due }
            }
            Operation::Withdraw { message, draft } => State::Doubtful { attempt, doubt: Doubt::Withdraw { message, draft }, due },
            Operation::Redo { .. } | Operation::UndoRewind { .. } => State::Idle,
        };
        Effects::one(Effect::Undo { rollback, why })
    }

    fn restored_replaced(&mut self) -> Effects<Effect<D>> {
        if matches!(self.state, State::Restored { .. }) {
            self.state = State::Idle;
            return Effects::one(Effect::DismissToast);
        }
        Effects::none()
    }
}