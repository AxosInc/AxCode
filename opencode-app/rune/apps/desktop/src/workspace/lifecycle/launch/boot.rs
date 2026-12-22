
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::Duration;

use opencode_kit::client::{Request, Server};
use opencode_kit::model::Transcript;
use rune::Tx;
use rune::time::Instant;
use serde_json::Value;

use crate::{App, Route, Source, arg, headless, session_pages};

static DEFERRED: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
pub fn attach_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE};
    unsafe {
        if GetStdHandle(STD_ERROR_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

#[cfg(all(not(target_os = "windows"), not(target_arch = "wasm32")))]
pub fn attach_console() {}

#[cfg(not(target_arch = "wasm32"))]
pub fn write_profile() {
    #[cfg(pgo_generate)]
    #[allow(unsafe_code)]
    {
        unsafe extern "C" {
            fn __llvm_profile_write_file() -> i32;
        }
        unsafe { __llvm_profile_write_file() };
    }
}

#[cfg(windows)]
pub fn warm_gpu_if_asked() {
    if std::env::args().nth(1).as_deref() != Some("--warm-gpu") {
        return;
    }
    let code = match rune::warm_gpu_cache() {
        Ok(()) => 0,
        Err(why) => {
            eprintln!("opencode-rune: the GPU's cache was not made: {why}");
            1
        }
    };
    std::process::exit(code);
}
#[cfg(windows)]
pub fn leave_install_folder() {
    let (Ok(cwd), Ok(exe)) = (std::env::current_dir(), std::env::current_exe()) else { return };
    let Some(root) = exe.parent() else { return };
    let inside = |path: &std::path::Path| path.to_string_lossy().to_lowercase().starts_with(&root.to_string_lossy().to_lowercase());
    if !inside(&cwd) {
        return;
    }
    if let Some(home) = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from).filter(|home| home.is_dir() && !inside(home)) {
        std::env::set_current_dir(home).ok();
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub fn print_version_if_asked() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        std::io::Write::write_fmt(
            &mut std::io::stdout(),
            format_args!("opencode-rune {} ({})\n", crate::updater::build_version(), crate::updater::build_channel()),
        )
        .ok();
        std::process::exit(0);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn unwind_check_if_asked() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    if std::env::args().nth(1).as_deref() != Some("--unwind-check") {
        return;
    }
    static DROPPED: AtomicUsize = AtomicUsize::new(0);
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            DROPPED.fetch_add(1, Ordering::Relaxed);
        }
    }
    #[inline(never)]
    fn deep(level: usize) -> usize {
        let _guard = Guard;
        let below = if std::hint::black_box(level) == 0 { panic!("the unwind check's own panic") } else { deep(level - 1) };
        std::hint::black_box(below + 1)
    }
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let caught = std::panic::catch_unwind(|| deep(16)).is_err();
    let alone = std::thread::spawn(|| deep(16)).join().is_err();
    std::panic::set_hook(hook);
    let dropped = DROPPED.load(Ordering::Relaxed);
    std::io::Write::write_fmt(
        &mut std::io::stdout(),
        format_args!(
            "unwind: a panic 17 frames deep was {}, a panicking thread {}, {dropped} of 34 destructors ran\n",
            if caught { "caught" } else { "not caught" },
            if alone { "ended alone" } else { "did not end as a panic" }
        ),
    )
    .ok();
    std::process::exit(if caught && alone && dropped == 34 { 0 } else { 1 });
}
pub fn window_title() -> &'static str {
    #[cfg(not(target_arch = "wasm32"))]
    let fallback = win_install::default_name(option_env!("OPENCODE_RUNE_BUILD_CHANNEL"));
    #[cfg(target_arch = "wasm32")]
    let fallback = "OpenCode (Rune)";
    option_env!("OPENCODE_RUNE_WINDOW_TITLE").unwrap_or(fallback)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn product() -> win_install::Product {
    let product = win_install::Product::from_build(
        option_env!("OPENCODE_RUNE_WINDOW_TITLE"),
        option_env!("OPENCODE_RUNE_BUNDLE_ID"),
        option_env!("OPENCODE_RUNE_BUILD_CHANNEL"),
        option_env!("OPENCODE_RUNE_URL_SCHEME"),
        crate::updater::build_version(),
    );
    match crate::dirs::rooted()
        .then(|| rune::extra_args().iter().find_map(|a| a.strip_prefix("--app-id=").map(str::to_owned)))
        .flatten()
    {
        Some(id) => product.with_id(id),
        None => product,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn instance_id() -> String {
    use sha2::{Digest, Sha256};
    let data = crate::dirs::data().unwrap_or_default();
    let digest = Sha256::digest(data.display().to_string().to_lowercase().as_bytes());
    let tag: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{tag}", product().family())
}

#[cfg(target_os = "windows")]
pub fn apply_app_icon() {
    rune::set_app_icon_resource(1);
}

#[cfg(all(not(target_os = "windows"), not(target_arch = "wasm32")))]
pub fn apply_app_icon() {
    #[cfg(target_os = "linux")]
    rune::set_app_id("opencode-rune");
    #[cfg(all(target_os = "macos", not(bundle_assets)))]
    {
        let bundled = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.parent()?.join("Resources/icon.icns")))
            .is_some_and(|icon| icon.is_file());
        if !bundled {
            rune::set_app_icon(include_bytes!("../../../../assets/icon.icns").as_slice()).ok();
        }
    }
}

pub fn initial_server() -> Server {
    let explicit = crate::arg("--server");
    let server = Server::new(&explicit.clone().unwrap_or_else(opencode_kit::client::default_server));
    if explicit.is_none() && !deferred() {
        opencode_kit::local_service::discover_local_server(&server)
    } else {
        server
    }
}

pub fn defer() {
    DEFERRED.store(true, Ordering::Relaxed);
}

pub fn deferred() -> bool {
    DEFERRED.load(Ordering::Relaxed)
}

const FIRST_READS: [&str; 7] = [
    "/api/project",
    opencode_kit::client::SESSION_INDEX_PATH,
    "/api/model",
    "/api/agent",
    "/api/provider",
    "/api/session/active",
    "/api/config",
];

#[cfg(target_arch = "wasm32")]
pub fn start_first_reads() {
    initial_server().start_gets(&FIRST_READS);
}

pub struct First {
    projects: Value,
    sessions: Option<Value>,
    models: Option<Value>,
    agents: Option<Value>,
    providers: Option<Value>,
    active: Option<Value>,
    config: Option<Value>,
}

impl First {
    pub fn fetch(server: &Server) -> Result<First, String> {
        let get = |path: &'static str| {
            let start = Instant::now();
            let r = server.get(path);
            crate::telemetry::launch_read(path, start);
            r
        };
        #[cfg(target_arch = "wasm32")]
        server.start_gets(&FIRST_READS);
        let [projects, paths @ ..] = FIRST_READS;
        #[cfg(target_arch = "wasm32")]
        let (projects, [sessions, models, agents, providers, active, config]) = {
            let projects = get(projects).inspect_err(|_| server.forget_gets())?;
            (projects, paths.map(|path| get(path).ok()))
        };
        #[cfg(not(target_arch = "wasm32"))]
        let (projects, [sessions, models, agents, providers, active, config]) = std::thread::scope(|scope| {
            let rest = paths.map(|path| scope.spawn(move || get(path).ok()));
            (get(projects), rest.map(|task| task.join().ok().flatten()))
        });
        #[cfg(not(target_arch = "wasm32"))]
        let projects = projects?;
        Ok(First { projects, sessions, models, agents, providers, active, config })
    }
}

pub struct Ready {
    pub server: Option<Server>,
    pub beta_tabs: Option<Vec<crate::tabs::Tab>>,
    pub first: Option<Result<First, String>>,
    pub page: Option<session_pages::Early>,
}

fn newest_page(id: &str) -> String {
    format!("/api/session/{id}/message?limit={}&order=desc", session_pages::LATEST)
}

fn ask_page(server: &Server, page: Option<String>) -> Option<session_pages::Early> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (server, page);
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    page.and_then(|path| session_pages::Early::ask(server, path))
}

#[cfg(not(target_arch = "wasm32"))]
struct Head {
    reach: Receiver<Option<String>>,
    first: Receiver<Result<First, String>>,
}

#[cfg(not(target_arch = "wasm32"))]
static HEAD: std::sync::Mutex<Option<Head>> = std::sync::Mutex::new(None);

#[cfg(not(target_arch = "wasm32"))]
pub fn head_start() {
    if crate::arg("--server").is_some() || crate::arg("--fixture").is_some() || crate::demo::requested() {
        return;
    }
    let (reached, reach) = std::sync::mpsc::channel();
    let (read, first) = std::sync::mpsc::channel();
    let work = move || {
        let default = Server::new(&opencode_kit::client::default_server());
        let candidate = opencode_kit::local_service::registered(&default).filter(Server::reachable);
        reached.send(candidate.as_ref().map(|c| c.base.clone())).ok();
        let Some(candidate) = candidate else { return };
        REACHED.store(true, Ordering::Relaxed);
        rune::marks::mark("reads.head.asked");
        read.send(First::fetch(&candidate)).ok();
        rune::marks::mark("reads.head.in");
    };
    if std::thread::Builder::new().name("opencode-first-head".into()).spawn(work).is_ok() {
        *HEAD.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Head { reach, first });
    }
}

pub type Accepted = std::sync::Arc<std::sync::OnceLock<Instant>>;

static REACHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(super) fn reached() -> bool {
    REACHED.load(Ordering::Relaxed)
}

pub const FIRST_PATIENCE: Duration = Duration::from_millis(1500);

pub const GRACE: Duration = Duration::from_secs(5);

fn probe(server: &Server, discover: bool, grace: Duration, mut registered_up: Option<bool>) -> (Server, bool) {
    let start = Instant::now();
    let mut pause = Duration::from_millis(250);
    loop {
        let tried = Instant::now();
        let (actual, up) = if discover { opencode_kit::local_service::discover_local_reach(server, registered_up.take()) } else { (server.clone(), None) };
        if up.unwrap_or_else(|| actual.reachable()) {
            return (actual, true);
        }
        let left = grace.saturating_sub(start.elapsed());
        if left.is_zero() {
            return (actual, false);
        }
        if tried.elapsed() >= Duration::from_millis(200) {
            continue;
        }
        std::thread::sleep(pause.min(left));
        pause = (pause * 2).min(Duration::from_secs(1));
    }
}

pub(super) fn spawn_probe(s: &App, beta_tabs: bool, fallback_fixture: bool, grace: Duration, retry: bool) -> (Receiver<Ready>, Accepted) {
    spawn_probe_waking(s, beta_tabs, fallback_fixture, grace, retry, s.launch.inbox_wake.clone().or_else(|| (*s.waker).clone()))
}

pub(super) fn spawn_probe_waking(s: &App, beta_tabs: bool, fallback_fixture: bool, grace: Duration, retry: bool, wake: Option<rune::Waker>) -> (Receiver<Ready>, Accepted) {
    let (out, rx) = std::sync::mpsc::channel();
    let accepted = Accepted::default();
    let Source::Live { server, .. } = &*s.source else { return (rx, accepted) };
    let took = accepted.clone();
    let server = server.clone();
    let own = crate::servers::runtime::active(s).is_sidecar();
    let fallback = fallback_fixture && own;
    let discover_local = own && crate::arg("--server").is_none();
    let server = if discover_local {
        crate::servers::runtime::own_server().unwrap_or(server)
    } else {
        server
    };
    #[cfg(target_arch = "wasm32")]
    let now = server.gets_in(&FIRST_READS);
    #[cfg(not(target_arch = "wasm32"))]
    let now = false;
    let page = match &*s.route {
        Route::Session { id, server } if server == crate::servers::runtime::active(s) && own => Some(newest_page(id)),
        _ => None,
    };
    #[cfg(not(target_arch = "wasm32"))]
    let head = if discover_local { HEAD.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() } else { None };
    let work = move || {
        #[cfg(not(target_arch = "wasm32"))]
        let mut registered_up = None;
        #[cfg(target_arch = "wasm32")]
        let registered_up = None;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(head) = head
            && let Ok(reach) = head.reach.recv()
        {
            registered_up = Some(reach.is_some());
            let candidate = opencode_kit::local_service::registered(&server).filter(|c| reach.as_deref() == Some(c.base.as_str()));
            if let Some(candidate) = candidate {
                took.set(Instant::now()).ok();
                if let Some(w) = &wake {
                    w();
                }
                let early = ask_page(&candidate, page.clone());
                if let Ok(first @ Ok(_)) = head.first.recv() {
                    let beta_tabs = beta_tabs.then(crate::tabs::from_beta).flatten();
                    out.send(Ready { server: Some(candidate), beta_tabs, first: Some(first), page: early }).ok();
                    if let Some(w) = wake {
                        w();
                    }
                    return;
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let sidecar_result = if discover_local && crate::servers::sidecar::managed() {
            Some(if retry { crate::servers::sidecar::reconnect() } else { crate::servers::sidecar::connection() })
        } else {
            None
        };
        #[cfg(target_arch = "wasm32")]
        let sidecar_result: Option<Result<Server, String>> = { let _ = retry; None };

        let (actual, reached, start_err) = match sidecar_result {
            Some(Ok(actual)) => (actual, true, None),
            Some(Err(err)) => {
                let (actual, reached) = probe(&server, discover_local, Duration::ZERO, registered_up);
                (actual, reached, Some(err))
            }
            None if !discover_local => (server.clone(), true, None),
            None => {
                let (actual, reached) = probe(&server, discover_local, grace, registered_up);
                (actual, reached, None)
            }
        };
        let ready = if !reached {
            if fallback {
                Ready { server: None, beta_tabs: None, first: None, page: None }
            } else {
                let msg = start_err.unwrap_or_else(|| format!("No OpenCode server responded at {}", actual.base));
                Ready { server: Some(actual), beta_tabs: None, first: Some(Err(msg)), page: None }
            }
        } else {
            if discover_local {
                REACHED.store(true, Ordering::Relaxed);
                took.set(Instant::now()).ok();
                if let Some(w) = &wake {
                    w();
                }
            }
            let beta_tabs = beta_tabs.then(crate::tabs::from_beta).flatten();
            let page = ask_page(&actual, page);
            let first = First::fetch(&actual);
            Ready { server: Some(actual), beta_tabs, first: Some(first), page }
        };
        out.send(ready).ok();
        if let Some(w) = wake {
            w();
        }
    };
    if now {
        work();
    } else if let Err(e) = rune::task::spawn("opencode-first", work) {
        eprintln!("opencode-rune: failed to spawn first reads: {e}");
    }
    (rx, accepted)
}

impl App {
    pub(crate) fn focus_server(&mut self, key: &opencode_kit::servers::ServerKey, tx: &mut Tx) {
        if !self.live() {
            return;
        }
        tx.instant();
        crate::projects::home::focus(self, key);
        *self.opening = None;
        *self.route = Route::Home;
        crate::servers::runtime::switch(self, key);
    }

    pub(crate) fn set_media_fetch(&mut self) {
        let Source::Live { server, .. } = &*self.source else { return };
        let media = server.clone();
        self.composer_ext.attach.set_fetch(std::sync::Arc::new(move |hash: &str| media.media(hash).map_err(|e| e.to_string())));
        let files = server.clone();
        #[cfg(not(target_arch = "wasm32"))]
        let home = (!self.home.is_empty()).then(|| (*self.home).clone());
        self.composer_ext.attach.markdown.set_fetch(
            std::sync::Arc::new(move |directory: &str, path: &str| {
                #[cfg(not(target_arch = "wasm32"))]
                if files.is_local() {
                    let root = opencode_feature_open_in::pinned_local_root(directory, home.as_deref())
                        .unwrap_or_else(|| directory.to_owned());
                    let abs = opencode_kit::path::absolute(&root, path);
                    if !browser_policy::verify_local_path(&abs).is_ok_and(|v| v.is_file) {
                        return Err("refused non-local or unsafe image path".to_owned());
                    }
                }
                let encoded = crate::review::data::encode_fs_path(path);
                files
                    .get_bytes(&format!("/api/fs/read/{encoded}?location%5Bdirectory%5D={}", crate::switcher::encode(directory)))
                    .map_err(|e| e.kind.to_string())
            }),
            std::sync::Arc::new(crate::web_fetch::get),
        );
    }

    pub(crate) fn apply_first(&mut self, f: First) {
        let joined = crate::windows::peer::joined(self);
        if !joined || self.projects.is_empty() {
            *self.projects = opencode_kit::model::parse_projects(&f.projects);
        }
        if let Some(sessions) = &f.sessions {
            if let Some(saved) = self.launch.saved_list.take() {
                saved.retire(&mut self.sessions);
            }
            self.refresh_recent();
            self.sessions_listed(opencode_kit::model::parse_sessions(sessions));
        }
        crate::connect::picker_reads::first(self, [f.providers, f.config, f.models, f.agents]);
        if let Some(a) = f.active.as_ref().filter(|_| !joined) {
            let map = a.get("data").unwrap_or(a);
            *self.running = map
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, _)| k.clone())
                .filter(|id| !self.stops.pending(id))
                .collect();
            self.stops.active_sync.mark_boot_synced();
        }
        crate::windows::peer::touch(self);
        let saved_projects = match &*self.source {
            Source::Live { server, .. } => Some(crate::tabs::load_projects_for_key(crate::servers::runtime::active(self), &server.base).unwrap_or_default()),
            Source::Fixture => None,
        };
        self.init_used_projects(saved_projects);
        self.sort_projects();
    }
}

pub(super) fn connect(s: &mut App, tx: &mut Tx) {
    let mut missing: Vec<String> = s.running.iter().filter_map(|id| s.missing_ancestor(id)).collect();
    missing.sort();
    missing.dedup();
    let routed_lookup = match &*s.route {
        Route::Session { id, server }
            if server == crate::servers::runtime::active(s)
                && !s.tabs.iter().any(|t| !t.is_draft() && t.server == *server && t.id == *id)
                && !s.sessions.iter().any(|x| x.id == *id) =>
        {
            Some(id.clone())
        }
        _ => None,
    };
    s.set_media_fetch();
    if let (Source::Live { server, requests, writes, .. }, Some(waker)) = (&mut *s.source, (*s.waker).clone()) {
        s.pages.set(session_pages::Pages::live(server.clone(), waker.clone(), s.launch.early_page.take(), s.composer_ext.attach.store.image_cache()));
        let inbox_wake = s.launch.inbox_wake.clone().unwrap_or(waker);
        let (r, w, inbox) = crate::windows::connect(server, inbox_wake.clone());
        *writes = Some(w);
        for t in s.tabs.iter().filter(|t| !t.is_draft() && !s.sessions.iter().any(|x| x.id == t.id)) {
            r.send(Request::Info(t.id.clone())).ok();
        }
        if let Some(id) = routed_lookup {
            r.send(Request::Lookup(id)).ok();
        }
        for id in missing {
            r.send(Request::Info(id)).ok();
        }
        *requests = Some(r);
        *s.inbox = Some(inbox);
        crate::windows::peer::join(s, Some(inbox_wake.clone()));
        crate::windows::peer::set_waker(s, inbox_wake);
        if !s.composer_ext.pickers.models.iter().any(|m| m.provider != "opencode") {
            s.sync_catalogs(None);
        }
        super::onboarding::first_launch(s, tx);
        #[cfg(not(target_arch = "wasm32"))]
        super::drive::connected(s, tx);
        if let Route::Session { id, server } = (*s.route).clone()
            && server == *crate::servers::runtime::active(s)
        {
            rune::marks::mark("session.server.answered");
            crate::telemetry::open_restored(&id, s.transcripts.get(&id).map_or(0, |t| t.messages.len()));
            s.open(&id, tx);
        }
    }

    if let Some(raw) = arg("--session").filter(|_| cfg!(target_arch = "wasm32") || crate::servers::runtime::active(s).is_sidecar()) {
        let q = raw.to_lowercase();
        let found = s
            .sessions
            .iter()
            .find(|x| x.id == raw)
            .or_else(|| s.sessions.iter().find(|x| x.title.to_lowercase().contains(&q)))
            .map(|x| x.id.clone());
        if let Some(id) = found {
            s.open(&id, tx);
        } else if let Some(id) = crate::switcher::parse_session_id(&raw).map(str::to_owned) {
            if let Source::Live { requests: Some(r), .. } = &*s.source {
                r.send(Request::Lookup(id.clone())).ok();
            }
            s.open(&id, tx);
        }
    }
    s.list_unlisted_worktrees();
    if let Route::Session { id, server } = (*s.route).clone() && server == *crate::servers::runtime::active(s) {
        s.ensure_session_worktrees(&id, false);
    }
    s.launch.saved_write = super::SavedWrite::Owed { at: *s.clock + super::SAVED_WRITE_AFTER.as_secs_f64() };
    tx.wake_after(super::SAVED_WRITE_AFTER);
    let mut recent: Vec<_> = s.sessions.iter().filter(|s| s.parent.is_none()).collect();
    recent.sort_by_key(|s| std::cmp::Reverse(s.updated));
    for session in recent.into_iter().take(session_pages::WARM) {
        s.prefetch_page(&session.id);
    }
    let inline = headless() && !crate::realtime();
    if inline
        && let (Route::Session { id, server: on }, Source::Live { server, .. }) = (&*s.route, &*s.source)
        && on == crate::servers::runtime::active(s)
        && !s.transcripts.contains_key(id)
        && let Ok(v) = server.read(&format!("/api/session/{id}/message?limit={}&order=desc", session_pages::LATEST))
    {
        s.transcripts.insert(id.clone(), Transcript { session: id.clone(), messages: opencode_kit::model::parse_messages(&v) });
    }
    if inline
        && let (Route::Session { id, server: on }, Source::Live { server, .. }) = (&*s.route, &*s.source)
        && on == crate::servers::runtime::active(s)
        && let Ok(v) = server.read(&format!("/api/session/{id}/inbox"))
    {
        let id = id.clone();
        let items = v["data"].as_array().or_else(|| v.as_array()).cloned().unwrap_or_default();
        s.inbox_listed(&id, &items);
        if let Some(dir) = s.session(&id).map(|i| i.directory.clone()) {
            crate::subagents::shells::list(s, &dir);
        }
        crate::subagents::jobs::list(s, &id);
    }
}
