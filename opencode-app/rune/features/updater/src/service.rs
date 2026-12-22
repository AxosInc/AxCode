
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::Waker;
use rune::time::Instant;

use super::feed;
use super::machine::{self, Attempt, Effect, Event, Plan, State, View};
use super::platform::Platform;

pub type Ticket = u64;

pub type MakePlatform = Box<dyn FnOnce() -> Option<Arc<dyn Platform>> + Send>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub downloaded: u64,
    pub total: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub state: View,
    pub progress: Option<Progress>,
    pub version: String,
    pub channel: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Checked(View),
    Installed(Result<(), String>),
}

enum Job {
    Check(Attempt),
    Stage(Attempt),
    Install(Attempt),
    External(Attempt, String),
}

enum Message {
    Started(Arc<dyn Platform>, Event),
    Tick,
    Event(Event),
}

#[derive(Clone, Debug, Default)]
enum StageBackoff {
    #[default]
    Ready,
    Backoff {
        version: String,
        error: String,
        failures: u32,
        retry_at: Option<Instant>,
    },
}

impl StageBackoff {
    fn reset(&mut self) {
        *self = Self::Ready;
    }

    fn record_failure(&mut self, version: String, error: String, now: Instant) {
        let failures = match self {
            Self::Backoff { version: prev, failures, .. } if *prev == version => failures.saturating_add(1),
            _ => 1,
        };
        let retry_at = match failures {
            1 => Some(now + Duration::from_secs(60 * 60)),
            2 => Some(now + Duration::from_secs(4 * 60 * 60)),
            _ => None,
        };
        *self = Self::Backoff { version, error, failures, retry_at };
    }

    fn blocks(&self, version: &str, now: Instant) -> Option<&str> {
        match self {
            Self::Backoff { version: failed, error, retry_at, .. }
                if failed == version && retry_at.is_none_or(|at| now < at) =>
            {
                Some(error.as_str())
            }
            _ => None,
        }
    }
}

pub struct UpdaterService {
    state: State,
    snapshot: Snapshot,
    revision: u64,
    apply_error: Option<String>,
    platform: OnceCell<Arc<dyn Platform>>,
    jobs: Sender<Job>,
    messages: Receiver<Message>,
    progress: Arc<[AtomicU64; 2]>,
    wakers: Arc<Mutex<Vec<Waker>>>,
    next: Ticket,
    own: HashSet<Ticket>,
    answers: HashMap<Ticket, Answer>,
    stage_backoff: StageBackoff,
    quit: bool,
}

impl UpdaterService {
    pub fn start(make: MakePlatform, version: &str, channel: String, waker: Option<Waker>) -> Self {
        let state = machine::init();
        let (jobs, job_rx) = std::sync::mpsc::channel();
        let (msg_tx, messages) = std::sync::mpsc::channel();
        let progress = Arc::new([AtomicU64::new(0), AtomicU64::new(0)]);
        let wakers = Arc::new(Mutex::new(waker.into_iter().collect()));
        let worker = Worker { messages: msg_tx, wakers: wakers.clone(), progress: progress.clone(), last_wake: Mutex::new(Instant::now()) };
        std::thread::Builder::new().name("opencode-updater".into()).spawn(move || worker.run(make, job_rx)).ok();
        let snapshot = Snapshot { state: machine::view(&state), progress: None, version: version.to_owned(), channel };
        UpdaterService { state, snapshot, revision: 0, apply_error: None, platform: OnceCell::new(), jobs, messages, progress, wakers, next: 0, own: HashSet::new(), answers: HashMap::new(), stage_backoff: StageBackoff::Ready, quit: false }
    }

    pub fn add_waker(&self, waker: Waker) {
        if let Ok(mut w) = self.wakers.lock() {
            w.push(waker);
        }
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn take_apply_error(&mut self) -> Option<String> {
        self.apply_error.take()
    }

    pub fn check(&mut self) -> Ticket {
        self.stage_backoff.reset();
        let t = self.ticket();
        self.dispatch(Event::CheckRequested(t));
        t
    }

    pub fn install(&mut self) -> Ticket {
        self.stage_backoff.reset();
        let t = self.ticket();
        self.dispatch(Event::InstallRequested(t));
        t
    }

    pub fn take_answer(&mut self, t: Ticket) -> Option<Answer> {
        self.answers.remove(&t)
    }

    pub fn forget(&mut self, t: Ticket) {
        self.answers.remove(&t);
        self.dispatch(Event::WaiterCancelled(t));
    }

    pub fn quit_pending(&self) -> bool {
        self.quit
    }

    pub fn take_quit(&mut self) -> bool {
        std::mem::take(&mut self.quit)
    }

    pub fn relaunches(&self) -> bool {
        self.platform.get().is_some_and(|p| p.relaunches())
    }

    pub fn poll(&mut self) -> bool {
        let before = self.revision;
        loop {
            match self.messages.try_recv() {
                Ok(Message::Started(platform, event)) => {
                    self.snapshot.version = platform.version().to_owned();
                    self.platform.set(platform).ok();
                    self.revision += 1;
                    self.dispatch(event);
                }
                Ok(Message::Tick) => {
                    let t = self.ticket();
                    self.own.insert(t);
                    self.dispatch(Event::CheckRequested(t));
                }
                Ok(Message::Event(event)) => self.dispatch(event),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        let progress = matches!(self.snapshot.state, View::Downloading(_)).then(|| Progress { downloaded: self.progress[0].load(Ordering::Relaxed), total: self.progress[1].load(Ordering::Relaxed) });
        if progress != self.snapshot.progress {
            self.snapshot.progress = progress;
            self.revision += 1;
        }
        if self.platform.get().is_some_and(|p| p.auto_install()) && matches!(self.snapshot.state, View::Ready(_)) {
            let t = self.ticket();
            self.own.insert(t);
            self.dispatch(Event::InstallRequested(t));
        }
        self.revision != before || self.quit
    }

    pub fn quitting(&mut self) {
        if matches!(self.state, State::Ready { ref refresh, .. } if !matches!(refresh, Some(machine::Refresh::Staging { .. })))
            && let Some(platform) = self.platform.get().filter(|p| p.installs_on_quit()).cloned()
        {
            super::install_on_quit(platform);
        }
        self.dispatch(Event::Disposed);
    }

    fn ticket(&mut self) -> Ticket {
        self.next += 1;
        self.next
    }

    fn staging_version(&self, attempt: Attempt) -> Option<&str> {
        match &self.state {
            State::Downloading { attempt: a, version, .. } if *a == attempt => Some(version.as_str()),
            State::Ready { refresh: Some(machine::Refresh::Staging { attempt: a, next, .. }), .. } if *a == attempt => Some(next.as_str()),
            State::Installing { plan: Plan::Staging { attempt: a, next, .. }, .. } if *a == attempt => Some(next.as_str()),
            _ => None,
        }
    }

    fn scheduled_check_only(&self, attempt: Attempt) -> bool {
        let waiters = match &self.state {
            State::Checking { attempt: a, waiters, .. } if *a == attempt => waiters,
            State::Ready { refresh: Some(machine::Refresh::Checking { attempt: a, waiters }), .. } if *a == attempt => waiters,
            _ => return false,
        };
        !waiters.is_empty() && waiters.iter().all(|w| self.own.contains(w))
    }

    fn dispatch(&mut self, mut event: Event) {
        match &event {
            Event::ApplyFailed(why) => self.apply_error = Some(why.clone()),
            Event::StageSucceeded(_) => self.stage_backoff.reset(),
            Event::StageFailed(attempt, err) => {
                if let Some(version) = self.staging_version(*attempt).map(str::to_owned) {
                    self.stage_backoff.record_failure(version, err.clone(), Instant::now());
                }
            }
            Event::CheckSucceeded(attempt, Some(machine::Target::Restart(version)))
                if self.scheduled_check_only(*attempt) =>
            {
                if let Some(reason) = self.stage_backoff.blocks(version, Instant::now()).map(str::to_owned) {
                    event = Event::CheckFailed(*attempt, reason);
                }
            }
            _ => {}
        }
        let (next, effects) = machine::transition(&self.state, event);
        self.state = next;
        let view = machine::view(&self.state);
        if view != self.snapshot.state && !matches!(self.state, State::Disposed(_)) {
            eprintln!("updater: {:?} -> {view:?}", self.snapshot.state);
            if matches!(view, View::Downloading(_)) {
                self.progress[0].store(0, Ordering::Relaxed);
                self.progress[1].store(0, Ordering::Relaxed);
            }
            self.snapshot.state = view;
            self.revision += 1;
        }
        for effect in effects {
            self.run(effect);
        }
    }

    fn run(&mut self, effect: Effect) {
        match effect {
            Effect::Check(a) => self.send(Job::Check(a)),
            Effect::Stage(a) => self.send(Job::Stage(a)),
            Effect::Restart(a) => self.send(Job::Install(a)),
            Effect::External(a, url) => self.send(Job::External(a, url)),
            Effect::Cancel(_) => {}
            Effect::PersistSet(version) => opencode_platform::storage::write_json(super::engine::NAMESPACE, "ready", &serde_json::json!(version)),
            Effect::PersistClear => opencode_platform::storage::delete(super::engine::NAMESPACE, "ready"),
            Effect::ResolveChecks(tickets, view) => self.answer(tickets, |_| Answer::Checked(view.clone())),
            Effect::ResolveInstalls(tickets) => {
                self.answer(tickets, |_| Answer::Installed(Ok(())));
                if matches!(self.state, State::Installing { plan: Plan::Quitting, .. }) {
                    eprintln!("updater: handed off to the update; quitting");
                    self.quit = true;
                }
            }
            Effect::RejectInstalls(tickets, why) => {
                eprintln!("updater: install failed: {why}");
                self.answer(tickets, |_| Answer::Installed(Err(why.clone())));
            }
            Effect::Log(_, message) => eprintln!("updater: {message}"),
        }
    }

    fn answer(&mut self, tickets: Vec<Ticket>, answer: impl Fn(Ticket) -> Answer) {
        for t in tickets {
            if !self.own.remove(&t) {
                self.answers.insert(t, answer(t));
                self.revision += 1;
            }
        }
    }

    fn send(&self, job: Job) {
        self.jobs.send(job).ok();
    }
}

struct Worker {
    messages: Sender<Message>,
    wakers: Arc<Mutex<Vec<Waker>>>,
    progress: Arc<[AtomicU64; 2]>,
    last_wake: Mutex<Instant>,
}

impl Worker {
    fn run(self, make: MakePlatform, jobs: Receiver<Job>) {
        let started = Instant::now();
        let Some(platform) = make() else {
            eprintln!("updater: none in this build (found in {} µs, off the UI thread)", started.elapsed().as_micros());
            self.send(Message::Event(Event::Unavailable));
            return;
        };
        let persisted = opencode_platform::storage::read_json(super::engine::NAMESPACE, "ready").and_then(|v| v.as_str().map(str::to_owned)).filter(|v| !v.is_empty());
        let last_error = platform.take_last_error();
        eprintln!("updater: up in {} µs, off the UI thread", started.elapsed().as_micros());
        self.send(Message::Started(platform.clone(), Event::Started { current: platform.version().to_owned(), persisted, external: platform.external() }));
        if let Some(err) = last_error {
            self.send(Message::Event(Event::ApplyFailed(err)));
        }
        let mut next_check = Instant::now() + feed::initial_delay();
        loop {
            match jobs.recv_timeout(next_check.saturating_duration_since(Instant::now())) {
                Err(RecvTimeoutError::Timeout) => {
                    self.send(Message::Tick);
                    next_check = Instant::now() + feed::INTERVAL;
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Ok(Job::Check(a)) => {
                    let event = match platform.check() {
                        Ok(target) => Event::CheckSucceeded(a, target),
                        Err(e) => Event::CheckFailed(a, e),
                    };
                    self.send(Message::Event(event));
                }
                Ok(Job::Stage(a)) => {
                    let event = match platform.stage(&|done, total| self.downloaded(done, total)) {
                        Ok(()) => Event::StageSucceeded(a),
                        Err(e) => match platform.fallback_download_url() {
                            Some(url) => Event::StageFallback(a, url, e),
                            None => Event::StageFailed(a, e),
                        },
                    };
                    self.send(Message::Event(event));
                }
                Ok(Job::Install(a)) => {
                    let event = match platform.install() {
                        Ok(()) => Event::RestartSucceeded(a),
                        Err(e) => match platform.fallback_download_url() {
                            Some(url) => Event::RestartFallback(a, url, e),
                            None => Event::RestartFailed(a, e),
                        },
                    };
                    self.send(Message::Event(event));
                }
                Ok(Job::External(a, url)) => {
                    let event = match platform.external_install(&url) {
                        Ok(()) => Event::ExternalSucceeded(a),
                        Err(e) => Event::ExternalFailed(a, e),
                    };
                    self.send(Message::Event(event));
                }
            }
        }
    }

    fn downloaded(&self, done: u64, total: u64) {
        self.progress[0].store(done, Ordering::Relaxed);
        self.progress[1].store(total, Ordering::Relaxed);
        let Ok(mut last) = self.last_wake.lock() else { return };
        if last.elapsed() >= Duration::from_millis(100) || done == total {
            *last = Instant::now();
            self.wake();
        }
    }

    fn send(&self, message: Message) {
        self.messages.send(message).ok();
        self.wake();
    }

    fn wake(&self) {
        if let Ok(wakers) = self.wakers.lock() {
            wakers.iter().for_each(|w| w());
        }
    }
}