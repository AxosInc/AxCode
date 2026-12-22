
use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

static HELD: Mutex<Option<File>> = Mutex::new(None);

static HOLDS: AtomicU8 = AtomicU8::new(UNDECIDED);
const UNDECIDED: u8 = 0;
const HOLDS_IT: u8 = 1;
const NOT_HELD: u8 = 2;

pub(super) fn path(db: &Path) -> PathBuf {
    let mut p = db.as_os_str().to_owned();
    p.push("-boot");
    PathBuf::from(p)
}

pub(super) enum Outcome {
    Held,
    Busy,
    Unsupported(io::Error),
    Unavailable(io::Error),
}

pub(super) fn try_take(db: &Path) -> Outcome {
    if !super::journal::SUPPORTED {
        return Outcome::Held;
    }
    if HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_some() {
        return Outcome::Held;
    }
    let p = path(db);
    let file = match open(&p) {
        Ok(f) => f,
        Err(e) if cfg!(windows) && e.raw_os_error() == Some(32) => return Outcome::Busy,
        Err(e) => return Outcome::Unavailable(e),
    };
    match lock(&file) {
        Ok(()) => {
            *HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(file);
            Outcome::Held
        }
        Err(e) if is_busy(&e) => Outcome::Busy,
        Err(e) => Outcome::Unsupported(e),
    }
}

#[cfg(not(windows))]
fn open(path: &Path) -> io::Result<File> {
    let mut opt = OpenOptions::new();
    opt.read(true).write(true).create(true).truncate(false);
    with_folder(path, || opt.open(path))
}

#[cfg(windows)]
fn open(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE};
    let all = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    if !path.exists() {
        let mut make = OpenOptions::new();
        make.write(true).create(true).truncate(false).share_mode(all);
        match with_folder(path, || make.open(path)) {
            Ok(_) => {}
            Err(e) if e.raw_os_error() == Some(32) => {}
            Err(e) => return Err(e),
        }
    }
    OpenOptions::new().read(true).share_mode(all).open(path)
}

fn with_folder(path: &Path, open: impl Fn() -> io::Result<File>) -> io::Result<File> {
    match open() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            std::fs::create_dir_all(path.parent().ok_or(io::ErrorKind::NotFound)?)?;
            open()
        }
        other => other,
    }
}

#[cfg(unix)]
fn lock(f: &File) -> io::Result<()> {
    f.try_lock().map_err(io::Error::from)
}

#[cfg(unix)]
fn is_busy(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::WouldBlock
}

#[cfg(windows)]
fn lock(f: &File) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx};
    use windows_sys::Win32::System::IO::OVERLAPPED;
    #[allow(unsafe_code)]
    let ok = unsafe {
        let mut at: OVERLAPPED = std::mem::zeroed();
        LockFileEx(f.as_raw_handle(), LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY, 0, 1, 0, &mut at)
    };
    if ok != 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(windows)]
fn is_busy(e: &io::Error) -> bool {
    e.raw_os_error() == Some(33)
}

#[cfg(not(any(unix, windows)))]
fn lock(_: &File) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(not(any(unix, windows)))]
fn is_busy(_: &io::Error) -> bool {
    false
}

pub(super) fn release() {
    HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
}

pub(super) fn decide(holds: bool) {
    HOLDS.store(if holds { HOLDS_IT } else { NOT_HELD }, Ordering::Release);
}

static BY_COPY: AtomicBool = AtomicBool::new(false);

pub(super) fn note_held_by_copy() {
    BY_COPY.store(true, Ordering::Release);
}

pub fn held_by_copy() -> bool {
    BY_COPY.load(Ordering::Acquire)
}

pub fn holds() -> Option<bool> {
    match HOLDS.load(Ordering::Acquire) {
        HOLDS_IT => Some(true),
        NOT_HELD => Some(false),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
pub(super) fn sqlite_held_elsewhere(db: &Path) -> bool {
    use std::os::fd::AsRawFd;
    const PENDING: libc::off_t = 0x4000_0000;
    let Ok(f) = super::dbfile::get(db) else { return false };
    let mut l = libc::flock { l_start: PENDING, l_len: 512, l_pid: 0, l_type: libc::F_WRLCK as libc::c_short, l_whence: libc::SEEK_SET as libc::c_short };
    #[allow(unsafe_code)]
    let r = unsafe { libc::fcntl(f.as_raw_fd(), libc::F_GETLK, &mut l) };
    r == 0 && l.l_type != libc::F_UNLCK as libc::c_short
}

#[cfg(not(target_os = "macos"))]
pub(super) fn sqlite_held_elsewhere(_: &Path) -> bool {
    false
}