
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use polling::{Event, Events, Poller};
use rune::Waker;
use rune::time::Instant;
use socket2::{Domain, Protocol, Socket, Type};

use super::Server;

const TICK: Duration = Duration::from_secs(1);
const SLOW_AFTER: Duration = Duration::from_secs(30);
const EXPIRE: Duration = Duration::from_secs(35);
const BACKLOG: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Reach {
    #[default]
    Unchecked,
    Refusing { since: Instant, missed: Instant },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Check {
    Accepted,
    Missed { at: Instant },
    Expired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReachEffect {
    Back,
    Forget,
}

impl Reach {
    pub fn step(&mut self, check: Check) -> Option<ReachEffect> {
        match (*self, check) {
            (Reach::Refusing { .. }, Check::Accepted) => Some(ReachEffect::Back),
            (Reach::Unchecked, Check::Accepted) | (_, Check::Expired) => Some(ReachEffect::Forget),
            (Reach::Unchecked, Check::Missed { at }) => {
                *self = Reach::Refusing { since: at, missed: at };
                None
            }
            (Reach::Refusing { since, .. }, Check::Missed { at }) => {
                *self = Reach::Refusing { since, missed: at };
                None
            }
        }
    }

    fn slow(&self, now: Instant) -> bool {
        matches!(self, Reach::Refusing { since, .. } if now.duration_since(*since) >= SLOW_AFTER)
    }
}

enum Try {
    Idle,
    Pending(Armed),
    Failed,
}

struct Armed(Socket);

impl Drop for Armed {
    fn drop(&mut self) {
        if let Some(p) = poller() {
            p.delete(&self.0).ok();
        }
    }
}

struct Entry {
    server: Server,
    addr: Option<SocketAddr>,
    reach: Reach,
    attempt: Try,
    asked: Instant,
    wakers: Vec<Waker>,
}

struct Book {
    entries: Vec<Entry>,
    back: Vec<(u64, String)>,
    generation: u64,
    started: bool,
}

static BOOK: Mutex<Book> = Mutex::new(Book { entries: Vec::new(), back: Vec::new(), generation: 0, started: false });
static BELL: Condvar = Condvar::new();
static POLLER: OnceLock<Option<Poller>> = OnceLock::new();

fn poller() -> Option<&'static Poller> {
    POLLER.get_or_init(|| Poller::new().ok()).as_ref()
}

const SLACK: Duration = Duration::from_millis(100);

fn book() -> MutexGuard<'static, Book> {
    BOOK.lock().unwrap_or_else(|e| e.into_inner())
}

impl Server {
    pub fn watch_reach(&self, wake: Option<Waker>) {
        let mut b = book();
        if let Some(e) = b.entries.iter_mut().find(|e| e.server.base == self.base) {
            e.asked = Instant::now();
            if let Some(w) = wake
                && !e.wakers.iter().any(|x| std::sync::Arc::ptr_eq(x, &w))
            {
                e.wakers.push(w);
            }
            return;
        }
        b.entries.push(Entry { server: self.clone(), addr: None, reach: Reach::Unchecked, attempt: Try::Idle, asked: Instant::now(), wakers: wake.into_iter().collect() });
        if b.started {
            ring();
            return;
        }
        if std::thread::Builder::new().name("opencode-reach".into()).spawn(run).is_ok() {
            b.started = true;
        }
    }

    pub fn refusing(&self) -> bool {
        let now = Instant::now();
        book().entries.iter().any(|e| e.server.base == self.base && matches!(e.reach, Reach::Refusing { missed, .. } if now.duration_since(missed) < TICK * 3))
    }
}

pub fn reach_back(seen: &mut u64) -> Vec<String> {
    let b = book();
    let back = b.back.iter().filter(|(g, _)| *g > *seen).map(|(_, base)| base.clone()).collect();
    *seen = b.generation;
    back
}

static RUNG: AtomicBool = AtomicBool::new(false);

fn ring() {
    match poller() {
        Some(p) => {
            RUNG.store(true, Ordering::Release);
            drop(p.notify());
        }
        None => BELL.notify_all(),
    }
}

fn run() {
    let mut b = book();
    let mut tick: u64 = 0;
    loop {
        while b.entries.is_empty() {
            b = sleep(b, None).0;
        }
        let started = Instant::now();
        b = resolve(b);
        let woken = look(&mut b, tick);
        let ticks = if !b.entries.is_empty() && b.entries.iter().all(|e| e.reach.slow(started)) && tick.is_multiple_of(2) { 2 } else { 1 };
        tick += ticks;
        drop(b);
        for w in woken {
            w();
        }
        b = book();
        let due = started + TICK * ticks as u32;
        loop {
            let left = due.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let (next, events) = sleep(b, Some(left));
            b = next;
            if due.saturating_duration_since(Instant::now()) <= SLACK || (!events && (poller().is_none() || RUNG.swap(false, Ordering::AcqRel))) {
                break;
            }
            if !events {
                continue;
            }
            let woken = connected_early(&mut b);
            drop(b);
            for w in woken {
                w();
            }
            b = book();
        }
    }
}

fn sleep(b: MutexGuard<'static, Book>, wait: Option<Duration>) -> (MutexGuard<'static, Book>, bool) {
    let Some(p) = poller() else {
        let b = match wait {
            Some(w) => BELL.wait_timeout(b, w).unwrap_or_else(|e| e.into_inner()).0,
            None => BELL.wait(b).unwrap_or_else(|e| e.into_inner()),
        };
        return (b, false);
    };
    drop(b);
    let mut events = Events::new();
    p.wait(&mut events, wait).ok();
    (book(), !events.is_empty())
}

fn connected_early(b: &mut Book) -> Vec<Waker> {
    let mut woken = Vec::new();
    let mut came = Vec::new();
    b.entries.retain_mut(|e| {
        let Try::Pending(armed) = &e.attempt else { return true };
        if connected(&armed.0) {
            return keep(e, Check::Accepted, &mut came, &mut woken);
        }
        if matches!(armed.0.take_error(), Ok(Some(_)) | Err(_)) {
            e.attempt = Try::Failed;
        } else if let Some(p) = poller() {
            p.modify(&armed.0, Event::writable(0)).ok();
        }
        true
    });
    came_back(b, came);
    woken
}

fn resolve(b: MutexGuard<'static, Book>) -> MutexGuard<'static, Book> {
    let todo: Vec<Server> = b.entries.iter().filter(|e| e.addr.is_none()).map(|e| e.server.clone()).collect();
    if todo.is_empty() {
        return b;
    }
    drop(b);
    let found: Vec<(String, Option<SocketAddr>)> = todo.into_iter().map(|s| (s.base.clone(), s.addr())).collect();
    let mut b = book();
    for (base, addr) in found {
        if let Some(e) = b.entries.iter_mut().find(|e| e.server.base == base) {
            e.addr = addr;
        }
    }
    b
}

fn look(b: &mut Book, tick: u64) -> Vec<Waker> {
    let now = Instant::now();
    let mut woken = Vec::new();
    let mut came = Vec::new();
    b.entries.retain_mut(|e| {
        if now.duration_since(e.asked) > EXPIRE {
            return keep(e, Check::Expired, &mut came, &mut woken);
        }
        if e.reach.slow(now) && tick % 2 == 1 {
            return true;
        }
        let check = match &e.attempt {
            Try::Pending(armed) if connected(&armed.0) => Some(Check::Accepted),
            Try::Idle if e.addr.is_some() => None,
            _ => Some(Check::Missed { at: now }),
        };
        if let Some(check) = check
            && !keep(e, check, &mut came, &mut woken)
        {
            return false;
        }
        e.attempt = e.addr.map_or(Try::Idle, start);
        match &e.attempt {
            Try::Pending(armed) if connected(&armed.0) => keep(e, Check::Accepted, &mut came, &mut woken),
            _ => true,
        }
    });
    came_back(b, came);
    woken
}

fn came_back(b: &mut Book, came: Vec<String>) {
    if came.is_empty() {
        return;
    }
    b.generation += 1;
    let g = b.generation;
    b.back.extend(came.into_iter().map(|base| (g, base)));
    let over = b.back.len().saturating_sub(BACKLOG);
    b.back.drain(..over);
    super::worker::wake_reconnects();
}

fn keep(e: &mut Entry, check: Check, came: &mut Vec<String>, woken: &mut Vec<Waker>) -> bool {
    match e.reach.step(check) {
        Some(ReachEffect::Back) => {
            came.push(e.server.base.clone());
            woken.append(&mut e.wakers);
            false
        }
        Some(ReachEffect::Forget) => false,
        None => true,
    }
}

#[cfg(windows)]
const KEEP_TRYING_MS: u32 = 2500;

#[cfg(windows)]
fn keep_trying(sock: &Socket) {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{IPPROTO_TCP, TCP_MAXRTMS, setsockopt};
    let ms = KEEP_TRYING_MS;
    #[allow(unsafe_code)]
    let _ = unsafe { setsockopt(sock.as_raw_socket() as usize, IPPROTO_TCP, TCP_MAXRTMS, (&raw const ms).cast(), std::mem::size_of::<u32>() as i32) };
}

#[cfg(not(windows))]
fn keep_trying(_: &Socket) {}

fn connected(sock: &Socket) -> bool {
    sock.send(&[]).is_ok()
}

fn start(addr: SocketAddr) -> Try {
    let Ok(sock) = Socket::new(Domain::for_address(addr), Type::STREAM, Some(Protocol::TCP)) else { return Try::Failed };
    if sock.set_nonblocking(true).is_err() {
        return Try::Failed;
    }
    keep_trying(&sock);
    sock.connect(&addr.into()).ok();
    if let Some(p) = poller() {
        #[allow(unsafe_code)]
        unsafe { p.add(&sock, Event::writable(0)) }.ok();
    }
    Try::Pending(Armed(sock))
}