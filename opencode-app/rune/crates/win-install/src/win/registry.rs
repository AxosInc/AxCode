
use std::path::{Path, PathBuf};

use windows_registry::CURRENT_USER;

use crate::product::{FAMILY, AXCODE_GUID};
use crate::{AXCODE_EXE, EXE, OPENCODE_SCHEME, Product};

pub const NOTIFICATION_ICON: &str = "notification-icon.png";

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

fn entry_key(p: &Product) -> String {
    format!(r"{UNINSTALL}\{}", p.uninstall_id())
}

pub fn write_entry(p: &Product, root: &Path, size_kb: u32) -> Result<(), String> {
    let key_name = entry_key(p);
    // The official build replaces Electron's entry in place under the same GUID; drop the old
    // string values (Comments, HelpLink, Readme, URLUpdateInfo) so no stale Electron metadata stays.
    if p.official() {
        // Replace Electron's entry in place when it shares this GUID; beta keeps its own id.
        if key_name.ends_with(AXCODE_GUID) && CURRENT_USER.open(&key_name).is_ok() {
            let _ = CURRENT_USER.remove_tree(&key_name);
        }
        // Remove the standalone Rune entry from earlier 2.63 installs so Apps & features lists one app.
        let legacy = format!(r"{UNINSTALL}\{FAMILY}");
        if CURRENT_USER.open(&legacy).is_ok() {
            let _ = CURRENT_USER.remove_tree(&legacy);
        }
    }
    let key = CURRENT_USER.create(&key_name).map_err(|e| format!("uninstall entry: {e}"))?;
    let exe = root.join(p.exe());
    let exe = exe.to_string_lossy();
    let strings = [
        ("DisplayName", p.name().to_owned()),
        ("DisplayVersion", p.version().to_owned()),
        ("DisplayIcon", format!("{exe},0")),
        ("Publisher", p.publisher().to_owned()),
        ("InstallLocation", root.to_string_lossy().into_owned()),
        ("UninstallString", format!("\"{exe}\" --uninstall")),
        ("QuietUninstallString", format!("\"{exe}\" --uninstall --quiet")),
        ("URLInfoAbout", p.homepage().to_owned()),
    ];
    for (name, value) in strings {
        key.set_string(name, value).map_err(|e| format!("uninstall entry {name}: {e}"))?;
    }
    for (name, value) in [("NoModify", 1), ("NoRepair", 1), ("EstimatedSize", size_kb)] {
        key.set_u32(name, value).map_err(|e| format!("uninstall entry {name}: {e}"))?;
    }
    Ok(())
}

pub fn other_entries(p: &Product) -> Vec<String> {
    let family = p.family();
    let Ok(key) = CURRENT_USER.open(UNINSTALL) else { return Vec::new() };
    let Ok(names) = key.keys() else { return Vec::new() };
    names.filter(|name| name != p.id() && (name == family || name.starts_with(&format!("{family}.")))).collect()
}

pub fn entry_at(root: &Path) -> bool {
    let Ok(key) = CURRENT_USER.open(UNINSTALL) else { return false };
    let Ok(names) = key.keys() else { return false };
    names
        .filter(|name| name == FAMILY || name == AXCODE_GUID || name.starts_with(&format!("{FAMILY}.")))
        .any(|name| key.open(&name).and_then(|entry| entry.get_string("InstallLocation")).is_ok_and(|location| super::scheme::same_path(Path::new(&location), root)))
}

pub fn entry_root(p: &Product) -> Option<PathBuf> {
    let location = CURRENT_USER.open(entry_key(p)).ok()?.get_string("InstallLocation").ok()?;
    (!location.is_empty()).then(|| PathBuf::from(location))
}

pub fn remove_entry(p: &Product) -> Option<String> {
    let key = entry_key(p);
    CURRENT_USER.open(&key).ok()?;
    CURRENT_USER.remove_tree(&key).ok().map(|()| format!("removed HKCU\\{key}"))
}

pub fn write_scheme(scheme: &str, name: &str, exe: &Path) -> Result<(), String> {
    let exe = exe.to_string_lossy();
    let key = CURRENT_USER.create(format!(r"Software\Classes\{scheme}")).map_err(|e| format!("{scheme}: {e}"))?;
    let err = |e: windows::core::Error| format!("{scheme}: {e}");
    key.set_string("", format!("URL:{name}")).map_err(err)?;
    key.set_string("URL Protocol", "").map_err(err)?;
    key.create("DefaultIcon").and_then(|k| k.set_string("", format!("\"{exe}\",0"))).map_err(err)?;
    key.create(r"shell\open\command").and_then(|k| k.set_string("", format!("\"{exe}\" \"%1\""))).map_err(err)?;
    Ok(())
}

pub fn scheme_command(scheme: &str) -> Option<String> {
    let key = CURRENT_USER.open(format!(r"Software\Classes\{scheme}")).ok()?;
    key.get_string("URL Protocol").ok()?;
    key.open(r"shell\open\command").and_then(|k| k.get_string("")).ok()
}

pub fn remove_scheme_if_ours(scheme: &str, root: &Path) -> Option<String> {
    let path = format!(r"Software\Classes\{scheme}");
    let command = CURRENT_USER.open(format!(r"{path}\shell\open\command")).ok()?.get_string("").ok()?;
    let root = root.to_string_lossy().trim_end_matches('\\').to_lowercase();
    if !command.to_lowercase().trim_start_matches('"').starts_with(&format!("{root}\\")) {
        return None;
    }
    CURRENT_USER.remove_tree(&path).ok().map(|()| format!("removed HKCU\\{path}"))
}

pub fn write_identity(p: &Product, root: &Path) -> Result<(), String> {
    let key = CURRENT_USER.create(identity_key(p)).map_err(|e| format!("notification identity: {e}"))?;
    key.set_string("DisplayName", p.name()).map_err(|e| format!("notification identity name: {e}"))?;
    let icon = root.join(NOTIFICATION_ICON);
    if icon.is_file() {
        key.set_string("IconUri", icon.to_string_lossy()).map_err(|e| format!("notification identity icon: {e}"))?;
    } else {
        key.remove_value("IconUri").ok();
    }
    Ok(())
}


fn identity_key(p: &Product) -> String {
    format!(r"Software\Classes\AppUserModelId\{}", p.id())
}

pub fn hand_back_opencode() -> Option<String> {
    let path = format!(r"Software\Classes\{OPENCODE_SCHEME}");
    let command = CURRENT_USER.open(format!(r"{path}\shell\open\command")).ok()?.get_string("").ok()?;
    let program = PathBuf::from(command.trim_start().trim_start_matches('"').split('"').next().unwrap_or_default().trim());
    let ours = program.file_name().is_some_and(|n| {
        let n = n.to_string_lossy();
        n.eq_ignore_ascii_case(EXE) || n.eq_ignore_ascii_case(AXCODE_EXE)
    });
    if !ours && program.is_file() {
        return None;
    }
    CURRENT_USER.remove_tree(&path).ok()?;
    let Some(official) = opencode_desktop() else { return Some(format!("removed HKCU\\{path} (it started {})", program.display())) };
    let key = CURRENT_USER.create(&path).ok()?;
    let written = key.set_string("", format!("URL:{OPENCODE_SCHEME}")).is_ok()
        && key.set_string("URL Protocol", "").is_ok()
        && key.create(r"shell\open\command").and_then(|k| k.set_string("", format!("\"{}\" \"%1\"", official.display()))).is_ok();
    Some(if written { format!("handed HKCU\\{path} back to {} (it started {})", official.display(), program.display()) } else { format!("removed HKCU\\{path}; couldn't point it at {}", official.display()) })
}

fn opencode_desktop() -> Option<PathBuf> {
    let uninstall = CURRENT_USER.open(UNINSTALL).ok()?;
    let rank = |exe: &Path| match exe.file_name().map(|n| n.to_string_lossy().to_lowercase()).as_deref() {
        Some("opencode.exe") => Some(0),
        Some("opencode beta.exe") => Some(1),
        Some("opencode dev.exe") => Some(2),
        _ => None,
    };
    uninstall
        .keys()
        .ok()?
        .filter_map(|name| uninstall.open(&name).ok()?.get_string("DisplayIcon").ok())
        .map(|icon| PathBuf::from(icon.trim().trim_matches('"').rsplit_once(',').map_or(icon.trim(), |(path, _)| path).trim_matches('"')))
        .filter(|exe| exe.is_file())
        .filter_map(|exe| Some((rank(&exe)?, exe)))
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, exe)| exe)
}

pub fn remove_identity(p: &Product) -> Vec<String> {
    [
        format!(r"Software\Classes\AppUserModelId\{}", p.id()),
        format!(r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\{}", p.id()),
    ]
    .into_iter()
    .filter(|key| CURRENT_USER.open(key).is_ok() && CURRENT_USER.remove_tree(key).is_ok())
    .map(|key| format!("removed HKCU\\{key}"))
    .collect()
}