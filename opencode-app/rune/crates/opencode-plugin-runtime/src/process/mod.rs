#![allow(unsafe_code)]

pub mod service;

use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

pub struct Spec {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: String,
    pub stdin: Vec<u8>,
    pub keep_stdin: bool,
    pub timeout: Option<Duration>,
    pub encoding: Option<Encoding>,
    pub stderr_file: bool,
    pub detached: bool,
    pub capture_output: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf16Le,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    TimedOut,
    Killed,
}

enum Life {
    Queued,
    Cancelled(End),
    Running(Killer),
    Stopping(End),
    Exited(Option<End>),
}

enum LifeEvent {
    Started(Killer),
    Stop(End),
    Exited,
}

enum LifeEffect {
    Terminate(Killer),
}

impl Life {
    fn step(self, event: LifeEvent) -> (Life, Option<LifeEffect>) {
        match (self, event) {
            (Life::Queued, LifeEvent::Started(k)) => (Life::Running(k), None),
            (Life::Cancelled(end), LifeEvent::Started(k)) => (Life::Stopping(end), Some(LifeEffect::Terminate(k))),
            (Life::Queued, LifeEvent::Stop(end)) => (Life::Cancelled(end), None),
            (Life::Running(k), LifeEvent::Stop(end)) => (Life::Stopping(end), Some(LifeEffect::Terminate(k))),
            (Life::Running(_), LifeEvent::Exited) => (Life::Exited(None), None),
            (Life::Stopping(end), LifeEvent::Exited) | (Life::Cancelled(end), LifeEvent::Exited) => (Life::Exited(Some(end)), None),
            (Life::Queued, LifeEvent::Exited) => (Life::Exited(None), None),
            (life, _) => (life, None),
        }
    }

    fn running(&self) -> bool {
        !matches!(self, Life::Exited(_) | Life::Cancelled(_))
    }

    fn end(&self) -> Option<End> {
        match self {
            Life::Cancelled(end) | Life::Stopping(end) | Life::Exited(Some(end)) => Some(*end),
            _ => None,
        }
    }
}

struct Ctl {
    life: Mutex<Life>,
    stdin: Mutex<Option<ChildStdin>>,
}

impl Default for Ctl {
    fn default() -> Ctl {
        Ctl { life: Mutex::new(Life::Queued), stdin: Mutex::new(None) }
    }
}

type Sink = Arc<dyn Fn(Event) + Send + Sync>;

struct Job {
    spec: Spec,
    ctl: Arc<Ctl>,
    sink: Sink,
}

impl Job {
    fn send(&self, event: Event) {
        (self.sink)(event);
    }
}

#[derive(Clone)]
pub struct Control(Arc<Ctl>);

impl Control {
    pub fn write(&self, bytes: &[u8], close: bool) -> bool {
        let Ok(mut stdin) = self.0.stdin.lock() else { return false };
        let ok = stdin.as_mut().is_some_and(|s| s.write_all(bytes).and_then(|()| s.flush()).is_ok());
        if close {
            *stdin = None;
        }
        ok
    }

    pub fn kill(&self) {
        self.0.step(LifeEvent::Stop(End::Killed));
    }

    pub fn running(&self) -> bool {
        self.0.life.lock().is_ok_and(|l| l.running())
    }

    pub fn end(&self) -> Option<End> {
        self.0.end()
    }
}

pub enum Event {
    Output { stream: u8, text: String },
    Exit { code: Option<i64>, error: String },
}

fn pending_detached() -> &'static (Mutex<usize>, Condvar) {
    static PENDING: OnceLock<(Mutex<usize>, Condvar)> = OnceLock::new();
    PENDING.get_or_init(|| (Mutex::new(0), Condvar::new()))
}

struct DetachedSpawnGuard(bool);

impl DetachedSpawnGuard {
    fn arm(detached: bool) -> Self {
        Self(detached)
    }

    fn finish(&mut self) {
        if std::mem::replace(&mut self.0, false) {
            let (lock, cv) = pending_detached();
            if let Ok(mut n) = lock.lock() {
                *n = n.saturating_sub(1);
                if *n == 0 {
                    cv.notify_all();
                }
            }
        }
    }
}

impl Drop for DetachedSpawnGuard {
    fn drop(&mut self) {
        self.finish();
    }
}

pub fn flush_detached(timeout: Duration) {
    let (lock, cv) = pending_detached();
    let deadline = rune::time::Instant::now() + timeout;
    let Ok(mut n) = lock.lock() else { return };
    while *n > 0 {
        let now = rune::time::Instant::now();
        if now >= deadline {
            break;
        }
        let Ok((guard, _)) = cv.wait_timeout(n, deadline.saturating_duration_since(now)) else {
            break;
        };
        n = guard;
    }
}

pub fn launch(spec: Spec, sink: impl Fn(Event) + Send + Sync + 'static) -> Control {
    let ctl = Arc::new(Ctl::default());
    let sink: Sink = Arc::new(sink);
    let detached = spec.detached;
    if detached && let Ok(mut n) = pending_detached().0.lock() {
        *n += 1;
    }
    let job = Job { spec, ctl: ctl.clone(), sink: sink.clone() };
    if !supervisor().lock().ok().is_some_and(|tx| tx.send(job).is_ok()) {
        if detached {
            let mut g = DetachedSpawnGuard::arm(true);
            g.finish();
        }
        sink(Event::Exit { code: None, error: "the process supervisor isn't running".into() });
    }
    Control(ctl)
}

fn supervisor() -> &'static Mutex<Sender<Job>> {
    static TX: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        let started = std::thread::Builder::new().name("plugin-processes".into()).spawn(move || {
            for job in rx {
                start(job);
            }
        });
        if let Err(e) = started {
            crate::tasks::log(format!("plugin process supervisor didn't start: {e}"));
        }
        Mutex::new(tx)
    })
}

pub struct Resolved {
    pub program: String,
    pub prefix_args: Vec<String>,
    pub base_env: Option<Vec<(String, String)>>,
}

type Resolver = Box<dyn Fn(&str) -> Option<Resolved> + Send + Sync>;

static RESOLVER: OnceLock<Resolver> = OnceLock::new();

pub fn set_resolver(resolver: impl Fn(&str) -> Option<Resolved> + Send + Sync + 'static) {
    RESOLVER.set(Box::new(resolver)).ok();
}

pub fn warm() {
    supervisor();
}

fn start(job: Job) {
    let mut detached_guard = DetachedSpawnGuard::arm(job.spec.detached);
    let spec = &job.spec;
    if job.ctl.life.lock().is_ok_and(|l| matches!(*l, Life::Cancelled(_))) {
        detached_guard.finish();
        job.ctl.step(LifeEvent::Exited);
        return job.send(Event::Exit { code: None, error: String::new() });
    }
    let resolved = RESOLVER.get().and_then(|resolve| resolve(&spec.program));
    if job.ctl.life.lock().is_ok_and(|l| matches!(*l, Life::Cancelled(_))) {
        detached_guard.finish();
        job.ctl.step(LifeEvent::Exited);
        return job.send(Event::Exit { code: None, error: String::new() });
    }
    let (program, prefix_args, base_env) = match resolved {
        Some(r) => (r.program, r.prefix_args, r.base_env),
        None => (spec.program.clone(), Vec::new(), None),
    };
    let mut cmd = Command::new(&program);
    let need_stdin = spec.keep_stdin || !spec.stdin.is_empty();
    let stdio_out = if spec.capture_output { Stdio::piped } else { Stdio::null };
    cmd.args(&prefix_args)
        .args(&spec.args)
        .stdin(if need_stdin || !spec.detached { Stdio::piped() } else { Stdio::null() })
        .stdout(stdio_out())
        .stderr(stdio_out());
    let log = (spec.capture_output && spec.stderr_file).then(StderrFile::create).flatten();
    if let Some(file) = log.as_ref().and_then(|l| l.handle()) {
        cmd.stderr(file);
    }
    if let Some(base_env) = base_env {
        cmd.env_clear();
        for (k, v) in base_env {
            cmd.env(k, v);
        }
    }
    for (k, v) in &spec.env {
        cmd.env(k, v);
    }
    if !spec.cwd.is_empty() {
        cmd.current_dir(&spec.cwd);
    }
    platform::configure(&mut cmd, spec.detached);
    let mut child: Child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            detached_guard.finish();
            job.ctl.step(LifeEvent::Exited);
            return job.send(Event::Exit { code: None, error: format!("{program}: {e}") });
        }
    };
    if !spec.detached {
        platform::adopt(&child);
    }
    let mut stdin = child.stdin.take();
    if let Some(s) = stdin.as_mut()
        && !spec.stdin.is_empty()
    {
        s.write_all(&spec.stdin).and_then(|()| s.flush()).ok();
    }
    if spec.keep_stdin {
        if let Ok(mut slot) = job.ctl.stdin.lock() {
            *slot = stdin;
        }
    } else {
        drop(stdin);
    }
    detached_guard.finish();
    job.ctl.step(LifeEvent::Started(Killer::of(&child)));
    let job = Arc::new(job);
    let (read_done, readers_done) = channel::<()>();
    let readers = [
        (1u8, child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>)),
        (2, child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>)),
    ]
    .into_iter()
    .filter_map(|(stream, pipe)| {
        let (pipe, job, done) = (pipe?, job.clone(), read_done.clone());
        std::thread::Builder::new()
            .name("plugin-process-read".into())
            .spawn(move || {
                read(pipe, stream, &job);
                done.send(()).ok();
            })
            .ok()
    })
    .count();
    drop(read_done);
    if let Some(after) = job.spec.timeout {
        let ctl = job.ctl.clone();
        std::thread::Builder::new()
            .name("plugin-process-timeout".into())
            .spawn(move || {
                std::thread::sleep(after);
                ctl.step(LifeEvent::Stop(End::TimedOut));
            })
            .ok();
    }
    let waiter = job.clone();
    let spawned = std::thread::Builder::new().name("plugin-process-wait".into()).spawn(move || {
        let status = child.wait();
        waiter.ctl.step(LifeEvent::Exited);
        drop(child);
        for _ in 0..readers {
            if readers_done.recv_timeout(Duration::from_millis(500)).is_err() {
                break;
            }
        }
        if let Ok(mut stdin) = waiter.ctl.stdin.lock() {
            *stdin = None;
        }
        if let Some(text) = log.map(|l| l.take(waiter.spec.encoding)).filter(|t| !t.is_empty()) {
            waiter.send(Event::Output { stream: 2, text });
        }
        let msg = match status {
            Ok(s) => Event::Exit { code: s.code().map(i64::from), error: String::new() },
            Err(e) => Event::Exit { code: None, error: e.to_string() },
        };
        waiter.send(msg);
    });
    if spawned.is_err() {
        job.ctl.step(LifeEvent::Stop(End::Killed));
    }
}

struct StderrFile(std::path::PathBuf, Option<std::fs::File>);

impl StderrFile {
    fn create() -> Option<StderrFile> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("opencode-stderr-{}-{n}.log", std::process::id()));
        let file = std::fs::File::create(&path).ok()?;
        Some(StderrFile(path, Some(file)))
    }

    fn handle(&self) -> Option<Stdio> {
        self.1.as_ref()?.try_clone().ok().map(Stdio::from)
    }

    fn take(self, encoding: Option<Encoding>) -> String {
        let bytes = std::fs::read(&self.0).unwrap_or_default();
        let mut decoder = Decoder::new(encoding);
        decoder.decode(&bytes) + &decoder.flush()
    }
}

impl Drop for StderrFile {
    fn drop(&mut self) {
        drop(self.1.take());
        std::fs::remove_file(&self.0).ok();
    }
}

fn read(mut pipe: Box<dyn Read + Send>, stream: u8, job: &Job) {
    let mut buf = vec![0u8; 8192];
    let mut decoder = Decoder::new(job.spec.encoding);
    loop {
        match pipe.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let text = decoder.decode(&buf[..n]);
                if !text.is_empty() {
                    job.send(Event::Output { stream, text });
                }
            }
        }
    }
    let rest = decoder.flush();
    if !rest.is_empty() {
        job.send(Event::Output { stream, text: rest });
    }
}

struct Decoder {
    utf16: Option<bool>,
    carry: Vec<u8>,
}

impl Decoder {
    fn new(encoding: Option<Encoding>) -> Decoder {
        Decoder { utf16: encoding.map(|e| e == Encoding::Utf16Le), carry: Vec::new() }
    }

    fn decode(&mut self, chunk: &[u8]) -> String {
        let utf16 = *self.utf16.get_or_insert_with(|| utf16_like(chunk));
        let mut bytes = std::mem::take(&mut self.carry);
        bytes.extend_from_slice(chunk);
        if utf16 {
            let even = bytes.len() & !1;
            self.carry = bytes.split_off(even);
            let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
            let text = String::from_utf16_lossy(&units);
            return text.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(text);
        }
        let valid = match std::str::from_utf8(&bytes) {
            Ok(_) => bytes.len(),
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            Err(_) => bytes.len(),
        };
        self.carry = bytes.split_off(valid);
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn flush(&mut self) -> String {
        let rest = std::mem::take(&mut self.carry);
        String::from_utf8_lossy(&rest).into_owned()
    }
}

fn utf16_like(chunk: &[u8]) -> bool {
    if chunk.starts_with(&[0xff, 0xfe]) {
        return true;
    }
    let pairs = chunk.len() / 2;
    if pairs < 2 {
        return false;
    }
    let odd = (0..pairs).filter(|i| chunk[i * 2 + 1] == 0).count();
    let even = (0..pairs).filter(|i| chunk[i * 2] == 0).count();
    odd >= pairs.div_ceil(3) && even * 2 <= odd
}

impl Ctl {
    fn step(&self, event: LifeEvent) {
        let Ok(mut life) = self.life.lock() else { return };
        let (next, effect) = std::mem::replace(&mut *life, Life::Queued).step(event);
        *life = next;
        if let Some(LifeEffect::Terminate(k)) = effect {
            k.kill();
        }
    }

    fn end(&self) -> Option<End> {
        self.life.lock().ok().and_then(|l| l.end())
    }
}

#[derive(Clone, Copy)]
struct Killer {
    #[cfg(windows)]
    handle: isize,
    #[cfg(unix)]
    pid: i32,
}

impl Killer {
    fn of(child: &Child) -> Killer {
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            Killer { handle: child.as_raw_handle() as isize }
        }
        #[cfg(unix)]
        {
            Killer { pid: child.id() as i32 }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = child;
            Killer {}
        }
    }

    fn kill(&self) {
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::System::Threading::TerminateProcess(self.handle as _, 1);
        }
        #[cfg(unix)]
        if self.pid > 0 {
            unsafe {
                libc::kill(self.pid, libc::SIGTERM);
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod platform {
    pub fn configure(_: &mut std::process::Command, _: bool) {}
    pub fn adopt(_: &std::process::Child) {}
}

#[cfg(windows)]
mod platform {
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command};
    use std::sync::OnceLock;

    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

    pub fn configure(cmd: &mut Command, detached: bool) {
        let flags = if detached { CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP } else { CREATE_NO_WINDOW };
        cmd.creation_flags(flags);
    }

    fn job() -> Option<isize> {
        static JOB: OnceLock<Option<isize>> = OnceLock::new();
        *JOB.get_or_init(|| {
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return None;
                }
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let size = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
                (SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const info).cast(), size) != 0).then_some(job as isize)
            }
        })
    }

    pub fn adopt(child: &Child) {
        use std::os::windows::io::AsRawHandle;
        if let Some(job) = job() {
            unsafe { AssignProcessToJobObject(job as _, child.as_raw_handle() as _) };
        }
    }
}

#[cfg(unix)]
mod platform {
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command};

    pub fn configure(cmd: &mut Command, detached: bool) {
        if detached {
            cmd.process_group(0);
        }
    }

    pub fn adopt(_: &Child) {}
}