
use std::ffi::OsStr;
use std::path::Path;

use crate::{AXCODE_EXE, EXE};

#[derive(Clone, Copy, Debug)]
pub struct SchemeWrite<'a> {
    pub exe_name: Option<&'a OsStr>,
    pub dirs_root: Option<&'a OsStr>,
    pub entry_root: Option<&'a Path>,
    pub root: &'a Path,
    pub exe_present: bool,
    pub command: Option<&'a str>,
}

pub fn may_write_scheme(w: &SchemeWrite) -> bool {
    w.exe_name.is_some_and(|n| n.eq_ignore_ascii_case(EXE) || n.eq_ignore_ascii_case(AXCODE_EXE))
        && w.dirs_root.is_none()
        && w.entry_root.is_some_and(|r| same_path(r, w.root))
        && w.exe_present
        && w.command.is_none_or(|c| !command_is_current(c, &w.root.join(EXE)) && !command_is_current(c, &w.root.join(AXCODE_EXE)))
}

pub fn command_is_current(command: &str, exe: &Path) -> bool {
    let Some((program, args)) = command.strip_prefix('"').and_then(|rest| rest.split_once('"')) else { return false };
    same_path(Path::new(program), exe) && args == " \"%1\""
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
    norm(a) == norm(b)
}