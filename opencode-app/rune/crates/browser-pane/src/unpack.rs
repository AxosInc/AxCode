
use std::collections::HashSet;
use std::fs::{DirBuilder, OpenOptions};
use std::io::{Read, Write};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use crate::download::Cut;
use crate::installer::{ENGINE_BUNDLE_NAME, Fault, err_write};

const MAX_WINDOW_LOG: u32 = 23;

pub(crate) enum UnpackError {
    Format,
    Write(Fault),
    Memory,
}

pub(crate) fn tar_zst(archive: &mut dyn Read, dest: &Path, unpacked: &mut dyn FnMut(&Path)) -> Result<(), UnpackError> {
    let mut zstd = zstd::stream::read::Decoder::new(archive).map_err(|_| UnpackError::Memory)?;
    zstd.window_log_max(MAX_WINDOW_LOG).map_err(|_| UnpackError::Format)?;
    if !std::fs::symlink_metadata(dest).map_err(|e| UnpackError::Write(err_write(&e)))?.is_dir() {
        return Err(UnpackError::Format);
    }
    let mut made = HashSet::from([dest.to_owned()]);
    let mut buf = Vec::new();
    #[cfg(feature = "faults")]
    fault::memory()?;
    buf.try_reserve_exact(1 << 20).map_err(|_| UnpackError::Memory)?;
    buf.resize(1 << 20, 0);
    let mut header = [0u8; 512];
    loop {
        read_exact(&mut zstd, &mut header)?;
        if header.iter().all(|&b| b == 0) {
            return Ok(());
        }
        let entry = parse(&header).ok_or(UnpackError::Format)?;
        let path = dest.join(&entry.path);
        match entry.kind {
            Kind::Dir => make_dir(&path, &mut made)?,
            Kind::File { mode } => {
                make_dir(path.parent().ok_or(UnpackError::Format)?, &mut made)?;
                let mut options = OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                options.mode(0o644 | (mode & 0o111));
                #[cfg(not(unix))]
                let _ = mode;
                let mut out = options.open(&path).map_err(create_error)?;
                let mut left = entry.size;
                while left > 0 {
                    let n = left.min(buf.len() as u64) as usize;
                    read_exact(&mut zstd, &mut buf[..n])?;
                    write(&mut out, &buf[..n]).map_err(|e| UnpackError::Write(err_write(&e)))?;
                    left -= n as u64;
                }
                out.flush().map_err(|e| UnpackError::Write(err_write(&e)))?;
                drop(out);
                unpacked(&path);
            }
        }
        let pad = (512 - entry.size % 512) % 512;
        read_exact(&mut zstd, &mut buf[..pad as usize])?;
    }
}

fn make_dir(path: &Path, made: &mut HashSet<PathBuf>) -> Result<(), UnpackError> {
    if made.contains(path) {
        return Ok(());
    }
    make_dir(path.parent().ok_or(UnpackError::Format)?, made)?;
    let mut dir = DirBuilder::new();
    #[cfg(unix)]
    dir.mode(0o755);
    dir.recursive(false).create(path).map_err(create_error)?;
    made.insert(path.to_owned());
    Ok(())
}

fn create_error(e: std::io::Error) -> UnpackError {
    if e.kind() == std::io::ErrorKind::AlreadyExists {
        UnpackError::Format
    } else {
        UnpackError::Write(err_write(&e))
    }
}

fn write(out: &mut impl Write, bytes: &[u8]) -> std::io::Result<()> {
    #[cfg(feature = "faults")]
    fault::write()?;
    out.write_all(bytes)
}

#[cfg(feature = "faults")]
mod fault {
    use std::sync::atomic::{AtomicU64, Ordering};

    static WRITES: AtomicU64 = AtomicU64::new(0);
    static MEMORY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    pub(super) fn memory() -> Result<(), super::UnpackError> {
        let on = std::env::var_os("OPENCODE_BROWSER_FAULT_NO_MEMORY").is_some_and(|v| v == "1");
        if on && !MEMORY.swap(true, Ordering::Relaxed) { Err(super::UnpackError::Memory) } else { Ok(()) }
    }

    pub(super) fn write() -> std::io::Result<()> {
        let fail_at = std::env::var_os("OPENCODE_BROWSER_FAULT_DISK_FULL").and_then(|n| n.to_str()?.parse::<u64>().ok());
        if fail_at != Some(WRITES.fetch_add(1, Ordering::Relaxed) + 1) {
            return Ok(());
        }
        #[cfg(windows)]
        return Err(std::io::Error::from_raw_os_error(112));
        #[cfg(unix)]
        return Err(std::io::Error::from_raw_os_error(libc::ENOSPC));
    }
}

fn read_exact(r: &mut dyn Read, buf: &mut [u8]) -> Result<(), UnpackError> {
    let mut filled = 0;
    while filled < buf.len() {
        match r.read(&mut buf[filled..]) {
            Ok(0) => return Err(UnpackError::Format),
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) if e.to_string().contains("Allocation") => return Err(UnpackError::Memory),
            Err(_) => return Err(UnpackError::Format),
        }
    }
    Ok(())
}

enum Kind {
    File { mode: u32 },
    Dir,
}

struct Entry {
    path: PathBuf,
    size: u64,
    kind: Kind,
}

fn parse(h: &[u8; 512]) -> Option<Entry> {
    let field = |range: std::ops::Range<usize>| {
        let f = &h[range];
        std::str::from_utf8(&f[..f.iter().position(|&b| b == 0).unwrap_or(f.len())]).ok()
    };
    let octal = |range| u64::from_str_radix(field(range)?.trim(), 8).ok();
    if &h[257..262] != b"ustar" {
        return None;
    }
    let sum: u64 = h.iter().enumerate().map(|(i, &b)| if (148..156).contains(&i) { 32 } else { u64::from(b) }).sum();
    if octal(148..156)? != sum {
        return None;
    }
    let size = octal(124..136)?;
    let kind = match h[156] {
        b'0' | 0 => Kind::File { mode: u32::try_from(octal(100..108)?).ok()? },
        b'5' if size == 0 => Kind::Dir,
        _ => return None,
    };
    let (prefix, name) = (field(345..500)?, field(0..100)?);
    let full = if prefix.is_empty() { name.to_owned() } else { format!("{prefix}/{name}") };
    let full = match kind {
        Kind::Dir => full.strip_suffix('/').unwrap_or(&full),
        Kind::File { .. } => full.as_str(),
    };
    let mut parts = full.split('/');
    if parts.next()? != ENGINE_BUNDLE_NAME || !parts.all(safe_name) {
        return None;
    }
    if matches!(kind, Kind::File { .. }) && full == ENGINE_BUNDLE_NAME {
        return None;
    }
    Some(Entry { path: PathBuf::from(full), size, kind })
}

fn safe_name(name: &str) -> bool {
    if name.is_empty() || name.ends_with(['.', ' ']) || name.contains(['\\', ':', '<', '>', '"', '|', '?', '*']) || name.chars().any(char::is_control) {
        return false;
    }
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ').to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") {
        return false;
    }
    let port = stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT"));
    !port.is_some_and(|n| matches!(n.as_bytes(), [b'0'..=b'9']) || matches!(n, "¹" | "²" | "³"))
}

impl UnpackError {
    pub(crate) fn cut(self) -> Cut {
        match self {
            UnpackError::Format => Cut::Rejected(Fault::Corrupt),
            UnpackError::Write(msg) => Cut::Failed(msg),
            UnpackError::Memory => Cut::Failed(Fault::NoMemory),
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub(crate) fn grant_sandbox_rx(dir: &Path) -> std::io::Result<()> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::{
        ConvertStringSidToSidW, EXPLICIT_ACCESS_W, GetExplicitEntriesFromAclW, GetSecurityInfo,
        GRANT_ACCESS, SE_FILE_OBJECT, SetEntriesInAclW, SetSecurityInfo, TRUSTEE_IS_SID, TRUSTEE_W,
    };
    use windows::Win32::Security::{
        ACL, CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION, EqualSid, OBJECT_INHERIT_ACE,
        PSECURITY_DESCRIPTOR, PSID,
    };
    use windows::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_ATTRIBUTE_DIRECTORY,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_SHARE_DELETE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, GetFileInformationByHandle, GetVolumeInformationByHandleW,
        OPEN_EXISTING, READ_CONTROL, WRITE_DAC,
    };
    use windows::core::{PCWSTR, PWSTR};

    const FILE_PERSISTENT_ACLS: u32 = 0x0000_0008;
    const MAX_DEPTH: usize = 4;

    struct OwnedHandle(HANDLE);
    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            if !self.0.is_invalid() && !self.0.0.is_null() {
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    struct OwnedSids(Vec<PSID>);
    impl Drop for OwnedSids {
        fn drop(&mut self) {
            for psid in self.0.drain(..) {
                if !psid.0.is_null() {
                    unsafe {
                        let _ = LocalFree(Some(HLOCAL(psid.0)));
                    }
                }
            }
        }
    }

    let open_no_reparse = |path: &Path, access: u32, expect_dir: Option<bool>| -> std::io::Result<(OwnedHandle, bool)> {
        let wide: Vec<u16> = OsStr::new(path).encode_wide().chain(std::iter::once(0)).collect();
        let raw = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                None,
            )
        }
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::PermissionDenied, format!("open {}: {e}", path.display())))?;
        let owned = OwnedHandle(raw);
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        unsafe { GetFileInformationByHandle(owned.0, &mut info) }.map_err(|e| {
            std::io::Error::other(format!("inspect {}: {e}", path.display()))
        })?;
        if (info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("refusing to set sandbox ACL on reparse point {}", path.display()),
            ));
        }
        let is_dir = (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0) != 0;
        if let Some(want_dir) = expect_dir
            && is_dir != want_dir
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("unexpected file type for {}", path.display()),
            ));
        }
        Ok((owned, is_dir))
    };

    let (ro_handle, _) = open_no_reparse(dir, READ_CONTROL.0, Some(true))?;
    let _ = open_no_reparse(&dir.join("libcef.dll"), READ_CONTROL.0, Some(false))?;
    if open_no_reparse(&dir.join("opencode-browser-engine.exe"), READ_CONTROL.0, Some(false)).is_err() {
        let _ = open_no_reparse(&dir.join("dxcompiler.dll"), READ_CONTROL.0, Some(false))?;
    }
    let mut fs_flags = 0u32;
    unsafe { GetVolumeInformationByHandleW(ro_handle.0, None, None, None, Some(&mut fs_flags), None) }
        .map_err(|e| std::io::Error::other(format!("query volume flags for {}: {e}", dir.display())))?;
    if (fs_flags & FILE_PERSISTENT_ACLS) == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "volume does not support NTFS ACLs required for the browser sandbox",
        ));
    }

    let mut sids = OwnedSids(Vec::with_capacity(2));
    for sid_str in ["S-1-15-2-2", "S-1-15-2-1"] {
        let sid_wide: Vec<u16> = sid_str.encode_utf16().chain(std::iter::once(0)).collect();
        let mut psid = PSID::default();
        unsafe { ConvertStringSidToSidW(PCWSTR(sid_wide.as_ptr()), &mut psid) }.map_err(|e| {
            std::io::Error::other(format!("convert SID {sid_str}: {e}"))
        })?;
        if psid.0.is_null() {
            return Err(std::io::Error::other(format!("null SID for {sid_str}")));
        }
        sids.0.push(psid);
    }

    let rx_mask = (FILE_GENERIC_READ | FILE_GENERIC_EXECUTE).0;
    let dir_inherit = OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE;

    let missing_sids = |handle: HANDLE, need_inherit: bool| -> std::io::Result<Vec<PSID>> {
        let mut old_dacl: *mut ACL = std::ptr::null_mut();
        let mut sd = PSECURITY_DESCRIPTOR::default();
        let rc = unsafe {
            GetSecurityInfo(
                handle,
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                Some(&mut old_dacl),
                None,
                Some(&mut sd),
            )
        };
        if rc.0 != 0 {
            return Err(std::io::Error::from_raw_os_error(rc.0 as i32));
        }
        let mut missing = sids.0.clone();
        if !old_dacl.is_null() {
            let mut count = 0u32;
            let mut existing: *mut EXPLICIT_ACCESS_W = std::ptr::null_mut();
            if unsafe { GetExplicitEntriesFromAclW(old_dacl, &mut count, &mut existing) }.0 == 0
                && !existing.is_null()
            {
                let slice = unsafe { std::slice::from_raw_parts(existing, count as usize) };
                missing.retain(|&want| {
                    !slice.iter().any(|e| {
                        e.grfAccessMode == GRANT_ACCESS
                            && (e.grfAccessPermissions & rx_mask) == rx_mask
                            && (!need_inherit || (e.grfInheritance & dir_inherit) == dir_inherit)
                            && e.Trustee.TrusteeForm == TRUSTEE_IS_SID
                            && !e.Trustee.ptstrName.0.is_null()
                            && unsafe { EqualSid(PSID(e.Trustee.ptstrName.0.cast()), want) }.is_ok()
                    })
                });
                unsafe {
                    let _ = LocalFree(Some(HLOCAL(existing.cast())));
                }
            }
        }
        if !sd.0.is_null() {
            unsafe {
                let _ = LocalFree(Some(HLOCAL(sd.0)));
            }
        }
        Ok(missing)
    };

    if missing_sids(ro_handle.0, true)?.is_empty() {
        return Ok(());
    }
    drop(ro_handle);

    let grant_on_handle = |handle: HANDLE, is_dir: bool| -> std::io::Result<()> {
        let mut old_dacl: *mut ACL = std::ptr::null_mut();
        let mut sd = PSECURITY_DESCRIPTOR::default();
        let rc = unsafe {
            GetSecurityInfo(
                handle,
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                Some(&mut old_dacl),
                None,
                Some(&mut sd),
            )
        };
        if rc.0 != 0 {
            return Err(std::io::Error::from_raw_os_error(rc.0 as i32));
        }
        let inherit = if is_dir { dir_inherit } else { Default::default() };
        let entries: Vec<EXPLICIT_ACCESS_W> = sids
            .0
            .iter()
            .map(|&psid| EXPLICIT_ACCESS_W {
                grfAccessPermissions: rx_mask,
                grfAccessMode: GRANT_ACCESS,
                grfInheritance: inherit,
                Trustee: TRUSTEE_W {
                    pMultipleTrustee: std::ptr::null_mut(),
                    MultipleTrusteeOperation: Default::default(),
                    TrusteeForm: TRUSTEE_IS_SID,
                    TrusteeType: Default::default(),
                    ptstrName: PWSTR(psid.0.cast()),
                },
            })
            .collect();
        let mut new_dacl: *mut ACL = std::ptr::null_mut();
        let acl_rc = unsafe { SetEntriesInAclW(Some(&entries), Some(old_dacl), &mut new_dacl) };
        let set_res = if acl_rc.0 != 0 || new_dacl.is_null() {
            Err(std::io::Error::from_raw_os_error(acl_rc.0 as i32))
        } else {
            let set_rc = unsafe {
                SetSecurityInfo(
                    handle,
                    SE_FILE_OBJECT,
                    DACL_SECURITY_INFORMATION,
                    None,
                    None,
                    Some(new_dacl),
                    None,
                )
            };
            unsafe {
                let _ = LocalFree(Some(HLOCAL(new_dacl.cast())));
            }
            if set_rc.0 == 0 {
                Ok(())
            } else {
                Err(std::io::Error::from_raw_os_error(set_rc.0 as i32))
            }
        };
        if !sd.0.is_null() {
            unsafe {
                let _ = LocalFree(Some(HLOCAL(sd.0)));
            }
        }
        set_res
    };

    let mut stack: Vec<(PathBuf, usize)> = vec![(dir.to_path_buf(), 0)];
    while let Some((cur, depth)) = stack.pop() {
        if depth > MAX_DEPTH {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("engine directory nesting exceeds limit at {}", cur.display()),
            ));
        }
        let is_dir = if depth > 0 {
            let (ro, is_dir) = open_no_reparse(&cur, READ_CONTROL.0, None)?;
            let needs_grant = !missing_sids(ro.0, is_dir)?.is_empty();
            drop(ro);
            if needs_grant {
                let (handle, is_dir) = open_no_reparse(&cur, (READ_CONTROL | WRITE_DAC).0, Some(is_dir))?;
                grant_on_handle(handle.0, is_dir)?;
                drop(handle);
            }
            is_dir
        } else {
            let (handle, is_dir) = open_no_reparse(&cur, (READ_CONTROL | WRITE_DAC).0, Some(true))?;
            grant_on_handle(handle.0, is_dir)?;
            drop(handle);
            is_dir
        };
        if is_dir {
            for entry in std::fs::read_dir(&cur)? {
                let entry = entry?;
                stack.push((entry.path(), depth + 1));
            }
        }
    }
    Ok(())
}