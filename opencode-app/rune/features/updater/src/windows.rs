
pub(super) mod bundle;
pub(super) mod receipt;

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use super::engine::{Engine, Facts};
use super::feed;
use super::platform::Platform;
use super::protocol::{ArchiveFormat, Target};

pub const EXE: &str = "opencode-desktop.exe";

pub const EXPECTED_PUBLISHER: &str = "Anomaly Innovations, Inc https://anoma.ly/";

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

static SEQ: AtomicU64 = AtomicU64::new(1);

struct Staged {
    version: String,
    sha256: String,
    dir: PathBuf,
}

enum Trust {
    Publisher,
    Anything,
    Feed,
}

pub struct Windows {
    engine: Engine,
    version: String,
    root: PathBuf,
    trust: Trust,
    owned: bool,
    staged: Mutex<Option<Staged>>,
    args: Vec<std::ffi::OsString>,
}

pub fn platform(exe: &Path, version: &str, build_channel: &str, updates: PathBuf) -> Option<Windows> {
    let (service, trust) = match feed::debug_feed() {
        Some(url) if feed::loopback(&url) => (url, Trust::Anything),
        Some(url) => (url, Trust::Publisher),
        None if build_channel != "local" => (feed::WINDOWS_SERVICE_URL.to_owned(), Trust::Feed),
        None => return None,
    };
    if !feed::allowed_update_url(&service) {
        log(&format!("updater: off: refusing insecure feed URL {service}"));
        return None;
    }
    if updates_disabled_by_policy() {
        log(&format!(r"updater: off (DisableUpdates is set under {POLICY_KEY})"));
        return None;
    }
    let root = exe.parent()?.to_path_buf();
    let owned = owned(&root, &trust);
    sweep(&root, &updates);
    let _ = receipt::at(&root);
    let facts = Facts { version: version.to_owned(), channel: feed::feed_channel(), service, updates };
    let args = rune::tooling::without_relaunch_drops(std::env::args_os().skip(1).collect());
    Some(Windows { engine: Engine::new(facts), version: version.to_owned(), root, trust, owned, staged: Mutex::new(None), args })
}

const POLICY_KEY: &str = r"SOFTWARE\Policies\Anomaly\OpenCode";

fn updates_disabled_by_policy() -> bool {
    [windows_registry::LOCAL_MACHINE, windows_registry::CURRENT_USER]
        .into_iter()
        .any(|hive| hive.open(POLICY_KEY).and_then(|key| key.get_u32("DisableUpdates")).is_ok_and(|v| v != 0))
}

const PORTABLE_MARKER: &str = ".rune-portable-complete";

fn owned(root: &Path, trust: &Trust) -> bool {
    if matches!(trust, Trust::Anything) || win_install::has_receipt(root) || root.join(PORTABLE_MARKER).is_file() {
        return true;
    }
    if !win_install::installed_by_setup(root) {
        log(&format!("updater: {} has no install receipt; updates link to the setup", root.display()));
        return false;
    }
    match win_install::write_receipt(root) {
        Ok(()) => {
            log(&format!("updater: wrote the install receipt for {}", root.display()));
            true
        }
        Err(e) => {
            log(&format!("updater: {e}; updates link to the setup"));
            false
        }
    }
}

impl Platform for Windows {
    fn version(&self) -> &str {
        &self.version
    }

    fn check(&self) -> Result<Option<super::machine::Target>, String> {
        if let Some(installed) = receipt::at(&self.root)
            && installed.version != self.version
        {
            return Ok(Some(super::machine::Target::Installed(installed.version)));
        }
        let Some(version) = self.engine.check()? else { return Ok(None) };
        if !self.owned || check_replaceable(&self.root).is_err() {
            let url = super::protocol::release_page(&version).unwrap_or_else(|| self.download_url());
            return Ok(Some(super::machine::Target::External { version, url }));
        }
        Ok(Some(super::machine::Target::Restart(version)))
    }

    fn stage(&self, progress: &dyn Fn(u64, u64)) -> Result<(), String> {
        let found = self.engine.found().ok_or_else(|| "No update to download".to_owned())?;
        let matched_staged = receipt::staged_dir_if_matches(&self.root, &found.version, &found.target.sha256)
            .map(|dir| (found.target.sha256.clone(), dir))
            .or_else(|| {
                let fb = found.fallback.as_ref()?;
                receipt::staged_dir_if_matches(&self.root, &found.version, &fb.sha256).map(|dir| (fb.sha256.clone(), dir))
            });
        if let Some((sha256, staged_dir)) = matched_staged {
            self.verify_quick(&staged_dir)?;
            first_start(&staged_dir.join(EXE));
            *self.staged.lock().unwrap_or_else(|e| e.into_inner()) = Some(Staged { version: found.version, sha256, dir: staged_dir });
            return Ok(());
        }
        if let Ok(staged) = self.staged.lock()
            && let Some(st) = staged.as_ref()
            && (st.sha256 == found.target.sha256
                || found.fallback.as_ref().is_some_and(|fb| st.sha256 == fb.sha256))
            && st.dir.join(EXE).is_file()
        {
            return Ok(());
        }
        check_replaceable(&self.root)?;
        let staged = match self.stage_target(&found.version, &found.target, progress) {
            Ok(staged) => staged,
            Err(primary_err) if found.target.format == ArchiveFormat::TarZst => {
                let Some(fallback) = found.fallback.as_ref().filter(|fb| fb.format == ArchiveFormat::Zip) else {
                    return Err(primary_err);
                };
                log(&format!("updater: tar.zst staging failed ({primary_err}); retrying with legacy zip fallback"));
                self.stage_target_archive(&found.version, fallback, progress)?
            }
            Err(err) => return Err(err),
        };
        log(&format!("updater: {} staged in {}", staged.version, staged.dir.display()));
        if let Ok(mut slot) = self.staged.lock() {
            *slot = Some(staged);
        }
        Ok(())
    }

    fn install(&self) -> Result<(), String> {
        self.hand_off(true)
    }

    fn installs_on_quit(&self) -> bool {
        self.owned && super::install_on_quit_enabled()
    }

    fn install_on_quit(&self) {
        if let Err(e) = self.hand_off(false) {
            log(&format!("updater: couldn't install on quit: {e}"));
        }
    }

    fn take_last_error(&self) -> Option<String> {
        let installed = receipt::at(&self.root).map(|r| r.version);
        receipt::take_apply_failure(&self.engine.facts.updates, &self.version, installed.as_deref())
    }

    fn external(&self) -> bool {
        true
    }

    fn external_install(&self, url: &str) -> Result<(), String> {
        let url = url.trim();
        if !feed::allowed_update_url(url) || !browser_policy::is_safe_os_external_url(url) {
            return Err("Refusing unsafe update URL".into());
        }
        if harness_log::record("openExternal", &[("url", url)]) {
            return Ok(());
        }
        let system = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        match Command::new(system.join("System32").join("rundll32.exe")).arg("url.dll,FileProtocolHandler").arg(url).creation_flags(CREATE_NO_WINDOW).status() {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(format!("Could not open the download ({s})")),
            Err(e) => Err(format!("Could not open the download: {e}")),
        }
    }
}

impl Windows {
    fn stage_target(&self, version: &str, target: &Target, progress: &dyn Fn(u64, u64)) -> Result<Staged, String> {
        if let Some(res) = self.stage_target_patch(version, target, progress) {
            match res {
                Ok(staged) => return Ok(staged),
                Err(why) => log(&format!("updater: delta patch failed ({why}); falling back to full archive")),
            }
        }
        self.stage_target_archive(version, target, progress)
    }

    fn stage_target_patch(&self, version: &str, target: &Target, progress: &dyn Fn(u64, u64)) -> Option<Result<Staged, String>> {
        let patch = self.engine.matching_patch(target)?;
        let updates = &self.engine.facts.updates;
        if let Err(e) = std::fs::create_dir_all(updates) {
            return Some(Err(format!("could not create update dir: {e}")));
        }
        let pid = std::process::id();
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let download = updates.join(format!("download-{pid}-{seq}"));
        let unpack = beside(&self.root, &format!("staging-{pid}-{seq}"));
        let result: Result<Staged, String> = (|| {
            std::fs::create_dir_all(&download).map_err(|e| format!("could not create download dir: {e}"))?;
            std::fs::create_dir_all(&unpack).map_err(|e| format!("could not create unpack dir: {e}"))?;
            let patch_path = download.join("update.ocpatch");
            self.engine.download_patch(&patch, &patch_path, progress)?;
            let stats = update_delta::apply_patch(&self.root, &patch_path, &unpack, Some(&patch.from_sha256), Some(&target.sha256))?;
            std::fs::remove_file(&patch_path).ok();
            self.verify(&unpack)?;
            self.verify_reconstructed_version(&unpack, version)?;
            log(&format!(
                "updater: applied delta for {version} ({} bytes vs {} full; {} copied, {} patched, {} replaced)",
                patch.size, target.size, stats.copied_files, stats.patched_files, stats.replaced_files
            ));
            let dest = beside(&self.root, &format!("ready-{}-{pid}-{seq}", target.sha256));
            if std::fs::symlink_metadata(&dest).is_ok() {
                return Err(format!("could not stage the update: stage path {} already exists", dest.display()));
            }
            std::fs::rename(&unpack, &dest).map_err(|e| format!("could not stage the update: {e}"))?;
            receipt::stage(&dest, version, &target.sha256)?;
            flush(&dest);
            first_start(&dest.join(EXE));
            Ok(Staged { version: version.to_owned(), sha256: target.sha256.clone(), dir: dest })
        })();
        std::fs::remove_dir_all(&download).ok();
        std::fs::remove_dir_all(&unpack).ok();
        Some(result)
    }

    fn verify_reconstructed_version(&self, app: &Path, expected_version: &str) -> Result<(), String> {
        let mut child = Command::new(app.join(EXE))
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("could not run reconstructed {EXE} --version: {e}"))?;
        let deadline = rune::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    if !status.success() {
                        return Err(format!("reconstructed {EXE} --version exited with {status}"));
                    }
                    let mut raw = String::new();
                    if let Some(mut stdout) = child.stdout.take() {
                        use std::io::Read as _;
                        stdout.read_to_string(&mut raw).ok();
                    }
                    let reported = raw.trim();
                    let expected = format!("opencode-rune {expected_version} ({})", self.engine.facts.channel);
                    let matches = match self.trust {
                        Trust::Publisher => reported == expected,
                        Trust::Anything | Trust::Feed => reported == expected || reported.starts_with(&format!("opencode-rune {expected_version} (")),
                    };
                    if !matches {
                        return Err(format!("reconstructed binary reported '{reported}', expected '{expected}'"));
                    }
                    return Ok(());
                }
                Ok(None) if rune::time::Instant::now() >= deadline => {
                    child.kill().ok();
                    child.wait().ok();
                    return Err(format!("reconstructed {EXE} --version timed out"));
                }
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
                Err(e) => return Err(format!("failed waiting on reconstructed {EXE} --version: {e}")),
            }
        }
    }

    fn stage_target_archive(&self, version: &str, target: &Target, progress: &dyn Fn(u64, u64)) -> Result<Staged, String> {
        let updates = &self.engine.facts.updates;
        std::fs::create_dir_all(updates).map_err(|e| format!("could not create update dir: {e}"))?;
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let download = updates.join(format!("download-{}-{seq}", std::process::id()));
        let unpack = beside(&self.root, &format!("staging-{}-{seq}", std::process::id()));
        let result: Result<Staged, String> = (|| {
            std::fs::create_dir_all(&download).map_err(|e| format!("could not create download dir: {e}"))?;
            let ext = match target.format {
                ArchiveFormat::TarZst => "tar.zst",
                ArchiveFormat::Zip => "zip",
            };
            let archive = download.join(format!("update.{ext}"));
            self.engine.download_target(target, &archive, progress)?;
            log(&format!("updater: downloaded {version} ({} bytes, SHA-256 {} matches)", target.size, target.sha256));
            std::fs::create_dir_all(&unpack).map_err(|e| format!("could not create unpack dir: {e}"))?;
            match target.format {
                ArchiveFormat::TarZst => tar_zst::unpack_file(&archive, &unpack, tar_zst::Policy { symlinks: false })?,
                ArchiveFormat::Zip => unpack_zip(&archive, &unpack)?,
            }
            let app = locate(&unpack)?;
            self.verify(&app)?;
            let dest = beside(&self.root, &format!("ready-{}-{}-{seq}", target.sha256, std::process::id()));
            if std::fs::symlink_metadata(&dest).is_ok() {
                return Err(format!("could not stage the update: stage path {} already exists", dest.display()));
            }
            std::fs::rename(&app, &dest).map_err(|e| format!("could not stage the update: {e}"))?;
            receipt::stage(&dest, version, &target.sha256)?;
            flush(&dest);
            first_start(&dest.join(EXE));
            Ok(Staged { version: version.to_owned(), sha256: target.sha256.clone(), dir: dest })
        })();
        std::fs::remove_dir_all(&download).ok();
        std::fs::remove_dir_all(&unpack).ok();
        result
    }

    fn download_url(&self) -> String {
        let facts = &self.engine.facts;
        format!("{}/{}/{}/{}/{}-setup", facts.service.trim_end_matches('/'), super::protocol::APP_NAME, super::protocol::ARTIFACT_NAME, facts.channel, feed::target_name())
    }

    fn verify(&self, app: &Path) -> Result<(), String> {
        if !app.join(EXE).is_file() {
            return Err(format!("the update has no {EXE}"));
        }
        let mut files = Vec::new();
        binaries(app, &mut files);
        for file in &files {
            let name = file.strip_prefix(app).unwrap_or(file).display().to_string();
            match (authenticode::signer(file), &self.trust) {
                (Ok(signer), _) if signer == EXPECTED_PUBLISHER => {}
                (Ok(signer), Trust::Anything) => log(&format!("updater: {name} is signed by {signer}; allowed from a local feed")),
                (Err(e), Trust::Anything) => log(&format!("updater: {name}: {e}; allowed from a local feed")),
                (Ok(signer), Trust::Publisher | Trust::Feed) => return Err(format!("{name} is signed by {signer}, not {EXPECTED_PUBLISHER}")),
                (Err(e), Trust::Publisher) => return Err(format!("the update couldn't be verified: {name}: {e}")),
                (Err(_), Trust::Feed) => {}
            }
        }
        log(&format!("updater: checked the signatures of {} files", files.len()));
        Ok(())
    }

    fn hand_off(&self, relaunch: bool) -> Result<(), String> {
        rune::marks::mark("update.handoff.start");
        let staged = self.staged.lock().ok().and_then(|s| s.as_ref().map(|s| (s.version.clone(), s.sha256.clone(), s.dir.clone()))).ok_or_else(|| "No staged update ready to install.".to_owned())?;
        let (version, sha256, dir) = staged;
        if receipt::at(&self.root).is_some_and(|r| r.version == version && r.sha256 == sha256) {
            if relaunch {
                return Err(format!("{version} is already installed; quit and reopen OpenCode to use it."));
            }
            return Ok(());
        }
        self.verify_quick(&dir)?;
        rune::marks::mark("update.handoff.verified");
        if self.root.join(win_install::RECEIPT).is_file() {
            std::fs::copy(self.root.join(win_install::RECEIPT), dir.join(win_install::RECEIPT)).map_err(|e| format!("could not carry the install receipt: {e}"))?;
        }
        if self.root.join(PORTABLE_MARKER).is_file() {
            std::fs::copy(self.root.join(PORTABLE_MARKER), dir.join(PORTABLE_MARKER)).map_err(|e| format!("could not carry the portable marker: {e}"))?;
        }
        rune::marks::mark("update.handoff.receipt");
        let updates = &self.engine.facts.updates;
        let helper = updates.join(format!("opencode-update-helper-{}.exe", std::process::id()));
        std::fs::remove_file(&helper).ok();
        std::fs::hard_link(dir.join(EXE), &helper)
            .or_else(|_| std::fs::copy(dir.join(EXE), &helper).map(drop))
            .map_err(|e| format!("could not prepare the update: {e}"))?;
        rune::marks::mark("update.handoff.linked");
        let mut cmd = Command::new(&helper);
        cmd.arg("--apply-update")
            .arg("--wait")
            .arg(std::process::id().to_string())
            .arg("--root")
            .arg(&self.root)
            .arg("--staged")
            .arg(&dir)
            .arg("--exe")
            .arg(EXE)
            .arg("--version")
            .arg(&version)
            .arg("--sha256")
            .arg(&sha256)
            .arg("--updates")
            .arg(updates)
            .arg("--cwd")
            .arg(std::env::current_dir().unwrap_or_else(|_| self.root.clone()));
        if relaunch {
            cmd.arg("--relaunch");
        }
        cmd.arg("--").args(&self.args).current_dir(updates).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW;
        let child = cmd.creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB).spawn().or_else(|_| cmd.creation_flags(flags).spawn()).map_err(|e| format!("could not start the update: {e}"))?;
        rune::marks::mark("update.handoff.spawned");
        log(&format!("updater: helper {} (pid {}) installs {version} after this process exits{}", helper.display(), child.id(), if relaunch { ", then restarts" } else { "" }));
        Ok(())
    }

    fn verify_quick(&self, dir: &Path) -> Result<(), String> {
        let exe = dir.join(EXE);
        if !exe.is_file() {
            return Err(format!("the staged update lost {}", exe.display()));
        }
        match (authenticode::signer(&exe), &self.trust) {
            (Ok(signer), Trust::Publisher | Trust::Feed) if signer != EXPECTED_PUBLISHER => Err(format!("the staged update is signed by {signer}, not {EXPECTED_PUBLISHER}")),
            (Err(e), Trust::Publisher) => Err(format!("the staged update couldn't be verified: {e}")),
            _ => Ok(()),
        }
    }
}

fn flush(dir: &Path) {
    let started = rune::time::Instant::now();
    let mut files = Vec::new();
    binaries(dir, &mut files);
    let flushed = files.iter().filter(|path| std::fs::OpenOptions::new().write(true).open(path).and_then(|file| file.sync_all()).is_ok()).count();
    log(&format!("updater: {flushed} of {} staged programs and libraries are on the disk after {} us", files.len(), started.elapsed().as_micros()));
}

fn first_start(exe: &Path) {
    let started = rune::time::Instant::now();
    let child = Command::new(exe).arg("--version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW).spawn();
    match child {
        Ok(mut child) => {
            let exited = (0..1_000).any(|_| {
                let done = matches!(child.try_wait(), Ok(Some(_)));
                if !done {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                done
            });
            if !exited {
                child.kill().ok();
                child.wait().ok();
            }
            log(&format!("updater: the staged {EXE} ran once ({}) in {} us", if exited { "its library loaded" } else { "ended after 10 s" }, started.elapsed().as_micros()));
        }
        Err(e) => log(&format!("updater: the staged {EXE} could not be run ahead: {e}")),
    }
}
pub fn beside(root: &Path, what: &str) -> PathBuf {
    let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    root.parent().unwrap_or(root).join(format!(".{name}.{what}"))
}

fn check_replaceable(root: &Path) -> Result<(), String> {
    let parent = root.parent().ok_or_else(|| "The install folder has no parent folder.".to_owned())?;
    let probe = parent.join(format!(".opencode-rune-update-probe-{}", std::process::id()));
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .map(drop)
        .and_then(|()| std::fs::remove_file(&probe))
        .map_err(|_| format!("{} is not writable, so OpenCode can't update itself there.", parent.display()))
}

fn unpack_zip(zip: &Path, into: &Path) -> Result<(), String> {
    let system = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let archive = std::fs::File::open(zip).map_err(|e| format!("could not open update archive: {e}"))?;
    let out = Command::new(system.join("System32").join("tar.exe"))
        .args(["-xf", "-"])
        .current_dir(into)
        .stdin(archive)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("failed to run tar: {e}"))?;
    if !out.status.success() {
        return Err(format!("could not unpack update archive: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(())
}

fn locate(unpacked: &Path) -> Result<PathBuf, String> {
    if unpacked.join(EXE).is_file() {
        return Ok(unpacked.to_path_buf());
    }
    let dirs: Vec<PathBuf> = std::fs::read_dir(unpacked).map_err(|e| format!("could not read unpacked dir: {e}"))?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    match dirs.as_slice() {
        [one] if one.join(EXE).is_file() => Ok(one.clone()),
        _ => Err(format!("the update archive has no {EXE}")),
    }
}

fn binaries(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            binaries(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe") || x.eq_ignore_ascii_case("dll")) {
            out.push(p);
        }
    }
}

fn sweep(root: &Path, updates: &Path) {
    repair_interrupted(root);
    let mut helper_running = false;
    if let Ok(entries) = std::fs::read_dir(updates) {
        for e in entries.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if let Some(pid) = n.strip_prefix("download-").and_then(|s| s.split_once('-')).and_then(|(p, _)| p.parse::<u32>().ok())
                && bundle::process_gone(pid)
            {
                std::fs::remove_dir_all(e.path()).ok();
            } else if let Some(rest) = n.strip_prefix("opencode-update-helper-") {
                let waiting = rest.strip_suffix(".exe").and_then(|pid| pid.parse::<u32>().ok()).is_some_and(|pid| pid != std::process::id() && !bundle::process_gone(pid));
                if waiting || std::fs::remove_file(e.path()).is_err() {
                    helper_running = true;
                }
            }
        }
    }
    let root_intact = root.join(EXE).is_file();
    let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let keep_ready = receipt::staged()
        .and_then(|st| st.staged_path(root).file_name().map(|n| n.to_string_lossy().into_owned()));
    if let Some(parent) = root.parent()
        && let Ok(entries) = std::fs::read_dir(parent)
    {
        let old_prefix = format!(".{name}.old-");
        let staging_prefix = format!(".{name}.staging-");
        let ready_prefix = format!(".{name}.ready-");
        let entries: Vec<(String, PathBuf)> = entries.flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e.path())).collect();
        let swap_in_progress = entries
            .iter()
            .any(|(n, _)| n.strip_prefix(&old_prefix).and_then(|pid| pid.parse::<u32>().ok()).is_some_and(|pid| !bundle::process_gone(pid)));
        for (n, path) in &entries {
            if root_intact
                && let Some(pid) = n.strip_prefix(&old_prefix).and_then(|pid| pid.parse::<u32>().ok())
                && bundle::process_gone(pid)
            {
                bundle::retire(path).ok();
            } else if let Some(pid) = n.strip_prefix(&staging_prefix).and_then(|s| s.split_once('-')).and_then(|(p, _)| p.parse::<u32>().ok())
                && bundle::process_gone(pid)
            {
                bundle::retire(path).ok();
            } else if root_intact
                && !swap_in_progress
                && !helper_running
                && let Some(rest) = n.strip_prefix(&ready_prefix)
                && keep_ready.as_deref().is_none_or(|k| !k.eq_ignore_ascii_case(n))
            {
                let live_owner = rest
                    .split_once('-')
                    .and_then(|(_, tail)| tail.split_once('-'))
                    .and_then(|(pid, _)| pid.parse::<u32>().ok())
                    .is_some_and(|pid| pid == std::process::id() || !bundle::process_gone(pid));
                if !live_owner {
                    bundle::retire(path).ok();
                }
            }
        }
    }
}

fn repair_interrupted(root: &Path) {
    if root.exists() {
        return;
    }
    let Some(parent) = root.parent() else { return };
    let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let Ok(entries) = std::fs::read_dir(parent) else { return };
    let mut dead_old: Option<PathBuf> = None;
    for e in entries.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if let Some(pid) = n.strip_prefix(&format!(".{name}.old-")).and_then(|p| p.parse::<u32>().ok())
            && bundle::process_gone(pid)
            && e.path().join(EXE).is_file()
        {
            dead_old = Some(e.path());
            break;
        }
    }
    let Some(old) = dead_old else { return };
    if let Some(st) = receipt::staged() {
        let staged_dir = st.staged_path(root);
        if bundle::matches_id(&staged_dir, &st.bundle) && std::fs::rename(&staged_dir, root).is_ok() {
            log(&format!("updater: completed interrupted swap of {} into {}", st.version, root.display()));
            return;
        }
    }
    if std::fs::rename(&old, root).is_ok() {
        log(&format!("updater: restored {} from {}", root.display(), old.display()));
    }
}

fn log(message: &str) {
    eprintln!("{message}");
}
