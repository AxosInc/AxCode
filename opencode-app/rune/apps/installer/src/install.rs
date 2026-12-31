
use std::fs::OpenOptions;
use std::io::Write as _;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use win_install::{AXCODE_EXE, EXE, Product};

static PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
const CREATE_SUSPENDED: u32 = 0x0000_0004;
const DETACHED_PROCESS: u32 = 0x0000_0008;
const CLOSE_GRACE: Duration = Duration::from_secs(10);

pub fn product() -> Product {
    Product::from_build(
        option_env!("OPENCODE_RUNE_WINDOW_TITLE"),
        option_env!("OPENCODE_RUNE_BUNDLE_ID"),
        option_env!("OPENCODE_RUNE_BUILD_CHANNEL"),
        option_env!("OPENCODE_RUNE_URL_SCHEME"),
        option_env!("OPENCODE_RUNE_VERSION").filter(|v| !v.is_empty()).unwrap_or(env!("CARGO_PKG_VERSION")),
    )
}

#[derive(Clone, Default)]
pub struct Args {
    pub silent: bool,
    pub desktop_shortcut: bool,
    pub launch: bool,
    pub dir: Option<PathBuf>,
    pub log: Option<PathBuf>,
}

impl Args {
    fn parse() -> Args {
        let mut a = Args::default();
        let mut it = std::env::args().skip(1);
        while let Some(flag) = it.next() {
            match flag.as_str() {
                "--silent" | "/S" => a.silent = true,
                "--desktop-shortcut" => a.desktop_shortcut = true,
                // electron-updater runs the setup with --updated [--force-run]. Treat an update
                // from Electron as a silent install that comes back as Rune; /S does the same.
                "--updated" => {
                    a.silent = true;
                    a.launch = true;
                }
                "--launch" | "--force-run" => a.launch = true,
                "--dir" => a.dir = it.next().map(PathBuf::from),
                "--log" => a.log = it.next().map(PathBuf::from),
                _ => {}
            }
        }
        a
    }

    pub fn log(&self, line: &str) {
        let Some(path) = &self.log else { return };
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
            writeln!(f, "[setup pid {}] {line}", std::process::id()).ok();
        }
    }
}

pub fn run() -> i32 {
    let args = Args::parse();
    let p = product();
    let Some(root) = args.dir.clone().or_else(|| win_install::default_root(&p)) else {
        args.log("no folder to install in");
        return 1;
    };
    if !args.silent {
        return crate::pages::run(&p, &root, &args);
    }
    match install(&p, &root, args.desktop_shortcut, &|line| args.log(line)) {
        Ok(()) if args.launch => launch(&root, &args),
        Ok(()) => {
            first_start(&root, &args.log).join().ok();
            0
        }
        Err(e) => {
            args.log(&format!("couldn't install: {e}"));
            1
        }
    }
}

pub fn running(root: &Path) -> bool {
    !win_install::running_under(root).is_empty()
}

pub fn install(p: &Product, root: &Path, desktop_shortcut: bool, log: &dyn Fn(&str)) -> Result<(), String> {
    if PAYLOAD.is_empty() {
        return Err("This setup was built without the app, so there's nothing to install.".into());
    }
    let started = std::time::Instant::now();
    log(&format!("installing {} {} into {}", p.name(), p.version(), root.display()));
    if !win_install::close_running(root, CLOSE_GRACE) {
        return Err(format!("{} is still running. Close it and try again.", p.name()));
    }
    let parent = root.parent().ok_or("The install folder has no parent folder.")?;
    std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let staging = beside(root, &format!("setup-{}", std::process::id()));
    let result = unpack(&staging).and_then(|app| swap(root, &app, log));
    win_install::remove_dir(&staging);
    result?;
    win_install::remove_dir(&beside(root, "staged"));
    if let Err(e) = win_install::write_receipt(root) {
        log(&e);
    }
    let unpacked = started.elapsed();
    let (changed, flushed) = std::thread::scope(|scope| {
        let writing = scope.spawn(|| flush(root));
        (win_install::register(p, root, desktop_shortcut), writing.join().unwrap_or_default())
    });
    let changed = changed?;
    log(&format!("Windows wrote {} programs to the disk in {} µs", flushed.0, flushed.1.as_micros()));
    log(&format!("registered {} (Start menu{}, Apps & features, {}://, notification identity)", p.name(), if desktop_shortcut { ", desktop" } else { "" }, p.scheme()));
    changed.iter().for_each(|line| log(line));
    log(&format!("installed in {} µs ({} µs to put the files in place, {} µs to register)", started.elapsed().as_micros(), unpacked.as_micros(), (started.elapsed() - unpacked).as_micros()));
    Ok(())
}

fn unpack(staging: &Path) -> Result<PathBuf, String> {
    win_install::remove_dir(staging);
    std::fs::create_dir_all(staging).map_err(|e| format!("{}: {e}", staging.display()))?;
    if tar_zst::is_zstd(PAYLOAD) {
        tar_zst::unpack_slice(PAYLOAD, staging, tar_zst::Policy { symlinks: false })?;
    } else {
        let zip = staging.join("payload.zip");
        std::fs::write(&zip, PAYLOAD).map_err(|e| format!("couldn't write the app: {e}"))?;
        let archive = std::fs::File::open(&zip).map_err(|e| format!("couldn't read the app: {e}"))?;
        let system = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        let out = Command::new(system.join("System32").join("tar.exe"))
            .args(["-xf", "-"])
            .current_dir(staging)
            .stdin(archive)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("couldn't run tar: {e}"))?;
        std::fs::remove_file(&zip).ok();
        if !out.status.success() {
            return Err(format!("couldn't unpack the app: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
    }
    if staging.join(EXE).is_file() {
        return Ok(staging.to_path_buf());
    }
    let dirs: Vec<PathBuf> = std::fs::read_dir(staging).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    match dirs.as_slice() {
        [one] if one.join(EXE).is_file() => Ok(one.clone()),
        _ => Err(format!("The app in this setup has no {EXE}.")),
    }
}

fn flush(root: &Path) -> (usize, Duration) {
    let started = std::time::Instant::now();
    let programs = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe") || x.eq_ignore_ascii_case("dll")))
        .filter(|path| OpenOptions::new().write(true).open(path).and_then(|file| file.sync_all()).is_ok())
        .count();
    (programs, started.elapsed())
}

fn swap(root: &Path, app: &Path, log: &dyn Fn(&str)) -> Result<(), String> {
    if !root.exists() {
        return rename(app, root).map_err(|e| format!("couldn't put the app in {}: {e}", root.display()));
    }
    let old = beside(root, &format!("old-{}", std::process::id()));
    rename(root, &old).map_err(|e| format!("couldn't move the installed version aside: {e}"))?;
    if let Err(e) = rename(app, root) {
        rename(&old, root).ok();
        return Err(format!("couldn't put the app in {}: {e}", root.display()));
    }
    log("replaced the installed version");
    win_install::remove_dir(&old);
    Ok(())
}

fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut last = None;
    for _ in 0..40 {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("rename failed")))
}

fn beside(root: &Path, what: &str) -> PathBuf {
    let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    root.parent().unwrap_or(root).join(format!(".{name}.{what}"))
}

fn app_exe(root: &Path) -> PathBuf {
    let axcode = root.join(AXCODE_EXE);
    if axcode.is_file() { axcode } else { root.join(EXE) }
}

pub fn first_start(root: &Path, log: &Option<PathBuf>) -> std::thread::JoinHandle<()> {
    let (exe, args) = (app_exe(root), Args { log: log.clone(), ..Args::default() });
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let child = Command::new(&exe).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW).spawn();
        match child {
            Ok(mut child) => {
                child.kill().ok();
                child.wait().ok();
                args.log(&format!("Windows checked {} in {} µs", exe.display(), started.elapsed().as_micros()));
            }
            Err(e) => args.log(&format!("couldn't check {} ahead: {e}", exe.display())),
        }
        let warm = Command::new(&exe)
            .arg("--warm-gpu")
            .env_remove("__COMPAT_LAYER")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS)
            .spawn();
        if let Err(e) = warm {
            args.log(&format!("couldn't warm the GPU's cache for {}: {e}", exe.display()));
        }    })
}
pub fn launch(root: &Path, args: &Args) -> i32 {
    let exe = app_exe(root);
    let home = std::env::var_os("USERPROFILE").map_or_else(|| root.to_path_buf(), PathBuf::from);
    match Command::new(&exe).current_dir(home).env_remove("__COMPAT_LAYER").creation_flags(DETACHED_PROCESS).spawn() {
        Ok(child) => {
            args.log(&format!("started {} (pid {})", exe.display(), child.id()));
            0
        }
        Err(e) => {
            args.log(&format!("couldn't start {}: {e}", exe.display()));
            1
        }
    }
}