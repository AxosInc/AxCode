
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

use super::{ImportFailure, PROBE_COOKIE_HOST, PROBE_COOKIE_NAME};

const PREFIX: &str = "opencode-browser-import-";
pub const MAX_COOKIE_DB_BYTES: u64 = 128 * 1024 * 1024;
static NEXT_SNAP_ID: AtomicU64 = AtomicU64::new(1);

pub struct SnapshotScratch {
    pub directory: PathBuf,
}

static LIVE: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

fn live_insert(dir: &Path) {
    if let Ok(mut live) = LIVE.lock() {
        live.get_or_insert_with(HashSet::new).insert(dir.to_owned());
    }
}

fn live_remove(dir: &Path) {
    if let Ok(mut live) = LIVE.lock()
        && let Some(set) = live.as_mut()
    {
        set.remove(dir);
    }
}

const FOREIGN_SNAPSHOT_AGE: Duration = Duration::from_secs(600);

static CLAIM: Mutex<Option<File>> = Mutex::new(None);

fn claim_path(scratch: &Path, pid: &str) -> PathBuf {
    scratch.join(format!("{PREFIX}{pid}.lock"))
}

fn claim(scratch: &SnapshotScratch) {
    let Ok(mut held) = CLAIM.lock() else { return };
    if held.is_some() {
        return;
    }
    let path = claim_path(&scratch.directory, &std::process::id().to_string());
    if let Ok(file) = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path)
        && file.try_lock().is_ok()
    {
        *held = Some(file);
    }
}

fn maker_gone(scratch: &Path, pid: &str) -> bool {
    OpenOptions::new().read(true).write(true).open(claim_path(scratch, pid)).is_ok_and(|file| file.try_lock().is_ok())
}

impl SnapshotScratch {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    pub fn default_dir() -> PathBuf {
        crate::profile::try_shared_profile_dir()
            .and_then(|p| p.parent().map(|d| d.join("import-scratch")))
            .unwrap_or_else(|| std::env::temp_dir().join("opencode-browser-import-scratch"))
    }
}

pub fn io_failure(err: &io::Error) -> ImportFailure {
    if err.kind() == io::ErrorKind::PermissionDenied {
        return ImportFailure::Access;
    }
    #[cfg(windows)]
    {
        if matches!(err.raw_os_error(), Some(32 | 33)) {
            return ImportFailure::Locked;
        }
    }
    #[cfg(unix)]
    {
        if matches!(err.raw_os_error(), Some(libc::EBUSY)) {
            return ImportFailure::Locked;
        }
        if matches!(err.raw_os_error(), Some(libc::EACCES | libc::EPERM)) {
            return ImportFailure::Access;
        }
    }
    ImportFailure::Read
}

fn open_regular_nofollow(path: &Path, max_bytes: u64) -> Result<File, ImportFailure> {
    let lmeta = fs::symlink_metadata(path).map_err(|e| io_failure(&e))?;
    if lmeta.file_type().is_symlink() || !lmeta.is_file() || lmeta.len() > max_bytes {
        return Err(ImportFailure::Read);
    }
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = opts.open(path).map_err(|e| io_failure(&e))?;
    let fmeta = file.metadata().map_err(|e| io_failure(&e))?;
    if !fmeta.is_file() || fmeta.len() > max_bytes {
        return Err(ImportFailure::Read);
    }
    Ok(file)
}

pub fn read_regular_bounded(path: &Path, max_bytes: u64) -> Result<Vec<u8>, ImportFailure> {
    let file = open_regular_nofollow(path, max_bytes)?;
    let mut buf = Vec::new();
    let limit = max_bytes.saturating_add(1);
    file.take(limit)
        .read_to_end(&mut buf)
        .map_err(|e| io_failure(&e))?;
    if (buf.len() as u64) > max_bytes {
        return Err(ImportFailure::Read);
    }
    Ok(buf)
}

fn copy_regular_bounded(src: &Path, dst: &Path, max_bytes: u64) -> Result<(), ImportFailure> {
    let mut reader = open_regular_nofollow(src, max_bytes)?.take(max_bytes.saturating_add(1));
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut writer = opts.open(dst).map_err(|e| io_failure(&e))?;
    let copied = io::copy(&mut reader, &mut writer).map_err(|e| io_failure(&e))?;
    if copied > max_bytes {
        return Err(ImportFailure::Read);
    }
    Ok(())
}

pub fn snapshot_database<T, F>(
    file: &Path,
    scratch: &SnapshotScratch,
    read: F,
) -> Result<T, ImportFailure>
where
    F: FnOnce(&Connection) -> Result<T, rusqlite::Error>,
{
    create_private_dir(&scratch.directory).map_err(|e| io_failure(&e))?;
    claim(scratch);
    sweep_snapshots(scratch);

    let seq = NEXT_SNAP_ID.fetch_add(1, Ordering::Relaxed);
    let dir = scratch
        .directory
        .join(format!("{PREFIX}{}-{seq}", std::process::id()));
    live_insert(&dir);
    let _guard = Cleanup(dir.clone());

    create_private_dir(&dir).map_err(|e| io_failure(&e))?;
    let base_name = file.file_name().ok_or(ImportFailure::Read)?;
    let copy = dir.join(base_name);
    copy_regular_bounded(file, &copy, MAX_COOKIE_DB_BYTES)?;

    for suffix in ["-wal", "-shm", "-journal"] {
        let mut src = file.as_os_str().to_os_string();
        src.push(suffix);
        let mut dst = copy.as_os_str().to_os_string();
        dst.push(suffix);
        copy_regular_bounded(&PathBuf::from(src), &PathBuf::from(dst), MAX_COOKIE_DB_BYTES).ok();
    }

    let conn = Connection::open_with_flags(&copy, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .or_else(|_| Connection::open_with_flags(&copy, OpenFlags::SQLITE_OPEN_READ_ONLY))
        .map_err(|_| ImportFailure::Read)?;
    let result = read(&conn).map_err(|_| ImportFailure::Read);
    drop(conn);
    result
}

pub fn snapshot_directory<T>(
    directory: &Path,
    scratch: &SnapshotScratch,
    max_bytes: u64,
    read: impl FnOnce(&Path) -> Result<T, ImportFailure>,
) -> Result<T, ImportFailure> {
    create_private_dir(&scratch.directory).map_err(|e| io_failure(&e))?;
    claim(scratch);
    sweep_snapshots(scratch);
    let seq = NEXT_SNAP_ID.fetch_add(1, Ordering::Relaxed);
    let dir = scratch.directory.join(format!("{PREFIX}{}-{seq}", std::process::id()));
    live_insert(&dir);
    let _guard = Cleanup(dir.clone());
    create_private_dir(&dir).map_err(|e| io_failure(&e))?;
    let meta = fs::symlink_metadata(directory).map_err(|e| io_failure(&e))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(ImportFailure::Read);
    }
    for _ in 0..3 {
        let before = listing(directory)?;
        let mut left = max_bytes;
        for (name, _) in &before {
            let copy = dir.join(name);
            copy_regular_bounded(&directory.join(name), &copy, left)?;
            left = left.saturating_sub(fs::metadata(&copy).map_or(left, |m| m.len()));
        }
        if listing(directory)? == before {
            return read(&dir);
        }
        for (name, _) in &before {
            fs::remove_file(dir.join(name)).ok();
        }
    }
    Err(ImportFailure::Read)
}

fn listing(directory: &Path) -> Result<Vec<(std::ffi::OsString, u64)>, ImportFailure> {
    let mut files: Vec<(std::ffi::OsString, u64)> = fs::read_dir(directory)
        .map_err(|e| io_failure(&e))?
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()) && !entry.file_name().eq_ignore_ascii_case("LOCK"))
        .map(|entry| (entry.file_name(), entry.metadata().map_or(0, |m| m.len())))
        .collect();
    files.sort();
    Ok(files)
}

pub fn sweep_snapshots(scratch: &SnapshotScratch) {
    let Ok(entries) = fs::read_dir(&scratch.directory) else {
        return;
    };
    let live: HashSet<PathBuf> = LIVE.lock().ok().and_then(|g| g.clone()).unwrap_or_default();
    let pid = std::process::id().to_string();
    let ours = format!("{PREFIX}{pid}-");
    let mut claims: Vec<(PathBuf, String)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else { continue };
        let Some(rest) = name.strip_prefix(PREFIX) else { continue };
        let meta = fs::symlink_metadata(&path);
        if meta.as_ref().is_ok_and(|m| !m.file_type().is_symlink() && m.is_file()) {
            if let Some(maker) = rest.strip_suffix(".lock").filter(|maker| *maker != pid) {
                claims.push((path, maker.to_owned()));
            }
            continue;
        }
        let real_dir = meta.as_ref().is_ok_and(|m| !m.file_type().is_symlink() && m.is_dir());
        if !real_dir || live.contains(&path) {
            continue;
        }
        let old = meta.ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|age| age >= FOREIGN_SNAPSHOT_AGE);
        let maker = rest.split('-').next().unwrap_or_default();
        if name.starts_with(&ours) || old || maker_gone(&scratch.directory, maker) {
            remove_dir_retry(&path);
        }
    }
    for (path, maker) in claims {
        if maker_gone(&scratch.directory, &maker) {
            fs::remove_file(path).ok();
        }
    }
}

struct Cleanup(PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        remove_dir_retry(&self.0);
        live_remove(&self.0);
    }
}
pub fn probe_disk_cookies(cache_dir: &Path, scratch: &SnapshotScratch) -> bool {
    let candidates = [
        cache_dir.join("Network").join("Cookies"),
        cache_dir.join("Cookies"),
    ];
    let mut readable = 0usize;
    let mut found = false;
    for file in candidates {
        if !file.is_file() {
            continue;
        }
        let count = snapshot_database(&file, scratch, |conn| {
            conn.query_row(
                "SELECT count(*) FROM cookies WHERE host_key = ?1 AND name = ?2",
                [PROBE_COOKIE_HOST, PROBE_COOKIE_NAME],
                |row| row.get::<_, i64>(0),
            )
        });
        if let Ok(n) = count {
            readable += 1;
            if n > 0 {
                found = true;
            }
        }
    }
    readable == 0 || found
}

fn create_private_dir(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).ok();
    }
    Ok(())
}

fn remove_dir_retry(dir: &Path) {
    if fs::remove_dir_all(dir).is_err() {
        std::thread::sleep(Duration::from_millis(200));
        fs::remove_dir_all(dir).ok();
    }
}