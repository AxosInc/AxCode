
use std::ffi::OsString;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::Launcher;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Default)]
pub struct Win;

impl Launcher for Win {
    fn installed(&self, apps: &[&'static str]) -> Vec<&'static str> {
        apps.iter().copied().filter(|app| resolve(app, |k| std::env::var_os(k)).is_some()).collect()
    }

    fn open(&self, path: &str, app: Option<&str>) -> Result<(), String> {
        let verified = browser_policy::verify_local_path(path).map_err(|e| e.to_string())?;
        let clean = verified.path;
        let dir = if verified.is_dir {
            PathBuf::from(&clean)
        } else {
            Path::new(&clean).parent().unwrap_or_else(|| Path::new(&clean)).to_path_buf()
        };
        match app {
            None => {
                if !verified.is_dir || browser_policy::is_clsid_folder_name(&clean) {
                    return self.reveal(&clean);
                }
                if harness_log::record("openIn", &[("path", &clean)]) {
                    return Ok(());
                }
                if rune::is_headless() {
                    return Ok(());
                }
                start(Command::new("explorer.exe").arg(&clean))
            }
            Some(app) => {
                let exe = resolve(app, |k| std::env::var_os(k)).ok_or_else(|| format!("{app} isn't installed"))?;
                if harness_log::record("openIn", &[("path", &clean), ("app", app)]) {
                    return Ok(());
                }
                if is_powershell(&exe) {
                    if rune::is_headless() {
                        return Ok(());
                    }
                    return powershell(&exe, &dir);
                }
                if is_terminal(&exe) {
                    if rune::is_headless() {
                        return Ok(());
                    }
                    return start(Command::new(exe).args(["-w", "new", "-d", "."]).current_dir(&dir));
                }
                if rune::is_headless() {
                    return Ok(());
                }
                start(Command::new(exe).arg(&clean))
            }
        }
    }

    fn reveal(&self, path: &str) -> Result<(), String> {
        let verified = browser_policy::verify_local_path(path).map_err(|e| e.to_string())?;
        if harness_log::record("reveal", &[("path", &verified.path)]) {
            return Ok(());
        }
        if rune::is_headless() {
            return Ok(());
        }
        harness_log::reveal(&verified.path).map(|_| ()).map_err(|e| e.to_string())
    }
}

fn is_terminal(exe: &Path) -> bool {
    exe.file_stem().is_some_and(|s| s.eq_ignore_ascii_case("wt"))
}

#[allow(unsafe_code)]
pub(crate) fn open_app_uri(uri: &str) -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    if !browser_policy::is_strict_rfc3986_uri(uri) {
        return false;
    }
    let verb: Vec<u16> = OsStr::new("open").encode_wide().chain([0]).collect();
    let target: Vec<u16> = OsStr::new(uri).encode_wide().chain([0]).collect();
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_FLAG_NO_UI;
    info.lpVerb = verb.as_ptr();
    info.lpFile = target.as_ptr();
    info.nShow = SW_SHOWNORMAL;
    unsafe { ShellExecuteExW(&mut info) != 0 }
}

fn start(cmd: &mut Command) -> Result<(), String> {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ()).map_err(|e| e.to_string())
}

fn is_powershell(exe: &Path) -> bool {
    exe.file_stem().is_some_and(|s| s.eq_ignore_ascii_case("powershell") || s.eq_ignore_ascii_case("pwsh"))
}

fn powershell(exe: &Path, dir: &Path) -> Result<(), String> {
    let status = Command::new("cmd.exe")
        .args(["/d", "/c", "start", ""])
        .arg(exe)
        .arg("-NoExit")
        .current_dir(dir)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(format!("start exited with {status}")) }
}

fn resolve(app: &str, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let found = where_is(app);
    let ext = |p: &Path, e: &str| p.extension().is_some_and(|x| x.eq_ignore_ascii_case(e));
    if let Some(exe) = found.iter().find(|p| ext(p, "exe")) {
        return Some(exe.clone());
    }
    for file in &found {
        let shims = if ext(file, "cmd") || ext(file, "bat") {
            vec![file.clone()]
        } else if file.extension().is_none() {
            vec![file.with_extension("cmd"), file.with_extension("bat")]
        } else {
            vec![]
        };
        if let Some(exe) = shims.iter().filter(|s| s.exists()).find_map(|s| from_shim(s)) {
            return Some(exe);
        }
    }
    if let Some(exe) = named_like(app, &found) {
        return Some(exe);
    }
    installed_at(app, var).or_else(|| found.into_iter().find(|p| ext(p, "exe")))
}

fn where_is(app: &str) -> Vec<PathBuf> {
    let exts: Vec<String> = std::env::var_os("PATHEXT")
        .map(|v| v.to_string_lossy().split(';').filter(|e| !e.is_empty()).map(str::to_lowercase).collect())
        .unwrap_or_else(|| [".com", ".exe", ".bat", ".cmd"].map(String::from).to_vec());
    let Some(path) = std::env::var_os("PATH") else { return vec![] };
    let named = Path::new(app).extension().is_some();
    let lower = app.to_lowercase();
    std::env::split_paths(&path)
        .flat_map(|dir| {
            let names = files_like(&dir, app);
            let wanted = named.then(|| lower.clone()).into_iter().chain(exts.iter().map(|e| format!("{lower}{e}")));
            wanted.filter_map(|w| names.iter().find(|n| n.to_lowercase() == w).map(|n| dir.join(n))).collect::<Vec<_>>()
        })
        .collect()
}

#[allow(unsafe_code)]
fn files_like(dir: &Path, app: &str) -> Vec<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FIND_FIRST_EX_LARGE_FETCH, FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
        WIN32_FIND_DATAW,
    };
    let pattern: Vec<u16> = dir.join(format!("{app}*")).as_os_str().encode_wide().chain([0]).collect();
    let mut out = Vec::new();
    unsafe {
        let mut data: WIN32_FIND_DATAW = std::mem::zeroed();
        let find = FindFirstFileExW(pattern.as_ptr(), FindExInfoBasic, (&raw mut data).cast(), FindExSearchNameMatch, std::ptr::null(), FIND_FIRST_EX_LARGE_FETCH);
        if find == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            return out;
        }
        loop {
            if data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
                let len = data.cFileName.iter().position(|&c| c == 0).unwrap_or(data.cFileName.len());
                out.push(String::from_utf16_lossy(&data.cFileName[..len]));
            }
            if FindNextFileW(find, &mut data) == 0 {
                break;
            }
        }
        FindClose(find);
    }
    out
}

fn from_shim(shim: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(shim).ok()?;
    let base = shim.parent()?;
    text.split('"').map(str::trim).filter(|t| t.to_ascii_lowercase().contains(".exe")).find_map(|token| {
        let lower = token.to_ascii_lowercase();
        if let Some(at) = lower.find("%~dp0") {
            let resolved = token[at + 5..]
                .split(['\\', '/'])
                .filter(|p| !p.is_empty() && *p != ".")
                .fold(base.to_path_buf(), |dir, part| {
                    if part == ".." { dir.parent().map(Path::to_path_buf).unwrap_or(dir) } else { dir.join(part) }
                });
            if resolved.exists() {
                return Some(resolved);
            }
        }
        let path = PathBuf::from(token);
        path.exists().then_some(path)
    })
}

fn named_like(app: &str, found: &[PathBuf]) -> Option<PathBuf> {
    let key = squash(app);
    if key.is_empty() {
        return None;
    }
    found.iter().flat_map(|f| f.ancestors().skip(1).take(3)).find_map(|dir| {
        std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
            p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"))
                && p.file_stem().is_some_and(|s| {
                    let name = squash(&s.to_string_lossy());
                    !name.is_empty() && (name.contains(&key) || key.contains(&name))
                })
        })
    })
}

fn squash(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

fn installed_at(app: &str, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let under = |root: &str, rel: &str| var(root).map(|r| PathBuf::from(r).join(rel));
    let candidates = match app {
        "code" => vec![under("LOCALAPPDATA", r"Programs\Microsoft VS Code\Code.exe"), under("ProgramFiles", r"Microsoft VS Code\Code.exe")],
        "cursor" => vec![under("LOCALAPPDATA", r"Programs\cursor\Cursor.exe"), under("ProgramFiles", r"Cursor\Cursor.exe")],
        "zed" => vec![under("LOCALAPPDATA", r"Programs\Zed\Zed.exe"), under("ProgramFiles", r"Zed\Zed.exe")],
        "powershell" => vec![under("SystemRoot", r"System32\WindowsPowerShell\v1.0\powershell.exe")],
        "pwsh" => vec![under("ProgramFiles", r"PowerShell\7\pwsh.exe"), under("LOCALAPPDATA", r"Microsoft\powershell\pwsh.exe")],
        "wt" => vec![under("LOCALAPPDATA", r"Microsoft\WindowsApps\wt.exe")],
        "Sublime Text" => vec![under("ProgramFiles", r"Sublime Text\sublime_text.exe"), under("ProgramFiles", r"Sublime Text 3\sublime_text.exe")],
        _ => vec![],
    };
    candidates.into_iter().flatten().find(|p| p.exists())
}