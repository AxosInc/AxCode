#![allow(unsafe_code)]

use core::cell::UnsafeCell;
use core::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CREATE_ALWAYS, CreateDirectoryW, CreateFileW, FILE_APPEND_DATA, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, OPEN_ALWAYS,
    WriteFile,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{RtlCaptureStackBackTrace, RtlPcToFileHeader};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentThreadId};

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryVirtualMemory(
        process: HANDLE,
        base: *const c_void,
        class: u32,
        information: *mut c_void,
        length: usize,
        returned: *mut usize,
    ) -> i32;
}

#[repr(C)]
struct Pointers {
    record: *const c_void,
    _context: *const c_void,
}

type Vectored = unsafe extern "system" fn(*const Pointers) -> i32;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn AddVectoredExceptionHandler(first: u32, handler: Option<Vectored>) -> *mut c_void;
}

const MAPPED_FILE_NAME: u32 = 2;

#[repr(C)]
struct Record {
    code: u32,
    _flags: u32,
    _chained: *const Record,
    address: *const c_void,
    parameters: u32,
    information: [usize; 15],
}

#[repr(C)]
struct UnicodeString {
    length: u16,
    _maximum: u16,
    buffer: *const u16,
}

const TEXT: usize = 4096;
const FRAMES: usize = 62;
const SHOWN: usize = 24;
const NAME_WORDS: usize = 140;

struct Scratch {
    text: [u8; TEXT],
    frames: [*mut c_void; FRAMES],
    name: [u64; NAME_WORDS],
}

struct Shared(UnsafeCell<Scratch>);
unsafe impl Sync for Shared {}

static SCRATCH: Shared =
    Shared(UnsafeCell::new(Scratch { text: [0; TEXT], frames: [core::ptr::null_mut(); FRAMES], name: [0; NAME_WORDS] }));
static BUSY: AtomicBool = AtomicBool::new(false);
static DONE: AtomicBool = AtomicBool::new(false);
static FIRST_CHANCE: AtomicU32 = AtomicU32::new(0);
const FIRST_CHANCE_MOST: u32 = 8;
static WROTE: AtomicBool = AtomicBool::new(false);
static PATHS: OnceLock<(Vec<u16>, Vec<Vec<u16>>)> = OnceLock::new();

pub(super) fn arm(logs: Option<PathBuf>) {
    use std::os::windows::ffi::OsStrExt as _;
    if std::env::var_os("OPENCODE_RUNE_FAULT_FIRST_CHANCE").is_some_and(|v| v == "1") {
        unsafe { AddVectoredExceptionHandler(1, Some(first_chance)) };
    }
    let Some(logs) = logs else { return };
    let wide = |path: &Path| path.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
    let mut folders: Vec<Vec<u16>> = logs.ancestors().filter(|folder| folder.parent().is_some()).map(wide).collect();
    folders.reverse();
    PATHS.set((wide(&logs.join("last-fault.txt")), folders)).ok();
}

struct Out<'a> {
    buf: &'a mut [u8],
    len: usize,
}

impl Out<'_> {
    fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            if let Some(slot) = self.buf.get_mut(self.len) {
                *slot = b;
                self.len += 1;
            }
        }
    }

    fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
    }

    fn hex(&mut self, v: u64, digits: usize) {
        let mut started = false;
        for i in (0..16usize).rev() {
            let nibble = ((v >> (i * 4)) & 0xF) as usize;
            if nibble != 0 || started || i < digits {
                started = true;
                self.bytes(&[b"0123456789ABCDEF"[nibble]]);
            }
        }
    }

    fn dec(&mut self, v: u64) {
        let mut digits = [0u8; 20];
        let mut left = v;
        let mut at = digits.len();
        loop {
            at -= 1;
            digits[at] = b'0' + (left % 10) as u8;
            left /= 10;
            if left == 0 {
                break;
            }
        }
        self.bytes(&digits[at..]);
    }
}

fn place(out: &mut Out<'_>, name: &mut [u64; NAME_WORDS], pc: *const c_void) {
    let mut base: *mut c_void = core::ptr::null_mut();
    unsafe { RtlPcToFileHeader(pc, &raw mut base) };
    if base.is_null() {
        out.str("0x");
        out.hex(pc as u64, 16);
        return;
    }
    let bytes = core::mem::size_of_val(name);
    let mut returned = 0usize;
    let status = unsafe {
        NtQueryVirtualMemory(GetCurrentProcess(), base, MAPPED_FILE_NAME, name.as_mut_ptr().cast(), bytes, &raw mut returned)
    };
    let mut named = false;
    if status >= 0 {
        let header = unsafe { &*name.as_ptr().cast::<UnicodeString>() };
        let start = name.as_ptr() as usize;
        let text = header.buffer as usize;
        let len = usize::from(header.length);
        if text >= start && text.checked_add(len).is_some_and(|end| end <= start + bytes) {
            let chars = unsafe { core::slice::from_raw_parts(header.buffer, len / 2) };
            let tail = chars.iter().rposition(|&c| c == u16::from(b'\\')).map_or(0, |i| i + 1);
            for &c in chars.iter().skip(tail) {
                out.bytes(&[if (0x20..0x7F).contains(&c) { c as u8 } else { b'?' }]);
                named = true;
            }
        }
    }
    if !named {
        out.str("?");
    }
    out.str("+0x");
    out.hex((pc as u64).wrapping_sub(base as u64), 1);
}

fn take() -> bool {
    for _ in 0..50_000 {
        if BUSY.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_ok() {
            return true;
        }
        core::hint::spin_loop();
    }
    false
}

pub(super) unsafe fn write(record: *const c_void) {
    if record.is_null() || DONE.swap(true, Ordering::AcqRel) || !take() {
        return;
    }
    unsafe { describe(record, false) };
}

unsafe extern "system" fn first_chance(info: *const Pointers) -> i32 {
    const CONTINUE_SEARCH: i32 = 0;
    if info.is_null() {
        return CONTINUE_SEARCH;
    }
    let record = unsafe { (*info).record };
    if record.is_null() {
        return CONTINUE_SEARCH;
    }
    let code = unsafe { (*record.cast::<Record>()).code };
    if !matches!(code, 0xC000_0005 | 0xC000_001D | 0xC000_0409 | 0xC000_00FD) {
        return CONTINUE_SEARCH;
    }
    if DONE.load(Ordering::Acquire) || FIRST_CHANCE.fetch_add(1, Ordering::AcqRel) >= FIRST_CHANCE_MOST || !take() {
        return CONTINUE_SEARCH;
    }
    unsafe { describe(record, true) };
    BUSY.store(false, Ordering::Release);
    CONTINUE_SEARCH
}

unsafe fn describe(record: *const c_void, first_chance: bool) {
    let Scratch { text, frames, name } = unsafe { &mut *SCRATCH.0.get() };
    let record = unsafe { &*record.cast::<Record>() };
    let mut out = Out { buf: &mut text[..], len: 0 };
    out.str("opencode-rune ");
    out.str(crate::updater::build_version());
    out.str(if first_chance { ": first chance: exception 0x" } else { ": fatal exception 0x" });
    out.hex(u64::from(record.code), 8);
    if matches!(record.code, 0xC000_0005 | 0xC000_0006) && record.parameters >= 2 {
        out.str(match record.information[0] {
            0 => " (read of 0x",
            1 => " (write of 0x",
            8 => " (execute of 0x",
            _ => " (access to 0x",
        });
        out.hex(record.information[1] as u64, 16);
        out.str(")");
    }
    out.str(" on thread ");
    out.dec(u64::from(unsafe { GetCurrentThreadId() }));
    out.str(" at ");
    place(&mut out, name, record.address);
    out.str("\n");
    let captured = if record.code == 0xC000_00FD {
        0
    } else {
        usize::from(unsafe { RtlCaptureStackBackTrace(0, FRAMES as u32, frames.as_mut_ptr(), core::ptr::null_mut()) })
    };
    let frames = &frames[..captured.min(FRAMES)];
    let first = frames.iter().position(|&frame| frame.cast_const() == record.address).unwrap_or(0);
    for (i, &frame) in frames.iter().skip(first).take(SHOWN).enumerate() {
        out.str(if i < 10 { "opencode-rune:   #0" } else { "opencode-rune:   #" });
        out.dec(i as u64);
        out.str(" ");
        place(&mut out, name, frame);
        out.str("\n");
    }
    let len = out.len;
    emit(&text[..len]);
}

fn emit(text: &[u8]) {
    let mut written = 0u32;
    if let Some((file, folders)) = PATHS.get() {
        let fresh = !WROTE.swap(true, Ordering::AcqRel);
        let open = || {
            unsafe {
                CreateFileW(
                    file.as_ptr(),
                    if fresh { GENERIC_WRITE } else { FILE_APPEND_DATA },
                    FILE_SHARE_READ,
                    core::ptr::null(),
                    if fresh { CREATE_ALWAYS } else { OPEN_ALWAYS },
                    FILE_ATTRIBUTE_NORMAL,
                    core::ptr::null_mut(),
                )
            }
        };
        let mut handle = open();
        if handle == INVALID_HANDLE_VALUE {
            for folder in folders {
                unsafe { CreateDirectoryW(folder.as_ptr(), core::ptr::null()) };
            }
            handle = open();
        }
        if handle != INVALID_HANDLE_VALUE && !handle.is_null() {
            unsafe {
                WriteFile(handle, text.as_ptr(), text.len() as u32, &raw mut written, core::ptr::null_mut());
                CloseHandle(handle);
            }
        }
    }
    let stderr = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
    if !stderr.is_null() && stderr != INVALID_HANDLE_VALUE {
        unsafe { WriteFile(stderr, text.as_ptr(), text.len() as u32, &raw mut written, core::ptr::null_mut()) };
    }
}