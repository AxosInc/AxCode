
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::{AXCODE_EXE, EXE, Product};

pub(crate) mod folders;
mod process;
mod receipt;
mod registry;
mod scheme;
mod shortcut;

pub use process::{close_running, running_under};
pub use receipt::{RECEIPT, has_receipt, installed_by_setup, write_receipt};
use scheme::{SchemeWrite, may_write_scheme, same_path};

pub fn default_root(p: &Product) -> Option<PathBuf> {
    Some(folders::user_programs()?.join(p.folder()))
}

pub fn other_installs(p: &Product) -> Vec<String> {
    registry::other_entries(p)
}

pub fn installed_root(p: &Product) -> Option<PathBuf> {
    registry::entry_root(p)
}

pub fn register(p: &Product, root: &Path, desktop_shortcut: bool) -> Result<Vec<String>, String> {
    let exe = ensure_exe(p, root)?;
    let workdir = folders::profile().unwrap_or_else(|| root.to_path_buf());
    rename_legacy_shortcuts(p);
    if p.official() {
        remove_legacy_rune_shortcuts(root);
    }
    let start = folders::programs().ok_or("no Start menu folder")?.join(link_name(p));
    shortcut::create(&start, &exe, p.id(), p.name(), &workdir)?;
    if desktop_shortcut {
        let desktop = folders::desktop().ok_or("no Desktop folder")?.join(link_name(p));
        shortcut::create(&desktop, &exe, p.id(), p.name(), &workdir)?;
    }
    registry::write_entry(p, root, size_kb(root))?;
    registry::write_scheme(p.scheme(), p.name(), &exe)?;
    registry::write_identity(p, root)?;
    let done = registry::hand_back_opencode().into_iter().collect();
    folders::associations_changed();
    Ok(done)
}

pub fn refresh(p: &Product, root: &Path) -> Result<Vec<String>, String> {
    if !registry::entry_root(p).is_some_and(|r| same_path(&r, root)) {
        return Ok(Vec::new());
    }
    ensure_exe(p, root)?;
    rename_legacy_shortcuts(p);
    registry::write_entry(p, root, size_kb(root))?;
    registry::write_identity(p, root)?;
    let done: Vec<String> = registry::hand_back_opencode().into_iter().collect();
    if !done.is_empty() {
        folders::associations_changed();
    }
    Ok(done)
}

pub fn settle_identity(p: &Product, root: &Path) -> Identity {
    if registry::entry_root(p).is_some_and(|r| same_path(&r, root)) {
        return Identity::Installed;
    }
    Identity::Copy
}

pub fn repair_scheme(p: &Product, root: &Path) -> Option<String> {
    let exe = ensure_exe(p, root).ok()?;
    let running = std::env::current_exe().ok();
    let dirs_root = std::env::var_os("RUNE_DIRS_ROOT");
    let entry_root = registry::entry_root(p);
    let command = registry::scheme_command(p.scheme());
    let write = SchemeWrite {
        exe_name: running.as_deref().and_then(Path::file_name),
        dirs_root: dirs_root.as_deref(),
        entry_root: entry_root.as_deref(),
        root,
        exe_present: exe.is_file(),
        command: command.as_deref(),
    };
    if !may_write_scheme(&write) {
        return None;
    }
    registry::write_scheme(p.scheme(), p.name(), &exe).ok()?;
    folders::associations_changed();
    Some(format!("pointed {}:// at {}", p.scheme(), exe.display()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Identity {
    Installed,
    Copy,
}

pub fn unregister(p: &Product, root: &Path) -> Vec<String> {
    let mut done = Vec::new();
    let exe = root.join(p.exe());
    let exe_alt = root.join(EXE);
    let links = [folders::programs(), folders::desktop(), folders::taskbar_pins()];
    for link in links.into_iter().flatten().map(|dir| dir.join(link_name(p))) {
        let ours = shortcut::target_of(&link).is_some_and(|t| same_path(&t, &exe) || same_path(&t, &exe_alt));
        if ours && std::fs::remove_file(&link).is_ok() {
            done.push(format!("removed {}", link.display()));
        }
    }
    done.extend(registry::remove_entry(p));
    done.extend(registry::remove_scheme_if_ours(p.scheme(), root));
    done.extend(registry::hand_back_opencode());
    done.extend(registry::remove_identity(p));
    if clear_notifications(p) {
        done.push(format!("cleared {}'s notifications from the notification center", p.id()));
    }
    folders::associations_changed();
    done
}

fn clear_notifications(p: &Product) -> bool {
    use windows::UI::Notifications::ToastNotificationManager;
    let id = windows::core::HSTRING::from(p.id());
    ToastNotificationManager::History().and_then(|h| h.ClearWithId(&id)).is_ok()
}

pub fn remove_dir(dir: &Path) -> bool {
    for _ in 0..40 {
        if std::fs::remove_dir_all(dir).is_ok() || !dir.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
}

fn link_name(p: &Product) -> String {
    format!("{}.lnk", p.name())
}

/// The installed payload always carries `opencode-desktop.exe`. The official build launches as
/// `AxCode.exe` so Electron's pins, shortcuts and protocol handler keep resolving after takeover;
/// a hardlink gives it the same binary under the name the old install used.
fn ensure_exe(p: &Product, root: &Path) -> Result<PathBuf, String> {
    let source = root.join(EXE);
    if !source.is_file() {
        return Err(format!("{} has no {EXE}", root.display()));
    }
    let target = root.join(p.exe());
    if same_path(&source, &target) {
        return Ok(target);
    }
    if target.is_file() && same_file(&source, &target) {
        return Ok(target);
    }
    if target.exists() {
        // A stale target is the old Electron binary on takeover, or the previous Rune binary
        // after an in-place update. Replace it so the launch name resolves to the current build.
        std::fs::remove_file(&target).map_err(|e| format!("replace {}: {e}", target.display()))?;
    }
    if std::fs::hard_link(&source, &target).is_err() {
        std::fs::copy(&source, &target).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    Ok(target)
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};
    let (Ok(a), Ok(b)) = (std::fs::File::open(a), std::fs::File::open(b)) else {
        return false;
    };
    let info = |f: &std::fs::File| {
        let mut out = BY_HANDLE_FILE_INFORMATION::default();
        unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut out) }.is_ok().then_some(out)
    };
    match (info(&a), info(&b)) {
        (Some(a), Some(b)) => {
            a.dwVolumeSerialNumber == b.dwVolumeSerialNumber && a.nFileIndexHigh == b.nFileIndexHigh && a.nFileIndexLow == b.nFileIndexLow
        }
        _ => false,
    }
}

fn remove_legacy_rune_shortcuts(root: &Path) {
    const LEGACY: &[&str] = &["OpenCode Infinite (Rune).lnk", "OpenCode Rune.lnk", "OpenCode Infinite.lnk", "OpenCode.lnk"];
    for dir in [folders::programs(), folders::desktop(), folders::taskbar_pins()].into_iter().flatten() {
        for name in LEGACY {
            let link = dir.join(name);
            if !link.is_file() {
                continue;
            }
            // Old Rune installs live in their own folder, so match the binary name rather than
            // only the root we are taking over; unrelated OpenCode shortcuts stay untouched.
            let ours = shortcut::target_of(&link).is_some_and(|t| {
                same_path(&t, &root.join(EXE))
                    || same_path(&t, &root.join(AXCODE_EXE))
                    || t.file_name().is_some_and(|n| n.eq_ignore_ascii_case(EXE) || n.eq_ignore_ascii_case(AXCODE_EXE))
            });
            if ours {
                std::fs::remove_file(&link).ok();
            }
        }
    }
}

fn rename_legacy_shortcuts(p: &Product) {
    let legacy = p.name().replace(" Infinite", "");
    if legacy == p.name() {
        return;
    }
    for dir in [folders::programs(), folders::desktop()].into_iter().flatten() {
        let old = dir.join(format!("{legacy}.lnk"));
        if !old.is_file() {
            continue;
        }
        let new = dir.join(link_name(p));
        if new.exists() {
            std::fs::remove_file(&old).ok();
        } else {
            std::fs::rename(&old, &new).ok();
        }
    }
}

fn size_kb(root: &Path) -> u32 {
    fn walk(dir: &Path) -> u64 {
        std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => walk(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        }).sum()
    }
    u32::try_from(walk(root) / 1024).unwrap_or(u32::MAX)
}