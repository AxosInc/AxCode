
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
    SE_FILE_OBJECT, SetSecurityInfo,
};
use windows::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, EqualSid, GetSecurityDescriptorDacl, GetTokenInformation,
    OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateDirectoryW, CreateFileW, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    GetFileInformationByHandle, OPEN_EXISTING, READ_CONTROL, WRITE_DAC,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{PCWSTR, PWSTR};

#[allow(unsafe_code)]
pub(crate) fn private_short_dir() -> std::io::Result<PathBuf> {
    let user = UserSid::current()?;
    let root = std::env::var_os("ProgramData").map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from);
    let parent = root.join("opencode-browser");
    std::fs::create_dir_all(&parent)?;
    refuse_reparse(&parent)?;
    let digest = Sha256::digest(user.text.as_bytes());
    let dir = parent.join(digest[..8].iter().map(|b| format!("{b:02x}")).collect::<String>());

    let sddl = wide(&format!("O:{0}D:P(A;OICI;FA;;;{0})(A;OICI;FA;;;SY)", user.text));
    let mut sd = PSECURITY_DESCRIPTOR::default();
    unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(PCWSTR(sddl.as_ptr()), SDDL_REVISION_1, &mut sd, None) }
        .map_err(std::io::Error::other)?;
    let result = create_or_adopt(&dir, &user, sd);
    unsafe {
        let _ = LocalFree(Some(HLOCAL(sd.0)));
    }
    result.map(|()| dir)
}

#[allow(unsafe_code)]
fn create_or_adopt(dir: &Path, user: &UserSid, sd: PSECURITY_DESCRIPTOR) -> std::io::Result<()> {
    let path = wide_path(dir);
    let attrs = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: false.into(),
    };
    match unsafe { CreateDirectoryW(PCWSTR(path.as_ptr()), Some(&attrs)) } {
        Ok(()) => return Ok(()),
        Err(e) if e.code() != ERROR_ALREADY_EXISTS.to_hresult() => return Err(std::io::Error::other(e)),
        Err(_) => {}
    }
    let handle = Handle(
        unsafe {
            CreateFileW(
                PCWSTR(path.as_ptr()),
                (READ_CONTROL | WRITE_DAC).0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                None,
            )
        }
        .map_err(std::io::Error::other)?,
    );
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(handle.0, &mut info) }.map_err(std::io::Error::other)?;
    if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        return Err(denied("the private socket folder is a reparse point"));
    }
    let mut owner = PSID::default();
    let mut owner_sd = PSECURITY_DESCRIPTOR::default();
    let rc = unsafe {
        GetSecurityInfo(handle.0, SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION, Some(&mut owner), None, None, None, Some(&mut owner_sd))
    };
    if rc.0 != 0 {
        return Err(std::io::Error::from_raw_os_error(rc.0 as i32));
    }
    let ours = unsafe { EqualSid(owner, user.sid()) }.is_ok();
    unsafe {
        let _ = LocalFree(Some(HLOCAL(owner_sd.0)));
    }
    if !ours {
        return Err(denied("the private socket folder belongs to another user"));
    }
    let mut present = false.into();
    let mut defaulted = false.into();
    let mut dacl: *mut ACL = std::ptr::null_mut();
    unsafe { GetSecurityDescriptorDacl(sd, &mut present, &mut dacl, &mut defaulted) }.map_err(std::io::Error::other)?;
    let rc = unsafe {
        SetSecurityInfo(handle.0, SE_FILE_OBJECT, DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION, None, None, Some(dacl), None)
    };
    if rc.0 != 0 {
        return Err(std::io::Error::from_raw_os_error(rc.0 as i32));
    }
    Ok(())
}

fn refuse_reparse(path: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() || crate::installer::is_reparse_or_symlink(path) {
        return Err(denied("the socket folder's parent is a reparse point"));
    }
    Ok(())
}

fn denied(msg: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::PermissionDenied, msg)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn wide_path(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain(Some(0)).collect()
}

struct Handle(HANDLE);

impl Drop for Handle {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

struct UserSid {
    token_user: Vec<u8>,
    text: String,
}

impl UserSid {
    #[allow(unsafe_code)]
    fn current() -> std::io::Result<Self> {
        let mut token = HANDLE::default();
        unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.map_err(std::io::Error::other)?;
        let token = Handle(token);
        let mut len = 0u32;
        let _ = unsafe { GetTokenInformation(token.0, TokenUser, None, 0, &mut len) };
        let mut token_user = vec![0u8; len as usize];
        unsafe { GetTokenInformation(token.0, TokenUser, Some(token_user.as_mut_ptr().cast()), len, &mut len) }
            .map_err(std::io::Error::other)?;
        let sid = unsafe { (*token_user.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        let mut text = PWSTR::null();
        unsafe { ConvertSidToStringSidW(sid, &mut text) }.map_err(std::io::Error::other)?;
        let s = unsafe { text.to_string() }.map_err(std::io::Error::other)?;
        unsafe {
            let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        }
        Ok(Self { token_user, text: s })
    }

    #[allow(unsafe_code)]
    fn sid(&self) -> PSID {
        unsafe { (*self.token_user.as_ptr().cast::<TOKEN_USER>()).User.Sid }
    }
}