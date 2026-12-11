#![allow(unsafe_code)]

use std::path::PathBuf;

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_LocalAppData, FOLDERID_Profile, FOLDERID_ProgramFiles, FOLDERID_Programs,
    FOLDERID_RoamingAppData, FOLDERID_UserProgramFiles, FOLDERID_Windows, KF_FLAG_DEFAULT, KF_FLAG_DONT_VERIFY, KNOWN_FOLDER_FLAG,
    SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, SHGetKnownFolderPath,
};
use windows::core::GUID;

fn known_with(id: &GUID, flags: KNOWN_FOLDER_FLAG) -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(id, flags, None).ok()?;
        let out = path.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(path.0 as *const _));
        out
    }
}

fn known(id: &GUID) -> Option<PathBuf> {
    known_with(id, KF_FLAG_DEFAULT)
}

fn known_unverified(id: &GUID) -> Option<PathBuf> {
    known_with(id, KF_FLAG_DONT_VERIFY)
}

fn env_dir(name: &str) -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os(name)?);
    dir.is_absolute().then_some(dir)
}

pub fn user_programs() -> Option<PathBuf> {
    known_unverified(&FOLDERID_UserProgramFiles)
        .or_else(|| known_unverified(&FOLDERID_LocalAppData).map(|dir| dir.join("Programs")))
        .or_else(|| env_dir("LOCALAPPDATA").map(|dir| dir.join("Programs")))
        .or_else(|| known_unverified(&FOLDERID_Profile).map(|dir| dir.join(r"AppData\Local\Programs")))
        .or_else(|| env_dir("USERPROFILE").map(|dir| dir.join(r"AppData\Local\Programs")))
}

pub fn programs() -> Option<PathBuf> {
    known(&FOLDERID_Programs)
}

pub fn desktop() -> Option<PathBuf> {
    known(&FOLDERID_Desktop)
}

pub fn documents() -> Option<PathBuf> {
    known(&FOLDERID_Documents)
}

pub fn downloads() -> Option<PathBuf> {
    known(&FOLDERID_Downloads)
}

pub fn profile() -> Option<PathBuf> {
    known(&FOLDERID_Profile)
}

pub fn taskbar_pins() -> Option<PathBuf> {
    Some(known(&FOLDERID_RoamingAppData)?.join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"))
}

pub fn local_app_data() -> Option<PathBuf> {
    known(&FOLDERID_LocalAppData)
}

pub fn roaming_app_data() -> Option<PathBuf> {
    known(&FOLDERID_RoamingAppData)
}

pub fn protected_folders() -> Vec<PathBuf> {
    let user_programs = known_unverified(&FOLDERID_UserProgramFiles)
        .or_else(|| known_unverified(&FOLDERID_LocalAppData).map(|dir| dir.join("Programs")));
    [
        &FOLDERID_Profile,
        &FOLDERID_LocalAppData,
        &FOLDERID_RoamingAppData,
        &FOLDERID_ProgramFiles,
        &FOLDERID_Windows,
        &FOLDERID_Desktop,
        &FOLDERID_Documents,
        &FOLDERID_Downloads,
        &FOLDERID_Programs,
    ]
    .into_iter()
    .filter_map(known_unverified)
    .chain(user_programs)
    .collect()
}

pub fn associations_changed() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}