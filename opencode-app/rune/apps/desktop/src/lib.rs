
#[cfg(not(target_arch = "wasm32"))]
#[allow(unsafe_code)]
fn commit_pages_on_demand() {
    unsafe extern "C" {
        fn mi_version() -> std::ffi::c_int;
        fn mi_option_set(option: std::ffi::c_int, value: std::ffi::c_long);
    }
    unsafe {
        if mi_version() / 100 == 303 {
            mi_option_set(15, 250);
            mi_option_set(35, 1);
            mi_option_set(40, 1);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(unsafe_code)]
pub(crate) fn collect_thread_heap() {
    unsafe extern "C" {
        fn mi_collect(force: bool);
    }
    unsafe { mi_collect(true) }
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(unsafe_code)]
pub(crate) fn purge_free_pages() {
    collect_thread_heap();
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::System::Memory::HeapCompact(windows_sys::Win32::System::Memory::GetProcessHeap(), 0);
    }
}

#[cfg(target_arch = "wasm32")]
extern crate ureq_web as ureq;

pub use session_view::{
    agent_start, disclosure, fold, jump, line_reveal, odometer, palette, question_row,
    subagent_card as agent_rows_view, themes, turns,
};

mod compaction {
    pub use session_view::compaction::*;
}
mod copied {
    pub use session_view::copied::*;
}
mod turn_errors {
    pub use session_view::turn_errors::*;
}
mod working {
    pub use session_view::working::*;
}

#[allow(unused_imports)]
pub(crate) use opencode_platform::{askpass, telemetry, wall, wall_ms, web_fetch};

mod app;
mod dialogs;
mod exports;
mod kernel;
mod plugin_host;
mod session;
mod shell;
mod stories;
mod surfaces;
mod tick;
mod workspace;

use rune::AppSpec;

pub use app::{App, Source, TabStatus};
pub(crate) use app::{FIXTURE, arg, attended, auto_focus_composer, flag, harness_writes, headless, realtime};
pub use shell::nav::route::Route;
pub use shell::panels;
pub use surfaces::automations;
pub use surfaces::code_view;
pub(crate) use stories::scenes::open_scene;
pub(crate) use tick::{poll, setup, visibility};
#[allow(unused_imports)]
pub(crate) use exports::*;
#[cfg(not(target_arch = "wasm32"))]
pub use workspace::lifecycle::launch::last_exit::{OomGuard, alloc_failed};

pub(crate) fn init_features() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        fn doc_lookup(key: &str) -> opencode_platform::DocLookup {
            match storage::doc(key) {
                opencode_storage::Lookup::Ready(v) => opencode_platform::DocLookup::Ready(v),
                opencode_storage::Lookup::Pending => opencode_platform::DocLookup::Pending,
            }
        }
        opencode_platform::storage::configure(opencode_platform::StoragePort {
            is_ready: storage::is_ready,
            attended,
            read_json: storage::json,
            write_json: storage::set_json,
            delete: storage::delete,
            doc: doc_lookup,
            load_docs: storage::load_docs,
            set_doc: storage::set_doc,
            hand_off_doc: storage::hand_off_doc,
        });
        opencode_storage::configure_runner(|op| storage::with_storage(op));
        keymap::init();
        rune_mcp::init();
        updater::init();
        settings::init();
        #[cfg(feature = "office")]
        office::init();
    });
}

#[cfg(all(not(target_arch = "wasm32"), not(bundle_assets)))]
const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/InterVariable.ttf"),
    include_bytes!("../assets/fonts/OpenMono-Regular.ttf"),
    include_bytes!("../assets/fonts/OpenMono-Bold.ttf"),
    include_bytes!("../assets/fonts/OpenMono-Italic.ttf"),
    include_bytes!("../assets/fonts/OpenMono-Icons.ttf"),
    include_bytes!("../assets/fonts/CommitMono-400-Regular.otf"),
    include_bytes!("../assets/fonts/CommitMono-700-Regular.otf"),
    include_bytes!("../assets/fonts/CommitMono-400-Italic.otf"),
    include_bytes!("../assets/fonts/CommitMono-700-Italic.otf"),
];
#[cfg(bundle_assets)]
const FONT_FILES: &[&str] = &[
    "InterVariable.ttf",
    "OpenMono-Regular.ttf",
    "OpenMono-Bold.ttf",
    "OpenMono-Italic.ttf",
    "OpenMono-Icons.ttf",
    "CommitMono-400-Regular.otf",
    "CommitMono-700-Regular.otf",
    "CommitMono-400-Italic.otf",
    "CommitMono-700-Italic.otf",
];
#[cfg(bundle_assets)]
pub(crate) fn fonts() -> &'static [&'static [u8]] {
    static MAPPED: std::sync::OnceLock<Vec<&'static [u8]>> = std::sync::OnceLock::new();
    MAPPED.get_or_init(|| FONT_FILES.iter().filter_map(|file| crate::bundle::map(&format!("fonts/{file}"))).collect())
}
#[cfg(not(bundle_assets))]
pub(crate) fn fonts() -> &'static [&'static [u8]] {
    FONTS
}
#[cfg(target_arch = "wasm32")]
const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/InterVariable.ttf"),
    include_bytes!("../assets/fonts/OpenMono-Regular.ttf"),
    include_bytes!("../assets/fonts/OpenMono-Bold.ttf"),
];
#[cfg(target_arch = "wasm32")]
pub(crate) const LATE_FONTS: &[&str] = &[
    "fonts/OpenMono-Italic.ttf",
    "fonts/CommitMono-400-Regular.otf",
    "fonts/CommitMono-700-Regular.otf",
    "fonts/CommitMono-400-Italic.otf",
    "fonts/CommitMono-700-Italic.otf",
];
#[cfg(target_arch = "wasm32")]
pub(crate) const TERMINAL_FONTS: &[&str] = &["fonts/OpenMono-Icons.ttf"];

pub(crate) fn spec(init: fn() -> App) -> AppSpec<App> {
    init_features();
    rune::text::set_face_weights(appearance::FACE_WEIGHTS);
    rune::text::set_pretty_wrap(true);
    AppSpec {
        scenes: stories::scenes(),
        fonts: fonts(),
        families: (appearance::UI_FONTS[0].family, appearance::CODE_FONTS[0].family),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(keys::on_key),
        ..AppSpec::new(launch::window_title(), (1280.0, 800.0), init, view::app)
    }
}

pub(crate) fn rune_app(spec: AppSpec<App>) -> rune::App<App> {
    let app = rune::App::new(spec).color_scheme(appearance::launch_color_scheme());
    let app = app.compositor(compositor::AppCompositor::default());
    menubar::install(
        app
            .gpu_backend(rune::GpuBackend::Metal)
            .resize_sync(rune::ResizeSync::On)
            .playground(stories::playground())
            .on_ime(|s, ime, _| s.panels_ime(ime))
            .on_open_url(deep_links::open)
            .turn_scope(servers::runtime::enter, servers::runtime::leave)
            .on_modifiers(view::home_modifiers)
            .on_visibility(visibility)
            .tab_visits_controls(true)
            .trim_c_heap_at_rest(true)
            .prewarm_effects(rune::PrewarmEffects::BACKDROP_BLUR)
            .titlebar(rune::Titlebar::new(view::TITLEBAR_H))
            .chrome(rune::Chrome {
                full_size_content: true,
                traffic_lights: Some((20.0, 25.0)),
                drag_regions: true,
            }),
    )
}

#[cfg(not(target_arch = "wasm32"))]
thread_local! {
    static QUIT_DIAGNOSTICS: std::cell::RefCell<Option<diagnostics::Diagnostics>> = const { std::cell::RefCell::new(None) };
}

#[cfg(not(target_arch = "wasm32"))]
fn quit_last() {
    crate::surfaces::infinite::shutdown();
    plugin_host::finish_app_quit();
    browser_pane::installer::quit();
    #[cfg(feature = "office")]
    office::quit();
    rune::marks::mark("browser.engine.stopped");
    storage::close();
    rune::marks::mark("storage.flushed");
    servers::sidecar::shutdown_on_quit(background_notice::should_stop_service_on_quit());
    let deadline = if cfg!(pgo_generate) {
        120
    } else if updater::installs_on_quit() {
        60
    } else {
        2
    };
    rune::exit_deadline(std::time::Duration::from_secs(deadline));
    if !updater::installs_on_quit() {
        rune::release_instance();
    }
    QUIT_DIAGNOSTICS.with(|d| if let Some(d) = d.borrow_mut().take() { d.shutdown() });
    rune::marks::mark("diagnostics.stopped");
    rune::marks::mark(if browser_pane::installer::quit_wait() { "browser.engine.closed" } else { "browser.engine.open" });
    updater::finish_quit();
    rune::marks::mark("quit.update_handed_off");
    launch::trace::finish(windows::opened());
    launch::write_profile();
}

#[cfg(not(target_arch = "wasm32"))]
pub fn run_native() {
    #[cfg(windows)]
    launch::compat_layer::shed();
    #[cfg(windows)]
    launch::leave_install_folder();
    #[cfg(windows)]
    launch::warm_gpu_if_asked();
    commit_pages_on_demand();
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    shell::memory_reclaim::bound_glibc_arenas();
    #[cfg(feature = "alloc-sites")]
    plugin_host::memory::register_reports();
    #[cfg(debug_assertions)]
    if let Some(root) = std::env::args().find_map(|a| a.strip_prefix("--dirs-root=").map(str::to_owned)) {
        #[allow(unsafe_code)]
        unsafe { std::env::set_var("RUNE_DIRS_ROOT", root) };
    }
    launch::trace::begin();
    telemetry::launched();
    launch::attach_console();
    askpass::run_if_asked();
    init_features();
    #[cfg(windows)]
    updater::apply::run_if_asked();
    #[cfg(windows)]
    install::run_if_asked();
    launch::print_version_if_asked();
    #[cfg(feature = "office")]
    office::check_if_asked();
    launch::unwind_check_if_asked();
    if plugin_host::types::from_args() {
        return;
    }
    if genui::skill::maybe_cli() {
        return;
    }
    #[cfg(any(windows, target_os = "linux"))]
    launch::image_pages::ask();
    storage::start();
    rune::url_schemes([launch::product().scheme()]);
    let drive = launch::drive::requested();
    if !headless() && !drive && !rune::single_instance(&launch::instance_id()) {
        return launch::trace::finish(0);
    }
    storage::claimed();
    if (!headless() || flag("--live")) && !drive {
        servers::sidecar::start();
        if !headless() {
            launch::head_start();
        }
    }
    launch::last_exit::init_hooks();
    notifications::take_activation(rune::extra_args());
    glyph_masks::start();
    std::thread::Builder::new()
        .name("theme-warm".into())
        .spawn(|| {
            for dark in [true, false] {
                session_view::palette::kit(session_view::palette::pal(dark));
            }
        })
        .ok();
    opencode_kit::client::set_download_dir(dirs::downloads());
    harness_log::configure(
        cfg!(debug_assertions) || headless() || drive,
        harness_writes()
            .then(|| std::env::var_os("RUNE_DIRS_ROOT"))
            .flatten()
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
            .as_deref(),
    );
    if let Some(engine) = dirs::engine() {
        #[cfg(any(target_os = "macos", windows))]
        browser_pane::installer::set_home(engine.clone());
        #[cfg(feature = "office")]
        office::engine::set_home(engine);
    }
    if drive {
        return launch::drive::run();
    }
    telemetry::startup("launch.platform", rune_mac::launch);
    telemetry::startup("launch.notifications", notifications::identify);
    telemetry::startup("launch.gpu", rune::prewarm_gpu);
    telemetry::startup("launch.fonts", rune::text::prewarm_system_fonts);
    telemetry::startup("launch.icon", launch::apply_app_icon);
    let diagnostics = diagnostics::Diagnostics::default();
    if !headless() {
        launch::defer();
        rune::marks::mark("windows.launch");
        QUIT_DIAGNOSTICS.with(|d| *d.borrow_mut() = Some(diagnostics.clone()));
        rune::fast_exit(quit_last);
        windows::launch(diagnostics);
        quit_last();
        return;
    }
    if harness_writes() && realtime() {
        launch::defer();
    }
    let app = rune_app(AppSpec { families: appearance::launch_families(), ..spec(App::new) });
    let handle = app.handle();
    let mut motion_log = motion_log::Log::default();
    let (encoded, drawn) = (diagnostics.clone(), diagnostics.clone());
    let display_hz = std::rc::Rc::new(std::cell::Cell::new(None::<f64>));
    let display_hz_enc = display_hz.clone();
    let app = app
        .on_ready(move |_| {
            storage::presented();
            let wake = launch::inbox_waker(handle.clone());
            let browser = launch::browser_waker(handle.clone());
            handle.update_if(move |s, tx| {
                s.launch.inbox_wake = Some(wake);
                s.workspace_panes.browser.host.set_message_waker(browser);
                launch::ready(s, tx)
            });
        })
        .on_frame_encoded(move |f| {
            if let Some(hz) = f.refresh_hz() { display_hz_enc.set(Some(hz)); }
            encoded.encoded(f);
            telemetry::encoded(f);
            files::trace::frame(f);
        })
        .on_frame_drawn(move |rt| {
            if let Some(hz) = display_hz.get() {
                rt.state.set_display_hz(hz);
                rt.state.workspace_panes.browser.host.set_display_hz(hz);
            }
            drawn.drawn(rt);
            if let Some(frame) = telemetry::last_frame() { telemetry::drawn(rt.state.painted_session(), frame); }
            motion_log.frame(rt);
        })
        .on_close(|s, _| {
            plugin_host::on_app_before_quit(Some(s));
            plugin_host::dispose_window(s, opencode_plugin_spec::DisposeReason::Quit);
            plugin_host::aux_windows::close_all(s);
            plugin_host::native::embeds::close_all(s);
            let scheduler = s.kernel.scheduler.clone();
            scheduler.run_close(s);
            s.save_on_close();
        })
        .on_rest(App::rest);
    app.run();
    plugin_host::finish_app_quit();
    storage::close();
    diagnostics.shutdown();
    launch::trace::finish(1);
}

#[cfg(target_arch = "wasm32")]
pub mod web_api {
    use rune::{AppHandle, AppSpec, Tx, Waker};

    use crate::{App, Route};

    pub const LATE_FONTS: &[&str] = crate::LATE_FONTS;

    pub fn arg(name: &str) -> Option<String> {
        crate::arg(name)
    }

    pub fn init_features() {
        crate::init_features();
    }

    pub fn new_app() -> App {
        App::new()
    }

    pub fn launch_families() -> (&'static str, &'static str) {
        crate::appearance::launch_families()
    }

    pub fn spec(init: fn() -> App) -> AppSpec<App> {
        crate::spec(init)
    }

    pub fn rune_app(spec: AppSpec<App>) -> rune::App<App> {
        crate::rune_app(spec)
    }

    pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
        crate::poll(s, now, tx)
    }

    pub fn storage_start() {
        crate::storage::start();
    }

    pub fn storage_presented() {
        crate::storage::presented();
    }

    pub fn storage_flush(reason: opencode_storage::FlushReason, wait: bool) {
        crate::storage::flush(reason, wait);
    }

    pub fn launch_defer() {
        crate::launch::defer();
    }

    pub fn launch_start_first_reads() {
        crate::launch::start_first_reads();
    }

    pub fn launch_inbox_waker(handle: AppHandle<App>) -> Waker {
        crate::launch::inbox_waker(handle)
    }

    pub fn launch_ready(s: &mut App, tx: &mut Tx) -> bool {
        crate::launch::ready(s, tx)
    }

    pub fn view_scale(s: &App) -> f32 {
        crate::windows::view_scale(s)
    }

    pub fn set_window_scale(s: &mut App, scale: f32) {
        s.window.scale = scale;
    }

    pub fn set_inbox_wake(s: &mut App, wake: Waker) {
        s.launch.inbox_wake = Some(wake);
    }

    pub fn dismiss_touch_keyboard(s: &mut App) -> bool {
        let changed = s.composer.focused || s.kernel.slots.get(&crate::suggestions::SUGGEST).search.focused;
        s.composer.focused = false;
        s.kernel.slots.get_mut(&crate::suggestions::SUGGEST).search.focused = false;
        changed
    }

    pub fn terminal_flush() {
        crate::terminal::persist::flush();
    }

    pub fn nav_index(s: &App) -> usize {
        s.nav.index()
    }

    pub fn navigate(s: &mut App, forward: bool, tx: &mut Tx) -> bool {
        s.navigate(forward, tx)
    }

    pub fn active_session_id(s: &App) -> Option<&str> {
        match &*s.route {
            Route::Session { id, .. } => Some(id.as_str()),
            _ => None,
        }
    }

    pub fn settings_open(s: &App) -> bool {
        s.settings_open()
    }
}