
#![forbid(unsafe_code)]

mod machine;
mod view;
mod watch;

use std::cell::{Cell, OnceCell};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};

pub use hex_client::{Fix, Heard, Presence, Problem};
use hex_client::Cmd;
use rune::machine::{Attempt, Seq};
use rune::{Key, KeyEvent, TextEdit, Tx, Waker};

use machine::{Effect, Event, Phase, Rec, step};
pub use view::{status, toolbar};
use watch::Backend;

const SOURCE: &str = "OpenCode";
pub(crate) const HOLD: f64 = 0.3;
pub(crate) const PREPARING_AFTER: f64 = 0.25;

const FAKE_TRANSCRIBE: f64 = 0.6;
pub(crate) const FINISH_LIMIT: f64 = 30.0;
const FAKE_SLOW_START: f64 = 1.2;
pub const FAKE_WORDS: &str = "keep the retry budget as it is and add a test for the reconnect";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SubmitKind {
    #[default]
    Default,
    Alternate,
    QueueFirst,
    InPlace,
}

pub trait DictationHost: opencode_kernel::AppEnv {
    fn dictation(&self) -> &Dictation;
    fn dictation_mut(&mut self) -> &mut Dictation;
    fn composer_mut(&mut self) -> &mut TextEdit;
    fn is_dictate_bind(&self, ev: &KeyEvent, tx: &Tx) -> bool;
    fn dictate_keycaps(&self) -> Vec<String> {
        Vec::new()
    }
    fn hex_support_dir(&self) -> Option<PathBuf>;
    fn dictation_waker(&self) -> Option<Waker>;
    fn submit_prompt(&mut self, kind: SubmitKind, tx: &mut Tx);
}

pub(crate) fn resolve_backend(host: &dyn DictationHost) -> &Backend {
    host.dictation().backend.get_or_init(|| watch::detect(host))
}

fn ensure_backend(host: &mut dyn DictationHost) {
    if host.dictation().backend.get().is_none() {
        let backend = watch::detect(&*host);
        drop(host.dictation().backend.set(backend));
    }
    if matches!(host.dictation().backend.get(), Some(Backend::Fake)) && host.dictation().presence.is_none() {
        host.dictation_mut().presence = Some(Presence::Running);
    }
}

pub struct Dictation {
    pub(crate) backend: OnceCell<Backend>,
    pub(crate) presence: Option<Presence>,
    pub(crate) watching: Cell<bool>,
    pub(crate) phase: Phase,
    heard: Arc<Mutex<Vec<(Attempt, Heard)>>>,
    pub(crate) seq: Seq,
    pub(crate) prepare: f64,
    stall: bool,
}

impl Default for Dictation {
    fn default() -> Self {
        let stall = std::env::var_os("SEER_FAKE_STALL").is_some();
        Dictation {
            backend: OnceCell::new(),
            presence: None,
            watching: Cell::new(false),
            phase: Phase::Idle,
            heard: Arc::default(),
            seq: Seq::default(),
            prepare: 0.0,
            stall,
        }
    }
}

impl Dictation {
    fn with(backend: Backend) -> Dictation {
        let presence = matches!(backend, Backend::Fake).then_some(Presence::Running);
        let stall = std::env::var_os("SEER_FAKE_STALL").is_some();
        Dictation {
            backend: OnceCell::from(backend),
            presence,
            watching: Cell::new(false),
            phase: Phase::Idle,
            heard: Arc::default(),
            seq: Seq::default(),
            prepare: 0.0,
            stall,
        }
    }

    pub fn fake() -> Dictation {
        Self::with(Backend::Fake)
    }

    fn rec(&self) -> Option<&Rec> {
        match &self.phase {
            Phase::Starting { rec, .. } | Phase::Listening { rec, .. } | Phase::Finishing { rec, .. } => Some(rec),
            Phase::Idle | Phase::Failed(_) => None,
        }
    }

    pub fn recording(&self) -> bool {
        matches!(self.phase, Phase::Starting { .. } | Phase::Listening { .. })
    }

    pub fn active(&self) -> bool {
        self.rec().is_some()
    }

    pub fn error(&self) -> Option<&str> {
        match &self.phase {
            Phase::Failed(p) => Some(&p.says),
            _ => None,
        }
    }

    pub(crate) fn shows_mic(&self, backend: &Backend) -> bool {
        hex_client::MIC_WITHOUT_HEX
            || self.active()
            || matches!(backend, Backend::Fake)
            || self.presence.is_some_and(|p| p != Presence::Missing)
    }

    pub fn slow_fake(&mut self) {
        self.prepare = FAKE_SLOW_START;
    }

    pub fn set_fake_prepare(&mut self, secs: f64) {
        self.prepare = secs;
    }

    pub fn set_fake_stall(&mut self, stall: bool) {
        self.stall = stall;
    }

    pub fn push_fake_heard(&mut self, items: impl IntoIterator<Item = Heard>) {
        let attempt = self.seq.current();
        self.heard.lock().unwrap_or_else(|e| e.into_inner()).extend(items.into_iter().map(|h| (attempt, h)));
    }

    pub fn fail(&mut self, why: Problem) {
        if let (_, Some(Effect::Cancel(cmd))) = step(self, Event::Fail(why)) {
            let _ = cmd.send(Cmd::Cancel).ok();
        }
    }
}

pub fn start(host: &mut dyn DictationHost) {
    if host.dictation().active() {
        return;
    }
    let now = host.clock();
    run(host, Event::Toggle { now, held: false }, None);
}

pub fn stop(host: &mut dyn DictationHost) {
    if host.dictation().recording() {
        let now = host.clock();
        run(host, Event::Toggle { now, held: false }, None);
    }
}

pub fn cancel(host: &mut dyn DictationHost) {
    run(host, Event::Escape, None);
}

pub fn toggle(host: &mut dyn DictationHost, tx: &mut Tx) {
    tx.instant();
    let now = tx.clock();
    run(host, Event::Toggle { now, held: false }, Some(tx));
}

pub fn dismiss_error(host: &mut dyn DictationHost) -> bool {
    if !matches!(host.dictation().phase, Phase::Failed(_)) {
        return false;
    }
    step(host.dictation_mut(), Event::DismissError).0
}

pub fn apply_fix(host: &mut dyn DictationHost, fix: Fix, tx: &mut Tx) {
    tx.instant();
    let support = match resolve_backend(&*host) {
        Backend::Hex { support, .. } => support.clone(),
        Backend::Fake => return,
    };
    match fix {
        Fix::Install => {
            harness_log::open_url(tx, hex_client::DOWNLOAD);
        }
        Fix::OpenHex => {
            if let Err(why) = hex_client::launch(&support, true) {
                host.dictation_mut().fail(Problem { says: why, fix: None });
            }
        }
        Fix::MicSettings => hex_client::open_mic_settings(),
    }
}

fn run(host: &mut dyn DictationHost, event: Event, tx: Option<&mut Tx>) -> bool {
    ensure_backend(host);
    let (took, effect) = step(host.dictation_mut(), event);
    match effect {
        Some(Effect::Start(attempt)) => {
            let wake = host.dictation_waker();
            let d = host.dictation_mut();
            if let Some(Backend::Hex { file, support }) = d.backend.get() {
                let (cmd, rx) = mpsc::channel();
                let (file, support, heard) = (file.clone(), support.clone(), d.heard.clone());
                let wakes = wake.is_some();
                std::thread::spawn(move || {
                    hex_client::dictate(&file, &support, SOURCE, &rx, &mut |h| {
                        heard.lock().unwrap_or_else(|e| e.into_inner()).push((attempt, h));
                        if let Some(wake) = &wake {
                            wake();
                        }
                    });
                });
                step(d, Event::ThreadStarted { attempt, cmd, wakes });
            }
        }
        Some(Effect::Stop) => {
            if let Some(cmd) = host.dictation().rec().and_then(Rec::cmd) {
                let _ = cmd.send(Cmd::Stop).ok();
            }
        }
        Some(Effect::Cancel(cmd)) => {
            let _ = cmd.send(Cmd::Cancel).ok();
        }
        Some(Effect::Words { words, send }) => {
            insert(host, &words);
            if let (Some(kind), Some(tx)) = (send, tx) {
                host.submit_prompt(kind, tx);
            }
        }
        Some(Effect::TimedOut { words, cancel }) => {
            if let Some(cmd) = cancel {
                let _ = cmd.send(Cmd::Cancel).ok();
            }
            insert(host, &words);
        }
        None => {}
    }
    took
}

pub fn submit(host: &mut dyn DictationHost, kind: SubmitKind) -> bool {
    if dismiss_error(host) {
        return false;
    }
    let now = host.clock();
    run(host, Event::Submit { now, kind }, None)
}

pub fn key(host: &mut dyn DictationHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if host.is_dictate_bind(ev, tx) {
        if !tx.key_repeat() {
            tx.instant();
            let now = tx.clock();
            run(host, Event::Toggle { now, held: true }, Some(tx));
        }
        return true;
    }
    if ev.key == Key::Escape && host.dictation().active() {
        tx.instant();
        cancel(host);
        return true;
    }
    false
}

pub fn key_up(host: &mut dyn DictationHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let non_ascii = matches!(&ev.key, Key::Command(c) if !c.is_ascii())
        || matches!(&ev.key, Key::Text(t) if !t.is_ascii());
    let m = matches!(&ev.key, Key::Command('m'))
        || matches!(&ev.key, Key::Text(t) if t.eq_ignore_ascii_case("m"))
        || (non_ascii && tx.physical_key() == Some(rune::PhysicalKeyCode::KeyM));
    let held = matches!(
        host.dictation().phase,
        Phase::Starting { hold: Some(_), .. } | Phase::Listening { hold: Some(_), .. }
    );
    if !m || !held {
        return false;
    }
    let now = tx.clock();
    let was = host.dictation().recording();
    run(host, Event::Release { now }, Some(tx));
    if was && !host.dictation().recording() {
        tx.instant();
    }
    true
}

pub fn poll(host: &mut dyn DictationHost, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    if host.dictation().watching.get() {
        let presence = resolve_backend(&*host).watch(None);
        if presence != host.dictation().presence {
            host.dictation_mut().presence = presence;
            changed = true;
        }
    }
    if host.dictation().rec().is_none() {
        return changed;
    }
    let (attempt, since, fake, starting, prepare, wakes, words_due, gives_up, mut heard) = {
        let d = host.dictation();
        let Some(rec) = d.rec() else { return changed };
        let (attempt, since, fake, wakes) = (rec.attempt, rec.since, rec.is_fake(), rec.wakes());
        let heard: Vec<Heard> = d
            .heard
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
            .filter(|(a, _)| *a == attempt)
            .map(|(_, h)| h)
            .collect();
        let starting = matches!(d.phase, Phase::Starting { .. });
        let words_due = match &d.phase {
            Phase::Finishing { stopped, .. } if fake && !d.stall => Some(stopped + FAKE_TRANSCRIBE),
            _ => None,
        };
        let gives_up = match &d.phase {
            Phase::Finishing { stopped, .. } => Some(stopped + FINISH_LIMIT),
            _ => None,
        };
        (attempt, since, fake, starting, d.prepare, wakes, words_due, gives_up, heard)
    };
    if fake && starting && now - since >= prepare {
        heard.push(Heard::Ready);
    }
    if words_due.is_some_and(|t| now >= t) {
        let words = std::env::var_os("SEER_FAKE_WORDS")
            .and_then(|v| v.into_string().ok())
            .unwrap_or_else(|| FAKE_WORDS.into());
        heard.push(Heard::Words(words));
    }
    let mut next = if wakes { f64::INFINITY } else { now + 0.1 };
    if starting {
        next = next.min(since + PREPARING_AFTER);
        if fake {
            next = next.min(since + prepare);
        }
    }
    if let Some(t) = words_due {
        next = next.min(t);
    }
    if let Some(t) = gives_up {
        next = next.min(t);
    }
    if next.is_finite() {
        tx.wake_at(next.max(now + 0.001));
    }
    if machine::tick_due(host.dictation(), now, heard.is_empty()) {
        changed |= run(host, Event::Tick { now, heard_empty: heard.is_empty() }, Some(tx));
    }
    for h in heard {
        changed = true;
        run(host, Event::Heard { attempt, heard: h }, Some(tx));
    }
    changed
}

fn insert(host: &mut dyn DictationHost, words: &str) {
    let words = words.trim();
    if words.is_empty() {
        return;
    }
    let c = host.composer_mut();
    let (start, end) = (c.anchor.min(c.focus), c.anchor.max(c.focus));
    let before = c.text[..start.min(c.text.len())].chars().next_back().is_some_and(|ch| !ch.is_whitespace());
    let after = c.text.get(end..).and_then(|t| t.chars().next()).is_some_and(|ch| !ch.is_whitespace());
    let mut put = String::new();
    if before {
        put.push(' ');
    }
    put.push_str(words);
    if after {
        put.push(' ');
    }
    c.insert(&put);
}