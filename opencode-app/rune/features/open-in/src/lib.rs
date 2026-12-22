
#![cfg_attr(not(target_os = "windows"), forbid(unsafe_code))]

pub mod drag;
#[cfg(target_os = "windows")]
pub mod windows;

use std::cell::Cell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use rune::{DragItem, Latest, Tx, Waker};
use serde::Serialize;
use serde_json::{Value, json};

pub const FINDER: &str = "finder";
pub const STORAGE_NS: &str = "plugin.file";
pub const STORAGE_KEY: &str = "openInApp";

pub struct OpenApp {
    pub id: &'static str,
    pub label: opencode_i18n::Key,
    pub icon: &'static str,
    pub open_with: &'static str,
}

const fn app(id: &'static str, label: opencode_i18n::Key, icon: &'static str, open_with: &'static str) -> OpenApp {
    OpenApp { id, label, icon, open_with }
}

#[cfg(target_os = "macos")]
pub const APPS: &[OpenApp] = &[
    app("vscode", opencode_i18n::key!("plugin.file.open.app.vscode"), "vscode", "com.microsoft.VSCode"),
    app("cursor", opencode_i18n::key!("plugin.file.open.app.cursor"), "cursor", "com.todesktop.230313mzl4w4u92"),
    app("zed", opencode_i18n::key!("plugin.file.open.app.zed"), "zed", "dev.zed.Zed"),
    app("textmate", opencode_i18n::key!("plugin.file.open.app.textmate"), "textmate", "com.macromates.TextMate"),
    app("antigravity", opencode_i18n::key!("plugin.file.open.app.antigravity"), "antigravity", "com.google.antigravity"),
    app("terminal", opencode_i18n::key!("plugin.file.open.app.terminal"), "terminal", "com.apple.Terminal"),
    app("iterm2", opencode_i18n::key!("plugin.file.open.app.iterm2"), "iterm2", "com.googlecode.iterm2"),
    app("ghostty", opencode_i18n::key!("plugin.file.open.app.ghostty"), "ghostty", "com.mitchellh.ghostty"),
    app("warp", opencode_i18n::key!("plugin.file.open.app.warp"), "warp", "dev.warp.Warp-Stable"),
    app("xcode", opencode_i18n::key!("plugin.file.open.app.xcode"), "xcode", "com.apple.dt.Xcode"),
    app("android-studio", opencode_i18n::key!("plugin.file.open.app.androidStudio"), "android-studio", "com.google.android.studio"),
    app("sublime-text", opencode_i18n::key!("plugin.file.open.app.sublimeText"), "sublime-text", "com.sublimetext.4"),
];

#[cfg(target_os = "windows")]
pub const APPS: &[OpenApp] = &[
    app("vscode", opencode_i18n::key!("plugin.file.open.app.vscode"), "vscode", "code"),
    app("cursor", opencode_i18n::key!("plugin.file.open.app.cursor"), "cursor", "cursor"),
    app("zed", opencode_i18n::key!("plugin.file.open.app.zed"), "zed", "zed"),
    app("powershell", opencode_i18n::key!("plugin.file.open.app.powershell"), "powershell", "powershell"),
    app("windows-terminal", opencode_i18n::key!("plugin.file.open.app.windowsTerminal"), "windows-terminal", "wt"),
    app("pwsh", opencode_i18n::key!("rune.openIn.powershell7"), "powershell", "pwsh"),
    app("sublime-text", opencode_i18n::key!("plugin.file.open.app.sublimeText"), "sublime-text", "Sublime Text"),
];

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub const APPS: &[OpenApp] = &[
    app("vscode", opencode_i18n::key!("plugin.file.open.app.vscode"), "vscode", "code"),
    app("cursor", opencode_i18n::key!("plugin.file.open.app.cursor"), "cursor", "cursor"),
    app("zed", opencode_i18n::key!("plugin.file.open.app.zed"), "zed", "zed"),
    app("sublime-text", opencode_i18n::key!("plugin.file.open.app.sublimeText"), "sublime-text", "Sublime Text"),
];

#[cfg(target_os = "macos")]
const FILE_MANAGER: (opencode_i18n::Key, &str) = (opencode_i18n::key!("plugin.file.open.finder"), "finder");
#[cfg(target_os = "windows")]
const FILE_MANAGER: (opencode_i18n::Key, &str) = (opencode_i18n::key!("plugin.file.open.fileExplorer"), "file-explorer");
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const FILE_MANAGER: (opencode_i18n::Key, &str) = (opencode_i18n::key!("plugin.file.open.fileManager"), "finder");

pub fn label_of(id: &str) -> &'static str {
    opencode_i18n::I18N.text(APPS.iter().find(|a| a.id == id).map_or(FILE_MANAGER.0, |a| a.label))
}

pub fn icon_of(id: &str) -> &'static str {
    APPS.iter().find(|a| a.id == id).map_or(FILE_MANAGER.1, |a| a.icon)
}

pub fn file_manager_label() -> &'static str {
    opencode_i18n::I18N.text(FILE_MANAGER.0)
}

pub fn file_manager_icon() -> &'static str {
    FILE_MANAGER.1
}

pub trait Launcher: Send + Sync + 'static {
    fn installed(&self, apps: &[&'static str]) -> Vec<&'static str>;
    fn open(&self, path: &str, app: Option<&str>) -> Result<(), String>;
    fn reveal(&self, path: &str) -> Result<(), String>;
}

#[cfg(not(target_os = "windows"))]
#[derive(Default)]
pub struct Mac;

#[cfg(not(any(target_os = "windows", target_arch = "wasm32")))]
fn run(cmd: &mut std::process::Command) -> Result<String, String> {
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

#[cfg(not(target_os = "windows"))]
impl Launcher for Mac {
    fn installed(&self, bundles: &[&'static str]) -> Vec<&'static str> {
        #[cfg(target_os = "macos")]
        {
            let list = bundles.iter().map(|b| format!("\"{b}\"")).collect::<Vec<_>>().join(",");
            let script = format!(
                "ObjC.import('AppKit');[{list}].filter(function(i){{return !$.NSWorkspace.sharedWorkspace.URLForApplicationWithBundleIdentifier(i).isNil()}}).join('\\n')"
            );
            let out = run(std::process::Command::new("/usr/bin/osascript").args(["-l", "JavaScript", "-e", &script])).unwrap_or_default();
            bundles.iter().copied().filter(|b| out.lines().any(|l| l == *b)).collect()
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = bundles;
            Vec::new()
        }
    }

    fn open(&self, path: &str, bundle: Option<&str>) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let verified = browser_policy::verify_local_path(path).map_err(|e| e.to_string())?;
            let Some(b) = bundle else {
                return self.reveal(&verified.path);
            };
            if !APPS.iter().any(|a| a.open_with == b) {
                return Err("Unknown external application".into());
            }
            if harness_log::record("openIn", &[("path", &verified.path), ("app", b)]) {
                return Ok(());
            }
            if rune::is_headless() {
                return Ok(());
            }
            #[cfg(target_os = "macos")]
            {
                run(std::process::Command::new("/usr/bin/open").args(["-b", b, "--", &verified.path])).map(|_| ())
            }
            #[cfg(not(target_os = "macos"))]
            {
                run(std::process::Command::new(b).args(["--", &verified.path])).map(|_| ())
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (path, bundle);
            Err("Opening local applications is not supported in the browser".into())
        }
    }

    fn reveal(&self, path: &str) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let verified = browser_policy::verify_local_path(path).map_err(|e| e.to_string())?;
            if harness_log::record("reveal", &[("path", &verified.path)]) {
                return Ok(());
            }
            if rune::is_headless() {
                return Ok(());
            }
            harness_log::reveal(&verified.path).map(|_| ()).map_err(|e| e.to_string())
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = path;
            Err("Revealing local files is not supported in the browser".into())
        }
    }
}

#[cfg(target_os = "windows")]
pub type SystemLauncher = windows::Win;
#[cfg(not(target_os = "windows"))]
pub type SystemLauncher = Mac;

pub struct Fixed(pub Vec<&'static str>);

impl Launcher for Fixed {
    fn installed(&self, apps: &[&'static str]) -> Vec<&'static str> {
        apps.iter()
            .copied()
            .filter(|b| self.0.iter().any(|a| APPS.iter().any(|x| x.id == *a && x.open_with == *b)))
            .collect()
    }

    fn open(&self, _: &str, _: Option<&str>) -> Result<(), String> {
        Ok(())
    }

    fn reveal(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

enum Installed {
    Unknown { wanted: Cell<bool> },
    Known(Vec<&'static str>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum LaunchState {
    #[default]
    Idle,
    Launching,
}

struct Arrived {
    detect: bool,
    found: Option<Vec<&'static str>>,
    done: Option<Result<(), String>>,
}

pub struct OpenIn {
    launcher: Arc<dyn Launcher>,
    found: Latest<Vec<&'static str>>,
    done: Latest<Result<(), String>>,
    installed: Installed,
    chosen: Option<String>,
    launch: LaunchState,
    dragged: drag::DragTracker,
}

static FOUND: Mutex<Option<Vec<&'static str>>> = Mutex::new(None);

const MAX_PINNED_ROOTS: usize = 4096;

static PINNED_ROOTS: OnceLock<Mutex<HashMap<String, browser_policy::LocalWorkspaceRoot>>> = OnceLock::new();

fn pin_key(raw: &str) -> String {
    let mut norm = raw.trim().replace('\\', "/");
    while norm.len() > 1 && norm.ends_with('/') && !(norm.len() == 3 && norm.as_bytes()[1] == b':') {
        norm.pop();
    }
    if cfg!(any(windows, target_os = "macos")) {
        norm.to_ascii_lowercase()
    } else {
        norm
    }
}

pub fn pinned_local_root_status(raw_dir: &str, home: Option<&str>) -> browser_policy::LocalWorkspaceRoot {
    let key = pin_key(raw_dir);
    if key.is_empty() {
        return browser_policy::LocalWorkspaceRoot::Unsafe;
    }
    let lock = PINNED_ROOTS.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let map = lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cached) = map.get(&key) {
            return cached.clone();
        }
        if map.len() >= MAX_PINNED_ROOTS {
            return browser_policy::LocalWorkspaceRoot::Unsafe;
        }
    }
    let resolved = browser_policy::resolve_local_workspace_root_status(raw_dir, home);
    let mut map = lock.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(cached) = map.get(&key) {
        return cached.clone();
    }
    if map.len() >= MAX_PINNED_ROOTS {
        return browser_policy::LocalWorkspaceRoot::Unsafe;
    }
    if let browser_policy::LocalWorkspaceRoot::Safe(ref physical) = resolved {
        let phys_key = pin_key(physical);
        if !phys_key.is_empty() && phys_key != key && map.len() + 1 < MAX_PINNED_ROOTS {
            map.entry(phys_key).or_insert_with(|| browser_policy::LocalWorkspaceRoot::Safe(physical.clone()));
        }
    }
    map.insert(key, resolved.clone());
    resolved
}

pub fn pinned_local_root(raw_dir: &str, home: Option<&str>) -> Option<String> {
    match pinned_local_root_status(raw_dir, home) {
        browser_policy::LocalWorkspaceRoot::Safe(path) => Some(path),
        _ => None,
    }
}

impl Default for OpenIn {
    fn default() -> Self {
        Self::with(Arc::new(SystemLauncher::default()))
    }
}

impl OpenIn {
    pub fn with(launcher: Arc<dyn Launcher>) -> Self {
        Self {
            launcher,
            found: Latest::default(),
            done: Latest::default(),
            installed: Installed::Unknown { wanted: Cell::new(false) },
            chosen: None,
            launch: LaunchState::Idle,
            dragged: drag::DragTracker::default(),
        }
    }

    pub fn take_dragged_rel(&self, path: &Path) -> Option<String> {
        self.dragged.take(path)
    }

    pub fn fixed(apps: Vec<&'static str>) -> Self {
        Self::with(Arc::new(Fixed(apps)))
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.found.set_waker(waker.clone());
        self.done.set_waker(waker);
    }

    pub fn detect(&mut self) {
        if let Some(found) = FOUND.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            self.installed = Installed::Known(APPS.iter().filter(|a| found.contains(&a.open_with)).map(|a| a.id).collect());
            return;
        }
        let launcher = self.launcher.clone();
        self.found.request((), move |()| {
            let apps: Vec<&'static str> = APPS.iter().map(|a| a.open_with).collect();
            launcher.installed(&apps)
        });
    }

    fn arrived(&self) -> Option<Arrived> {
        let detect = match &self.installed {
            Installed::Unknown { wanted } => wanted.take(),
            Installed::Known(_) => false,
        };
        let (found, done) = (self.found.take(), self.done.take());
        (detect || found.is_some() || done.is_some()).then_some(Arrived { detect, found, done })
    }

    fn apply_arrived(&mut self, arrived: Arrived) -> (bool, Option<String>) {
        let mut changed = false;
        if arrived.detect {
            self.detect();
            changed |= matches!(self.installed, Installed::Known(_));
        }
        if let Some(found) = arrived.found {
            *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = Some(found.clone());
            self.installed = Installed::Known(APPS.iter().filter(|a| found.contains(&a.open_with)).map(|a| a.id).collect());
            changed = true;
        }
        let mut err = None;
        if let Some(r) = arrived.done {
            self.launch = LaunchState::Idle;
            changed = true;
            err = r.err();
        }
        (changed, err)
    }

    pub fn options(&self) -> Vec<(&'static str, &'static str)> {
        if let Installed::Unknown { wanted } = &self.installed {
            wanted.set(true);
        }
        self.listed()
    }

    pub fn listed(&self) -> Vec<(&'static str, &'static str)> {
        let ids: Vec<&str> = match &self.installed {
            Installed::Known(ids) => ids.clone(),
            Installed::Unknown { .. } => self
                .chosen
                .as_deref()
                .and_then(|c| APPS.iter().find(|a| a.id == c))
                .map(|a| a.id)
                .into_iter()
                .collect(),
        };
        std::iter::once((FINDER, file_manager_label()))
            .chain(ids.into_iter().map(|id| (id, label_of(id))))
            .collect()
    }

    pub fn current(&self) -> &str {
        self.chosen.as_deref().filter(|c| self.listed().iter().any(|(id, _)| id == c)).unwrap_or(FINDER)
    }

    pub fn current_label(&self) -> &'static str {
        label_of(self.current())
    }

    pub fn current_icon(&self) -> &'static str {
        icon_of(self.current())
    }

    pub fn finder_label(&self) -> &'static str {
        self.listed().first().map_or("", |o| o.1)
    }

    pub fn set_chosen(&mut self, id: Option<String>) {
        self.chosen = id;
    }

    pub fn busy(&self) -> bool {
        self.launch == LaunchState::Launching
    }

    pub fn reveal_local(&mut self, path: String) {
        if browser_policy::safe_local_reveal_path(&path).is_none() {
            return;
        }
        self.launch("", path, true);
    }

    pub fn launch(&mut self, app: &str, path: String, reveal: bool) {
        if browser_policy::is_unc_or_device_path(&path) {
            return;
        }
        if self.launch == LaunchState::Launching {
            return;
        }
        self.launch = LaunchState::Launching;
        let launcher = self.launcher.clone();
        let open_with = APPS.iter().find(|a| a.id == app).map(|a| a.open_with);
        self.done.request((), move |()| match open_with {
            None if reveal => launcher.reveal(&path),
            None => launcher.open(&path, None),
            Some(b) => launcher.open(&path, Some(b)),
        });
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MenuOption {
    pub id: &'static str,
    pub item_id: String,
    pub label: &'static str,
    pub icon: &'static str,
    pub checked: bool,
}

pub trait OpenInHost: opencode_kernel::AppEnv + opencode_kernel::AppFeedback {
    fn open_in(&self) -> &OpenIn;
    fn open_in_mut(&mut self) -> &mut OpenIn;
    fn is_local_server(&self) -> bool;
    fn active_session_directory(&self) -> Option<&str>;
    fn active_session_physical_directory(&self) -> Option<String> {
        self.active_session_directory().map(str::to_owned)
    }
    fn read_json(&self, ns: &str, key: &str) -> Option<Value>;
    fn write_json(&self, ns: &str, key: &str, val: &Value);
}

pub fn open_external(tx: &mut Tx, url: &str) -> bool {
    let trimmed = url.trim();
    if !browser_policy::is_safe_os_external_url(trimmed) {
        return false;
    }
    harness_log::open_url(tx, trimmed)
}

pub fn open_confirmed_app_url(tx: &mut Tx, url: &str, source: browser_policy::AppSchemeSource) -> bool {
    let trimmed = url.trim();
    if trimmed != url
        || !browser_policy::is_strict_rfc3986_uri(trimmed)
        || !browser_policy::is_confirmed_app_scheme_url(trimmed, source)
    {
        return false;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if harness_log::record("openConfirmedApp", &[("url", trimmed)]) {
        return true;
    }
    if trimmed.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("mailto:")) {
        return harness_log::open_url(tx, trimmed);
    }
    if rune::is_headless() {
        return true;
    }
    #[cfg(target_os = "windows")]
    {
        return windows::open_app_uri(trimmed);
    }
    #[cfg(target_os = "macos")]
    {
        return std::process::Command::new("/usr/bin/open")
            .args(["--", trimmed])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        return std::process::Command::new("xdg-open")
            .arg(trimmed)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok();
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = tx;
        false
    }
}

pub fn plain_error(raw: &str) -> String {
    let e = raw.trim();
    let e = match e.rfind(" (os error ") {
        Some(i) if e.ends_with(')') => &e[..i],
        _ => e,
    };
    opencode_kit::plain_error::plain_error(e)
}

pub fn can_open(host: &dyn OpenInHost) -> bool {
    cfg!(any(target_os = "macos", target_os = "windows")) && host.is_local_server()
}

pub fn can_reveal(host: &dyn OpenInHost) -> bool {
    cfg!(not(target_arch = "wasm32")) && host.is_local_server()
}

pub fn load(host: &mut dyn OpenInHost) {
    let saved = host.read_json(STORAGE_NS, STORAGE_KEY).and_then(|v| v.as_str().map(str::to_owned));
    host.open_in_mut().set_chosen(saved);
}

pub fn detect(host: &mut dyn OpenInHost) {
    host.open_in_mut().detect();
}

pub fn resolve_path(host: &dyn OpenInHost, rel: &str) -> Option<String> {
    let dir = host.active_session_physical_directory()?;
    Some(if dir.is_empty() {
        rel.to_owned()
    } else if rel.is_empty() {
        dir
    } else {
        format!("{}/{rel}", dir.trim_end_matches(['/', '\\']))
    })
}

pub fn open_app(host: &mut dyn OpenInHost, app: &str, rel: &str, remember: bool) {
    open_app_as(host, app, rel, remember, true);
}

pub fn open_app_as(host: &mut dyn OpenInHost, app: &str, rel: &str, remember: bool, reveal: bool) {
    let Some(path) = resolve_path(host, rel) else { return };
    if remember {
        host.open_in_mut().set_chosen(Some(app.to_owned()));
        if host.persists() {
            host.write_json(STORAGE_NS, STORAGE_KEY, &json!(app));
        }
    }
    let Ok(verified) = browser_policy::verify_local_path(&path) else {
        return;
    };
    let reveal = reveal || !verified.is_dir || browser_policy::is_macos_bundle(&verified.path);
    host.open_in_mut().launch(app, verified.path, reveal && app == FINDER);
}

pub fn open_current(host: &mut dyn OpenInHost, rel: &str, remember: bool, reveal: bool) {
    if host.open_in().busy() {
        return;
    }
    let app = host.open_in().current().to_owned();
    open_app_as(host, &app, rel, remember, reveal);
}

pub fn open_at(host: &mut dyn OpenInHost, app: &str, path: &str) {
    if !can_open(host)
        || !host.open_in().options().iter().any(|(id, _)| *id == app)
        || browser_policy::is_unc_or_device_path(path)
    {
        return;
    }
    let Some(path) = (if opencode_kit::path::is_absolute(path) { Some(path.to_owned()) } else { resolve_path(host, path) }) else {
        return;
    };
    let Ok(verified) = browser_policy::verify_local_path(&path) else {
        return;
    };
    let reveal = !verified.is_dir || browser_policy::is_macos_bundle(&verified.path);
    host.open_in_mut().launch(app, verified.path, reveal && app == FINDER);
}

pub fn poll(host: &mut dyn OpenInHost) -> bool {
    let Some(arrived) = host.open_in().arrived() else { return false };
    let (changed, err) = host.open_in_mut().apply_arrived(arrived);
    if let Some(e) = err {
        host.toast_fail(opencode_i18n::t!("rune.openIn.failed").to_owned(), plain_error(&e));
    }
    changed
}

pub fn apps(host: &dyn OpenInHost) -> Vec<(&'static str, &'static str)> {
    if can_open(host) { host.open_in().options() } else { Vec::new() }
}

pub fn menu_options(host: &dyn OpenInHost, with_current: bool) -> Vec<MenuOption> {
    let cur = host.open_in().current().to_owned();
    host.open_in()
        .options()
        .into_iter()
        .map(|(id, label)| MenuOption {
            id,
            item_id: format!("app:{id}"),
            label,
            icon: icon_of(id),
            checked: with_current && id == cur,
        })
        .collect()
}

pub fn finder_label(host: &dyn OpenInHost) -> &'static str {
    host.open_in().finder_label()
}

pub fn pick(host: &mut dyn OpenInHost, rel: &str, id: &str, reveal: bool, tx: &mut Tx) {
    if id == "copy" {
        if let Some(p) = resolve_path(host, rel) {
            tx.copy(p.clone());
            host.toast_succeed(opencode_i18n::t!("common.copied").to_owned(), p);
        }
        return;
    }
    if let Some(app) = id.strip_prefix("app:") {
        open_app_as(host, app, rel, true, reveal);
    }
}

pub fn drag_item(host: &dyn OpenInHost, rel: &str) -> Option<DragItem> {
    let raw = can_open(host).then(|| resolve_path(host, rel)).flatten()?;
    let verified = browser_policy::verify_local_path(&raw).ok()?;
    host.open_in().dragged.record(&verified.path, rel);
    Some(DragItem::new().file(verified.path).within_app())
}