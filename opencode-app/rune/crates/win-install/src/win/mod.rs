
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::{EXE, Product};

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
    let exe = root.join(EXE);
    if !exe.is_file() {
        return Err(format!("{} has no {EXE}", root.display()));
    }
    let workdir = folders::profile().unwrap_or_else(|| root.to_path_buf());
    rename_legacy_shortcuts(p);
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
    let exe = root.join(EXE);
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
    let exe = root.join(EXE);
    let links = [folders::programs(), folders::desktop(), folders::taskbar_pins()];
    for link in links.into_iter().flatten().map(|dir| dir.join(link_name(p))) {
        let ours = shortcut::target_of(&link).is_some_and(|t| same_path(&t, &exe));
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