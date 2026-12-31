#![allow(unsafe_code)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW,
    TerminateProcess,
};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE};
use windows::core::{BOOL, PWSTR};

// Sidecar/helper images the app may have started from its install folder or app data.
// Renaming the install folder or replacing a locked binary fails while any of them run.
const HELPER_IMAGES: &[&str] = &["opencode-cli.exe", "axcode-cli.exe", "axcode-sidecar.exe", "opencode-desktop.exe", "opencode-desktop-thin.exe", "AxCode.exe", "Uninstall AxCode.exe"];

fn normalized(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

fn under(path: &str, prefix: &str) -> bool {
    path == prefix || path.strip_prefix(prefix).is_some_and(|rest| rest.starts_with('\\'))
}

fn app_data_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(root) = std::env::var_os("RUNE_DIRS_ROOT").filter(|v| !v.is_empty()) {
        for sub in ["data", "state", "cache", "config"] {
            roots.push(PathBuf::from(&root).join(sub).join("rune-opencode"));
        }
    }
    for key in ["APPDATA", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(key).filter(|v| !v.is_empty()) {
            let base = PathBuf::from(base);
            for name in [
                "ai.axcode.desktop",
                "ai.axcode.desktop.beta",
                "ai.axcode.desktop.dev",
                "rune-opencode",
                "rune-opencode.debug",
                "rune-opencode.stable",
                "rune-opencode.beta",
            ] {
                roots.push(base.join(name));
            }
        }
    }
    roots
}

fn target_pids(root: &Path, include_helpers: bool) -> Vec<u32> {
    let root_prefix = normalized(root);
    let data_prefixes: Vec<String> = app_data_roots().iter().map(|p| normalized(p)).collect();
    let me = unsafe { GetCurrentProcessId() };
    let mut found = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut entry).is_ok();
        while more {
            let pid = entry.th32ProcessID;
            if pid != me
                && let Some(image) = image(pid)
            {
                let lower = image.replace('/', "\\").to_lowercase();
                let helper = include_helpers
                    && Path::new(&lower)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| HELPER_IMAGES.iter().any(|h| h.eq_ignore_ascii_case(n)));
                if under(&lower, &root_prefix) || (helper && data_prefixes.iter().any(|p| under(&lower, p))) {
                    found.push(pid);
                }
            }
            more = Process32NextW(snap, &mut entry).is_ok();
        }
        _ = CloseHandle(snap);
    }
    found
}

pub fn running_under(root: &Path) -> Vec<u32> {
    target_pids(root, false)
}

fn image(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        _ = CloseHandle(process);
        ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

fn terminate(pid: u32) {
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            _ = TerminateProcess(process, 1);
            _ = CloseHandle(process);
        }
    }
}

pub fn close_running(root: &Path, grace: Duration) -> bool {
    let pids = target_pids(root, true);
    if pids.is_empty() {
        return true;
    }
    let windowed: Vec<u32> = windows_of(&pids)
        .into_iter()
        .filter_map(|hwnd| {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            (pid != 0).then_some(pid)
        })
        .collect();
    for hwnd in windows_of(&pids) {
        _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
    // Helpers (staged CLI, sidecar) have no window to close; stop them now so the
    // install folder can be renamed as soon as the windowed app exits.
    for pid in &pids {
        if !windowed.contains(pid) {
            terminate(*pid);
        }
    }
    let deadline = Instant::now() + grace;
    while Instant::now() < deadline {
        if target_pids(root, true).is_empty() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    for pid in target_pids(root, true) {
        terminate(pid);
    }
    for _ in 0..30 {
        if target_pids(root, true).is_empty() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    target_pids(root, true).is_empty()
}

fn windows_of(pids: &[u32]) -> Vec<HWND> {
    struct Walk<'a> {
        pids: &'a [u32],
        found: Vec<HWND>,
    }
    unsafe extern "system" fn each(hwnd: HWND, walk: LPARAM) -> BOOL {
        unsafe {
            let walk = &mut *(walk.0 as *mut Walk);
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid());
            if walk.pids.contains(&pid) && IsWindowVisible(hwnd).as_bool() && !owned {
                walk.found.push(hwnd);
            }
            BOOL(1)
        }
    }
    let mut walk = Walk { pids, found: Vec::new() };
    _ = unsafe { EnumWindows(Some(each), LPARAM(&mut walk as *mut Walk as isize)) };
    walk.found
}
