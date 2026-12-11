
#![allow(unsafe_code)]

use std::collections::VecDeque;
use std::fs::File;
use std::io::{Read, Write};
#[cfg(unix)]
use std::sync::atomic::AtomicU8;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Condvar, Mutex};

use serde_json::{Value, json};

const MAX_CDP_MSG_BYTES: usize = 4 * 1024 * 1024;
const INBOUND_CAP: usize = 256;
const CONTROL_OUTBOUND_CAP: usize = 512;
const RPC_OUTBOUND_CAP: usize = 512;

#[cfg(unix)]
static RESERVED_FDS: AtomicU8 = AtomicU8::new(0);

pub enum PipeInbound {
    Message(Value),
    FrameDropped,
    Closed,
}

#[cfg(unix)]
pub fn reserve_unix_fds() {
    unsafe {
        let mut owned: u8 = 0;
        let fd3_vacant = libc::fcntl(3, libc::F_GETFD) < 0;
        let fd4_vacant = libc::fcntl(4, libc::F_GETFD) < 0;
        if !fd3_vacant || !fd4_vacant {
            RESERVED_FDS.store(0, Ordering::SeqCst);
            return;
        }
        let mut placeholders = Vec::new();
        loop {
            let fd = libc::open(c"/dev/null".as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC);
            if fd < 0 {
                break;
            }
            if fd > 4 {
                libc::close(fd);
                break;
            }
            if fd == 3 {
                owned |= 1;
            } else if fd == 4 {
                owned |= 2;
            }
            placeholders.push(fd);
        }
        for fd in placeholders {
            if fd < 3 {
                libc::close(fd);
            }
        }
        RESERVED_FDS.store(owned, Ordering::SeqCst);
    }
}

#[cfg(not(unix))]
pub fn reserve_unix_fds() {}

#[cfg(unix)]
pub fn release_reserved_unix_fds() {
    let owned = RESERVED_FDS.swap(0, Ordering::SeqCst);
    unsafe {
        if (owned & 1) != 0 {
            libc::close(3);
        }
        if (owned & 2) != 0 {
            libc::close(4);
        }
    }
}

#[cfg(not(unix))]
pub fn release_reserved_unix_fds() {}

struct OutboundQueues {
    control: VecDeque<Vec<u8>>,
    rpc: VecDeque<Vec<u8>>,
    closed: bool,
}

pub struct CdpPipe {
    outbound: Arc<(Mutex<OutboundQueues>, Condvar)>,
    adopted_by_cef: AtomicBool,
    wake_pending: Arc<AtomicBool>,
    #[cfg(windows)]
    io_pipes_arg: String,
    #[cfg(windows)]
    browser_handles: Mutex<Option<(isize, isize)>>,
}

impl CdpPipe {
    pub fn create(events: Sender<crate::Event>) -> Option<(Self, Receiver<PipeInbound>, Arc<AtomicBool>)> {
        #[cfg(windows)]
        let (mut our_write, our_read, browser_read_raw, browser_write_raw) = create_win_pipes()?;
        #[cfg(unix)]
        let (mut our_write, our_read) = create_unix_pipes()?;

        let mut init_cmd = json!({
            "id": 1,
            "method": "Target.setAutoAttach",
            "params": {
                "autoAttach": true,
                "waitForDebuggerOnStart": true,
                "flatten": true
            }
        })
        .to_string()
        .into_bytes();
        init_cmd.push(0);
        if our_write.write_all(&init_cmd).is_err() || our_write.flush().is_err() {
            #[cfg(windows)]
            {
                use windows::Win32::Foundation::{CloseHandle, HANDLE};
                unsafe {
                    let _ = CloseHandle(HANDLE(browser_read_raw as *mut _));
                    let _ = CloseHandle(HANDLE(browser_write_raw as *mut _));
                }
            }
            #[cfg(unix)]
            release_reserved_unix_fds();
            return None;
        }

        let outbound = Arc::new((
            Mutex::new(OutboundQueues {
                control: VecDeque::new(),
                rpc: VecDeque::new(),
                closed: false,
            }),
            Condvar::new(),
        ));
        spawn_writer(our_write, outbound.clone());

        let (in_tx, in_rx) = mpsc::sync_channel::<PipeInbound>(INBOUND_CAP);
        let wake_pending = Arc::new(AtomicBool::new(false));
        spawn_reader(our_read, in_tx, wake_pending.clone(), events);

        let pipe = Self {
            outbound,
            adopted_by_cef: AtomicBool::new(false),
            wake_pending: wake_pending.clone(),
            #[cfg(windows)]
            io_pipes_arg: format!("{browser_read_raw},{browser_write_raw}"),
            #[cfg(windows)]
            browser_handles: Mutex::new(Some((browser_read_raw, browser_write_raw))),
        };
        Some((pipe, in_rx, wake_pending))
    }

    pub fn mark_adopted_by_cef(&self) {
        self.adopted_by_cef.store(true, Ordering::Relaxed);
        #[cfg(windows)]
        {
            *self.browser_handles.lock().unwrap() = None;
        }
        #[cfg(unix)]
        {
            RESERVED_FDS.store(0, Ordering::SeqCst);
        }
    }

    pub fn io_pipes_switch(&self) -> Option<&str> {
        #[cfg(windows)]
        {
            Some(&self.io_pipes_arg)
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    pub fn send(&self, msg: &Value) {
        let mut bytes = msg.to_string().into_bytes();
        bytes.push(0);
        let (lock, cv) = &*self.outbound;
        let mut q = lock.lock().unwrap();
        if !q.closed && q.control.len() < CONTROL_OUTBOUND_CAP {
            q.control.push_back(bytes);
            cv.notify_one();
        }
    }

    pub fn send_rpc(&self, msg: &Value) {
        let mut bytes = msg.to_string().into_bytes();
        bytes.push(0);
        let (lock, cv) = &*self.outbound;
        let mut q = lock.lock().unwrap();
        if !q.closed && q.rpc.len() < RPC_OUTBOUND_CAP {
            q.rpc.push_back(bytes);
            cv.notify_one();
        }
    }

    pub fn send_batch(&self, msgs: &[Value]) {
        if msgs.is_empty() {
            return;
        }
        let mut buf = Vec::with_capacity(msgs.len() * 128);
        for msg in msgs {
            let s = msg.to_string();
            buf.extend_from_slice(s.as_bytes());
            buf.push(0);
        }
        let (lock, cv) = &*self.outbound;
        let mut q = lock.lock().unwrap();
        if !q.closed && q.control.len() < CONTROL_OUTBOUND_CAP {
            q.control.push_back(buf);
            cv.notify_one();
        }
    }

    pub fn close(&self) {
        let (lock, cv) = &*self.outbound;
        let mut q = lock.lock().unwrap();
        q.closed = true;
        q.control.clear();
        q.rpc.clear();
        cv.notify_all();
        self.wake_pending.store(false, Ordering::Relaxed);
    }
}

impl Drop for CdpPipe {
    fn drop(&mut self) {
        self.close();
        #[cfg(windows)]
        if let Some((r, w)) = self.browser_handles.lock().unwrap().take() {
            use windows::Win32::Foundation::{CloseHandle, HANDLE};
            unsafe {
                let _ = CloseHandle(HANDLE(r as *mut _));
                let _ = CloseHandle(HANDLE(w as *mut _));
            }
        }
        #[cfg(unix)]
        if !self.adopted_by_cef.load(Ordering::Relaxed) {
            release_reserved_unix_fds();
        }
    }
}

fn spawn_writer(mut writer: File, outbound: Arc<(Mutex<OutboundQueues>, Condvar)>) {
    let _ = std::thread::Builder::new()
        .name("engine-ext-cdp-tx".into())
        .spawn(move || {
            let (lock, cv) = &*outbound;
            loop {
                let next = {
                    let mut q = lock.lock().unwrap();
                    loop {
                        if let Some(bytes) = q.control.pop_front() {
                            break Some(bytes);
                        }
                        if let Some(bytes) = q.rpc.pop_front() {
                            break Some(bytes);
                        }
                        if q.closed {
                            break None;
                        }
                        q = cv.wait(q).unwrap();
                    }
                };
                let Some(bytes) = next else { break };
                if writer.write_all(&bytes).is_err() || writer.flush().is_err() {
                    break;
                }
            }
        });
}

fn wake_main(wake_pending: &AtomicBool, events: &Sender<crate::Event>) {
    if !wake_pending.swap(true, Ordering::AcqRel) {
        let _ = events.send(crate::Event::Pump(0));
    }
}

fn spawn_reader(
    mut reader: File,
    inbound: SyncSender<PipeInbound>,
    wake_pending: Arc<AtomicBool>,
    events: Sender<crate::Event>,
) {
    let _ = std::thread::Builder::new()
        .name("engine-ext-cdp-rx".into())
        .spawn(move || {
            let mut chunk = vec![0u8; 64 * 1024];
            let mut acc = Vec::with_capacity(4096);
            let mut skipping = false;
            loop {
                match reader.read(&mut chunk) {
                    Ok(0) | Err(_) => {
                        let _ = inbound.try_send(PipeInbound::Closed);
                        wake_main(&wake_pending, &events);
                        break;
                    }
                    Ok(n) => {
                        for &b in &chunk[..n] {
                            if b == 0 {
                                if skipping {
                                    let _ = inbound.send(PipeInbound::FrameDropped);
                                    wake_main(&wake_pending, &events);
                                } else if !acc.is_empty()
                                    && let Ok(val) = serde_json::from_slice::<Value>(&acc)
                                {
                                    if inbound.send(PipeInbound::Message(val)).is_err() {
                                        return;
                                    }
                                    wake_main(&wake_pending, &events);
                                }
                                acc.clear();
                                skipping = false;
                            } else if !skipping {
                                if acc.len() >= MAX_CDP_MSG_BYTES {
                                    acc.clear();
                                    skipping = true;
                                } else {
                                    acc.push(b);
                                }
                            }
                        }
                    }
                }
            }
        });
}

#[cfg(windows)]
fn create_win_pipes() -> Option<(File, File, isize, isize)> {
    use std::os::windows::io::FromRawHandle;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Pipes::CreatePipe;

    const BUF_SIZE: u32 = 256 * 1024;
    let mut to_browser_read = HANDLE::default();
    let mut to_browser_write = HANDLE::default();
    let mut from_browser_read = HANDLE::default();
    let mut from_browser_write = HANDLE::default();

    unsafe {
        if CreatePipe(&mut to_browser_read, &mut to_browser_write, None, BUF_SIZE).is_err() {
            return None;
        }
        if CreatePipe(&mut from_browser_read, &mut from_browser_write, None, BUF_SIZE).is_err() {
            let _ = CloseHandle(to_browser_read);
            let _ = CloseHandle(to_browser_write);
            return None;
        }
        let our_write = File::from_raw_handle(to_browser_write.0);
        let our_read = File::from_raw_handle(from_browser_read.0);
        Some((our_write, our_read, to_browser_read.0 as isize, from_browser_write.0 as isize))
    }
}

#[cfg(unix)]
fn create_unix_pipes() -> Option<(File, File)> {
    use std::os::unix::io::FromRawFd;

    if RESERVED_FDS.load(Ordering::SeqCst) != 0b11 {
        return None;
    }

    let mut to_browser = [-1i32; 2];
    let mut from_browser = [-1i32; 2];
    unsafe {
        if libc::pipe(to_browser.as_mut_ptr()) != 0 {
            return None;
        }
        if libc::pipe(from_browser.as_mut_ptr()) != 0 {
            libc::close(to_browser[0]);
            libc::close(to_browser[1]);
            return None;
        }
        for &fd in &[to_browser[0], to_browser[1], from_browser[0], from_browser[1]] {
            libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
        }
        let our_write_fd = libc::fcntl(to_browser[1], libc::F_DUPFD_CLOEXEC, 5);
        let our_read_fd = libc::fcntl(from_browser[0], libc::F_DUPFD_CLOEXEC, 5);
        let browser_read_tmp = libc::fcntl(to_browser[0], libc::F_DUPFD_CLOEXEC, 5);
        let browser_write_tmp = libc::fcntl(from_browser[1], libc::F_DUPFD_CLOEXEC, 5);
        libc::close(to_browser[0]);
        libc::close(to_browser[1]);
        libc::close(from_browser[0]);
        libc::close(from_browser[1]);
        if our_write_fd < 0 || our_read_fd < 0 || browser_read_tmp < 0 || browser_write_tmp < 0 {
            for fd in [our_write_fd, our_read_fd, browser_read_tmp, browser_write_tmp] {
                if fd >= 0 {
                    libc::close(fd);
                }
            }
            return None;
        }
        let dup3_ok = libc::dup2(browser_read_tmp, 3) >= 0;
        let dup4_ok = dup3_ok && libc::dup2(browser_write_tmp, 4) >= 0;
        libc::close(browser_read_tmp);
        libc::close(browser_write_tmp);
        if !dup4_ok {
            if dup3_ok {
                libc::close(3);
                RESERVED_FDS.fetch_and(!1, Ordering::SeqCst);
            }
            libc::close(our_write_fd);
            libc::close(our_read_fd);
            return None;
        }
        libc::fcntl(3, libc::F_SETFD, libc::FD_CLOEXEC);
        libc::fcntl(4, libc::F_SETFD, libc::FD_CLOEXEC);
        Some((File::from_raw_fd(our_write_fd), File::from_raw_fd(our_read_fd)))
    }
}