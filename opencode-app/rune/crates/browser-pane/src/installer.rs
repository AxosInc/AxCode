
#[cfg(feature = "engine")]
use std::path::{Path, PathBuf};

use rune::time::Instant;

pub use crate::ended::Ended;

#[cfg(feature = "engine")]
use sha2::{Digest, Sha256};

pub const ENGINE_REVISION: u32 = 34;
#[cfg(not(any(windows, target_os = "linux")))]
pub const ENGINE_BUNDLE_NAME: &str = "OpenCode Browser Engine.app";
#[cfg(not(any(windows, target_os = "linux")))]
pub const ENGINE_BIN_REL: &str = "Contents/MacOS/opencode-browser-engine";
#[cfg(any(windows, target_os = "linux"))]
pub const ENGINE_BUNDLE_NAME: &str = "OpenCode Browser Engine";
#[cfg(target_os = "linux")]
pub const ENGINE_BIN_REL: &str = "opencode-browser-engine";
#[cfg(windows)]
pub const ENGINE_BIN_REL: &str = "opencode-browser-engine.exe";
#[cfg(not(any(windows, target_os = "linux")))]
pub const ENGINE_DOWNLOAD_MB: u64 = 128;
#[cfg(target_os = "linux")]
pub const ENGINE_DOWNLOAD_MB: u64 = 131;
#[cfg(windows)]
pub const ENGINE_DOWNLOAD_MB: u64 = 142;

#[cfg(feature = "engine")]
pub(crate) const TRUST_MARKER: &str = "trust";

#[cfg(feature = "engine")]
pub(crate) const NO_DIRS: &str = "the OS has no folder for the browser's data";

pub(crate) fn dev_override(name: &str) -> Option<std::ffi::OsString> {
    cfg!(debug_assertions)
        .then(|| std::env::var_os(name))
        .flatten()
        .filter(|v| !v.is_empty())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    NotPublished,
    Incompatible { expected: u32, served: Version },
    Unreachable { host: String, why: Net },
    Blocked { host: String, status: u16 },
    Server { host: String, status: u16 },
    Unexpected { host: String },
    Interrupted { have: u64, total: u64 },
    Corrupt,
    Untrusted(Distrust),
    NoSpace { need: u64, free: u64 },
    DiskFull,
    NoMemory,
    Write(String),
    Dirs(&'static str),
    Busy,
    Launch(String),
    Prevented(String),
    Damaged(u32),
    Exited(Option<u32>),
    Stopped { ended: Option<Ended>, stderr: Option<String> },
    OutOfMemory,
    Hung,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Net {
    NotFound,
    Refused,
    TimedOut,
    Secure,
    Proxy,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Distrust {
    Signer { file: String, signer: String },
    Unsigned { file: String },
    Rule,
}

impl Fault {
    pub fn retryable(&self) -> bool {
        !matches!(self, Self::NotPublished)
    }

    #[cfg(feature = "engine")]
    pub(crate) fn host(url: &str) -> String {
        let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
        rest.split(['/', '?', '#']).next().unwrap_or_default().to_owned()
    }
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mb = |b: &u64| b.div_ceil(1_000_000);
        match self {
            Self::NotPublished => write!(f, "this build has no browser engine download for its platform"),
            Self::Incompatible { expected, served } => write!(f, "no compatible browser engine is published (expected revision {expected}, manifest served {served})"),
            Self::Unreachable { host, why } => write!(f, "couldn't reach {host} ({why:?})"),
            Self::Blocked { host, status } | Self::Server { host, status } => write!(f, "{host} answered HTTP {status}"),
            Self::Unexpected { host } => write!(f, "{host} answered with a page that isn't the engine's index"),
            Self::Interrupted { have, total } => write!(f, "the download stopped at {} of {} MB", mb(have), mb(total)),
            Self::Corrupt => write!(f, "the download didn't match its size and SHA-256"),
            Self::Untrusted(Distrust::Signer { file, signer }) => write!(f, "{file} is signed by {signer}"),
            Self::Untrusted(Distrust::Unsigned { file }) => write!(f, "{file} has no valid signature"),
            Self::Untrusted(Distrust::Rule) => write!(f, "the archive isn't one this build trusts"),
            Self::NoSpace { need, free } => write!(f, "needs {} MB, {} MB free", mb(need), mb(free)),
            Self::DiskFull => write!(f, "the disk is full"),
            Self::NoMemory => write!(f, "not enough memory to install the engine"),
            Self::Write(why) => write!(f, "couldn't write the engine's files: {why}"),
            Self::Dirs(what) => write!(f, "{what}"),
            Self::Busy => write!(f, "another app is downloading the engine"),
            Self::Launch(why) => write!(f, "couldn't start the engine: {why}"),
            Self::Prevented(why) => write!(f, "the engine was prevented from starting: {why}"),
            Self::Damaged(code) => write!(f, "the installed engine is damaged (exit code {code:#010x})"),
            Self::Exited(Some(code)) => write!(f, "the engine ended while starting (exit code {code:#010x})"),
            Self::Exited(None) => write!(f, "the engine ended while starting"),
            Self::Stopped { ended, stderr } => {
                let ended = ended.map(|e| format!(" ({e})")).unwrap_or_default();
                write!(f, "the engine stopped unexpectedly{ended}{}", stderr.as_ref().map(|s| format!(": {s}")).unwrap_or_default())
            }
            Self::OutOfMemory => write!(f, "the engine ran out of memory"),
            Self::Hung => write!(f, "the engine isn't responding"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum EngineStatus {
    Unsupported,
    Unchecked,

    NotInstalled,
    Downloading { downloaded_bytes: u64, total_bytes: Option<u64> },
    Verifying,
    Paused(PauseReason),
    Installed,
    Connecting,
    Ready,
    Failed(Failure),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub fault: Fault,
    pub retry_at: Option<Instant>,
}

impl EngineStatus {
    pub fn is_hung(&self) -> bool {
        matches!(self, Self::Failed(f) if f.fault == Fault::Hung)
    }

    pub fn is_not_published(&self) -> bool {
        matches!(self, Self::Failed(f) if f.fault == Fault::NotPublished)
    }

    pub fn is_source_unavailable(&self) -> bool {
        matches!(self, Self::Failed(f) if matches!(f.fault, Fault::NotPublished | Fault::Incompatible { .. }))
    }
}

impl Failure {
    pub fn retrying(fault: Fault, at: Instant) -> Self {
        Self { fault, retry_at: Some(at) }
    }
}

impl From<Fault> for Failure {
    fn from(fault: Fault) -> Self {
        Self { fault, retry_at: None }
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.fault.fmt(f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseReason {
    Metered,
    OnBattery,
    BatterySaver,
}

impl PauseReason {
    pub fn describe(self) -> &'static str {
        match self {
            Self::Metered => "Paused on a metered connection",
            Self::OnBattery => "Paused on battery power",
            Self::BatterySaver => "Paused while the computer saves energy",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub cef: [u32; 3],
    pub revision: u32,
}

impl Version {
    pub fn parse(s: &str) -> Option<Self> {
        let mut parts = s.trim().split(['.', '-']).map(|p| p.parse::<u32>().ok());
        let v = Self { cef: [parts.next()??, parts.next()??, parts.next()??], revision: parts.next()?? };
        parts.next().is_none().then_some(v)
    }

    pub fn accepted(self) -> bool {
        self.revision == ENGINE_REVISION
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [a, b, c] = self.cef;
        write!(f, "{a}.{b}.{c}.{}", self.revision)
    }
}

#[cfg(feature = "engine")]
static HOME: std::sync::OnceLock<rune::dirs::AppDirs> = std::sync::OnceLock::new();

#[cfg(feature = "engine")]
pub fn set_home(dirs: rune::dirs::AppDirs) {
    HOME.set(dirs).ok();
}

pub fn quit() {
    #[cfg(feature = "engine")]
    crate::prefetch::Prefetch::global().quit();
}

pub fn quit_wait() -> bool {
    #[cfg(feature = "engine")]
    {
        crate::prefetch::Prefetch::global().wait_closed()
    }
    #[cfg(not(feature = "engine"))]
    {
        true
    }
}

#[cfg(feature = "engine")]
pub(crate) fn engine_dirs() -> Option<rune::dirs::AppDirs> {
    HOME.get().cloned().or_else(|| rune::dirs::AppDirs::new("co.anomaly.opencode"))
}

#[cfg(feature = "engine")]
pub fn engines_root() -> PathBuf {
    try_engines_root().unwrap_or_else(|| fallback_dir().join("browser-engine"))
}

#[cfg(feature = "engine")]
pub(crate) fn fallback_dir() -> PathBuf {
    #[cfg(unix)]
    return std::env::temp_dir().join(format!("co.anomaly.opencode-{}", user_id()));
    #[cfg(not(unix))]
    std::env::temp_dir().join("co.anomaly.opencode")
}

#[cfg(all(feature = "engine", unix))]
#[allow(unsafe_code)]
fn user_id() -> u32 {
    unsafe { libc::geteuid() }
}

#[cfg(feature = "engine")]
pub fn try_engines_root() -> Option<PathBuf> {
    Some(engine_dirs()?.state().join("browser-engine"))
}

#[cfg(feature = "engine")]
#[derive(Clone, Debug)]
pub struct Installed {
    pub version: Option<Version>,
    pub bin: PathBuf,
}

#[cfg(feature = "engine")]
pub fn installed() -> Option<Installed> {
    if let Some(bin) = dev_override("OPENCODE_BROWSER_ENGINE_BIN").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(Installed { version: None, bin });
    }
    if let Some(bin) = dev_override("OPENCODE_BROWSER_ENGINE_APP").map(|app| PathBuf::from(app).join(ENGINE_BIN_REL)).filter(|p| p.is_file()) {
        return Some(Installed { version: None, bin });
    }
    let root = try_engines_root()?;
    installed_versions(&root)
        .into_iter()
        .filter(|v| {
            let dir = root.join(v.to_string());
            v.accepted() && is_complete(&dir) && crate::source::accepts_install(&dir)
        })
        .max()
        .map(|version| Installed { version: Some(version), bin: bin_in(&root.join(version.to_string())) })
}

#[cfg(feature = "engine")]
pub(crate) fn is_complete(version_dir: &Path) -> bool {
    let bundle = version_dir.join(ENGINE_BUNDLE_NAME);
    if is_reparse_or_symlink(version_dir) || is_reparse_or_symlink(&bundle) {
        return false;
    }
    let bin = bin_in(version_dir);
    if is_reparse_or_symlink(&bin) || !bin.is_file() {
        return false;
    }
    #[cfg(windows)]
    {
        for name in ["opencode-browser-engine.dll", "chrome_elf.dll", "libcef.dll"] {
            let file = bin.with_file_name(name);
            if is_reparse_or_symlink(&file) || !file.is_file() {
                return false;
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        for name in ["opencode-browser-engine-helper", "libcef.so"] {
            let file = bin.with_file_name(name);
            if is_reparse_or_symlink(&file) || !file.is_file() {
                return false;
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        for rel in [
            "Contents/Frameworks/Chromium Embedded Framework.framework/Chromium Embedded Framework",
            "Contents/Frameworks/Chromium Embedded Framework.framework/Libraries/libcef_sandbox.dylib",
        ] {
            let file = bundle.join(rel);
            if is_reparse_or_symlink(&file) || !file.is_file() {
                return false;
            }
        }
    }
    true
}

#[cfg(feature = "engine")]
pub(crate) fn installed_versions(root: &Path) -> Vec<Version> {
    let Ok(entries) = std::fs::read_dir(root) else { return Vec::new() };
    entries.flatten().filter_map(|e| e.file_name().to_str().and_then(Version::parse)).collect()
}

#[cfg(feature = "engine")]
pub(crate) fn bin_in(version_dir: &Path) -> PathBuf {
    version_dir.join(ENGINE_BUNDLE_NAME).join(ENGINE_BIN_REL)
}

#[cfg(feature = "engine")]
pub(crate) fn remove_old(root: &Path, keep: Version) {
    let versions = installed_versions(root);
    #[cfg(target_os = "linux")]
    let other = versions.iter().filter(|&&v| v != keep).max();
    #[cfg(not(target_os = "linux"))]
    let newest_of = |revision: u32| versions.iter().filter(|v| v.revision == revision).max().copied();
    for v in &versions {
        #[cfg(not(target_os = "linux"))]
        if *v == keep || (v.revision != keep.revision && newest_of(v.revision) == Some(*v)) || *v > keep {
            continue;
        }
        let dir = root.join(v.to_string());
        if is_reparse_or_symlink(&dir) {
            continue;
        }
        #[cfg(target_os = "linux")]
        let _executables = {
            if Some(v) == other || *v == keep { continue; }
            let bin = bin_in(&dir);
            let open = |path| std::fs::OpenOptions::new().write(true).open(path);
            let Ok(main) = open(bin.clone()) else { continue };
            let Ok(helper) = open(bin.with_file_name("opencode-browser-engine-helper")) else { continue };
            (main, helper)
        };
        let seq = DISCARD_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let trash = root.join(format!(".{v}.old-{}-{seq}", std::process::id()));
        if std::fs::rename(&dir, &trash).is_ok() {
            std::fs::remove_dir_all(&trash).ok();
        }
    }
    sweep_unpacking(root);
    let mut keep_cefs: Vec<[u32; 3]> = installed_versions(root).into_iter().map(|v| v.cef).collect();
    if !keep_cefs.contains(&keep.cef) {
        keep_cefs.push(keep.cef);
    }
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let in_flight = name.strip_prefix('.').and_then(|n| {
                n.split_once(".staging-")
                    .map(|(v, _)| v)
                    .or_else(|| n.strip_suffix(".part")?.rsplit_once('-').map(|(v, _)| v))
                    .and_then(Version::parse)
            });
            if let Some(v) = in_flight
                && !keep_cefs.contains(&v.cef)
            {
                keep_cefs.push(v.cef);
            }
        }
    }
    crate::cef_runtime::remove_unused(root, keep.cef, &keep_cefs);
}

#[cfg(feature = "engine")]
pub(crate) fn sweep_unpacking(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let pid = name.strip_prefix('.').and_then(|name| {
            let (version, pid) = if let Some((version, rest)) = name.split_once(".staging-") {
                let (pid, seq) = rest.split_once('-')?;
                seq.parse::<u64>().ok()?;
                (version, pid)
            } else {
                let (version, rest) = name.split_once(".old-")?;
                let pid = match rest.split_once('-') {
                    Some((pid, seq)) => {
                        seq.parse::<u64>().ok()?;
                        pid
                    }
                    None => rest,
                };
                (version, pid)
            };
            Version::parse(version)?;
            pid.parse::<u32>().ok()
        });
        if pid.is_some_and(|pid| pid != std::process::id() && !crate::background::pid_alive(pid)) {
            let path = entry.path();
            if !is_reparse_or_symlink(&path) {
                std::fs::remove_dir_all(path).ok();
            }
        }
    }
}

#[cfg(feature = "engine")]
pub(crate) fn sweep_partials(root: &Path) {
    const STALE: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);
    let Ok(entries) = std::fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let ours = name.to_str().and_then(|name| name.strip_prefix('.')?.strip_suffix(".part")?.rsplit_once('-')).is_some_and(|(version, hash)| {
            Version::parse(version).is_some() && hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit())
        });
        let path = entry.path();
        let stale = entry.metadata().and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age >= STALE));
        if !ours || !stale || is_reparse_or_symlink(&path) {
            continue;
        }
        let Ok(file) = std::fs::OpenOptions::new().read(true).write(true).open(&path) else { continue };
        if file.try_lock().is_ok() {
            std::fs::remove_file(&path).ok();
        }
    }
}

#[cfg(feature = "engine")]
pub fn socket_path() -> PathBuf {
    try_socket_path().unwrap_or_else(|_| fallback_dir().join(socket_name()))
}

#[cfg(feature = "engine")]
pub fn try_socket_path() -> Result<PathBuf, &'static str> {
    if let Some(custom) = dev_override("OPENCODE_BROWSER_SOCKET") {
        return custom_socket(Path::new(&custom));
    }
    let dirs = engine_dirs().ok_or(NO_DIRS)?;
    let name = socket_name();
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::DirBuilderExt;
        let dir = dirs.cache().join("ipc");
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(|_| "Couldn't create the browser socket directory.")?;
        let dir = dir.canonicalize().map_err(|_| "Couldn't resolve the browser socket directory.")?;
        custom_socket(&dir.join(name)).map_err(|_| "The browser IPC directory must be owned by you with mode 0700 and have secure parent directories.")
    }
    #[cfg(not(target_os = "linux"))]
    {
        create_private_dir(dirs.cache()).ok();
        fit_socket(dirs.cache().join(name))
    }
}

#[cfg(all(feature = "engine", not(target_os = "linux")))]
const SOCKET_PATH_MAX: usize = if cfg!(target_os = "macos") { 103 } else { 107 };

#[cfg(all(feature = "engine", not(target_os = "linux")))]
fn fit_socket(path: PathBuf) -> Result<PathBuf, &'static str> {
    const ERR: &str = "Couldn't create the browser socket directory.";
    if path.as_os_str().len() <= SOCKET_PATH_MAX {
        return Ok(path);
    }
    let digest = Sha256::digest(path.as_os_str().as_encoded_bytes());
    let hash: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    let dir = short_socket_dir();
    create_private_dir(&dir).map_err(|_| ERR)?;
    let short = dir.join(format!("s-{hash}.sock"));
    if short.as_os_str().len() > SOCKET_PATH_MAX {
        return Err(ERR);
    }
    Ok(short)
}

#[cfg(all(feature = "engine", target_os = "macos"))]
#[allow(unsafe_code)]
fn short_socket_dir() -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    const LEAF: usize = 24;
    let tmp = std::env::temp_dir();
    let candidate = tmp.join("opencode-browser");
    if candidate.as_os_str().len() + LEAF <= SOCKET_PATH_MAX {
        return candidate;
    }
    let mut buf = [0u8; 1024];
    let n = unsafe { libc::confstr(libc::_CS_DARWIN_USER_TEMP_DIR, buf.as_mut_ptr().cast(), buf.len()) };
    let base = if n > 1 && n <= buf.len() { PathBuf::from(std::ffi::OsStr::from_bytes(&buf[..n - 1])) } else { tmp };
    base.join("opencode-browser")
}

#[cfg(all(feature = "engine", windows))]
#[allow(unsafe_code)]
fn short_socket_dir() -> PathBuf {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    const LEAF: usize = 24;
    let tmp = std::env::temp_dir();
    let candidate = tmp.join("opencode-browser");
    if candidate.as_os_str().len() + LEAF <= SOCKET_PATH_MAX {
        return candidate;
    }
    let wide: Vec<u16> = tmp.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut buf = [0u16; 1024];
    let n = unsafe { windows::Win32::Storage::FileSystem::GetShortPathNameW(windows::core::PCWSTR(wide.as_ptr()), Some(&mut buf)) } as usize;
    let base = if n > 0 && n < buf.len() { PathBuf::from(std::ffi::OsString::from_wide(&buf[..n])) } else { tmp };
    let short = base.join("opencode-browser");
    if short.as_os_str().len() + LEAF <= SOCKET_PATH_MAX {
        return short;
    }
    crate::private_dir::private_short_dir().unwrap_or(short)
}

#[cfg(feature = "engine")]
pub(crate) fn custom_socket(path: &Path) -> Result<PathBuf, &'static str> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        const ERR: &str = "Choose an existing private directory (mode 0700, no symlinks) for the browser socket.";
        let path = std::path::absolute(path).map_err(|_| ERR)?;
        let parent = path.parent().ok_or(ERR)?;
        let uid = user_id();
        let mut prefix = PathBuf::new();
        for component in parent.components() {
            prefix.push(component);
            let meta = prefix.symlink_metadata().map_err(|_| ERR)?;
            if !meta.is_dir() || (meta.uid() != 0 && meta.uid() != uid) {
                return Err(ERR);
            }
            if prefix == parent {
                if meta.uid() != uid || meta.mode() & 0o7777 != 0o700 {
                    return Err(ERR);
                }
            } else if meta.mode() & 0o022 != 0 && meta.mode() & 0o1000 == 0 {
                return Err(ERR);
            }
        }
        path.file_name().ok_or(ERR)?;
        Ok(path)
    }
    #[cfg(not(target_os = "linux"))]
    Ok(path.to_owned())
}

#[cfg(feature = "engine")]
pub fn socket_name_for(exe: &Path, uid: u32) -> String {
    format!("browser-{uid}-{}.sock", exe_tag(exe))
}

#[cfg(feature = "engine")]
fn socket_name() -> String {
    #[cfg(unix)]
    let uid = user_id();
    #[cfg(windows)]
    let uid = 0;
    socket_name_for(&std::env::current_exe().unwrap_or_default(), uid)
}

#[cfg(feature = "engine")]
pub(crate) fn exe_tag(exe: &Path) -> String {
    let digest = Sha256::digest(exe.as_os_str().as_encoded_bytes());
    digest[..4].iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(all(feature = "engine", not(target_os = "linux")))]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

#[cfg(feature = "engine")]
pub(crate) fn err_write(err: &std::io::Error) -> Fault {
    #[cfg(windows)]
    let full = matches!(err.raw_os_error(), Some(39 | 112));
    #[cfg(unix)]
    let full = matches!(err.raw_os_error(), Some(libc::ENOSPC | libc::EDQUOT));
    if full || err.kind() == std::io::ErrorKind::StorageFull { Fault::DiskFull } else { Fault::Write(err.to_string()) }
}

#[cfg(feature = "engine")]
pub(crate) fn is_reparse_or_symlink(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return false };
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(feature = "engine")]
static DISCARD_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[cfg(feature = "engine")]
pub(crate) fn discard(root: &Path, version: Version) {
    let dir = root.join(version.to_string());
    let Ok(meta) = std::fs::symlink_metadata(&dir) else { return };
    if is_reparse_or_symlink(&dir) {
        return;
    }
    if !meta.is_dir() {
        std::fs::remove_file(&dir).ok();
        return;
    }
    let seq = DISCARD_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let trash = root.join(format!(".{version}.old-{}-{seq}", std::process::id()));
    if std::fs::rename(&dir, &trash).is_ok() {
        std::fs::remove_dir_all(&trash).ok();
    }
}