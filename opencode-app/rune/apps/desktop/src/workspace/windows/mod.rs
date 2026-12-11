
use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender};

use opencode_kit::client::{Incoming, Request, Write};
use rune::{AppHandle, WindowHandle};

use crate::App;

pub mod close;
mod life;
mod open;
pub mod peer;
pub mod placement;
pub mod reopen;
pub mod store;
pub mod taskbar;
pub mod tear;
pub(crate) mod tear_stories;

pub use open::{new_window, open_settings_window};

pub const SETTINGS_WINDOW_ID: &str = "settings";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Main,
    Settings,
}
#[cfg(not(target_arch = "wasm32"))]
pub use open::{launch, open_rest, opened};
pub use reopen::reopen;

#[derive(Default)]
pub struct Window {
    pub id: String,
    pub kind: Kind,
    pub settings_target: Option<(crate::settings::pages::Page, opencode_kit::servers::ServerKey)>,
    pub fresh: bool,
    pub placement: placement::Placement,
    read_at: std::cell::Cell<f64>,
    pub taskbar: taskbar::Taskbar,
    saved: Option<store::Frame>,
    pub strip: Option<[f32; 4]>,
    pub tear: tear::Tear,
    pub seed: Option<open::Seed>,
    pub life: life::Life,
    pub hidden: bool,
    pub scale: f32,
    pub focused: bool,
}

impl Window {
    pub fn new(id: String, fresh: bool) -> Window {
        Window { id, fresh, ..Window::default() }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn settings(page: crate::settings::pages::Page, server: opencode_kit::servers::ServerKey) -> Window {
        Window {
            id: SETTINGS_WINDOW_ID.to_owned(),
            kind: Kind::Settings,
            settings_target: Some((page, server)),
            life: life::Life::Settings,
            ..Window::default()
        }
    }

    pub fn is_settings(&self) -> bool {
        self.kind == Kind::Settings
    }

    pub fn unsaved() -> Window {
        Window::default()
    }
}

pub fn first_saved() -> Window {
    let (mut ids, fresh) = store::launch_ids();
    Window::new(ids.swap_remove(0), fresh)
}

struct Open {
    id: String,
    handle: WindowHandle,
    app: AppHandle<App>,
    strip: Option<[f32; 4]>,
    life: life::Life,
    focused: u64,
    has_focus: bool,
    reported: bool,
    shown_stamp: u64,
    shown: Vec<(opencode_kit::servers::ServerKey, String)>,
    pages: Vec<crate::session_pages::CacheRef>,
}

thread_local! {
    static OPEN: RefCell<Vec<Open>> = const { RefCell::new(Vec::new()) };
    static FOCUSES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static QUIT: RefCell<QuitSave> = const { RefCell::new(QuitSave::Idle) };
}

#[derive(Debug, Default, PartialEq, Eq)]
enum QuitSave {
    #[default]
    Idle,
    Saving { left: Vec<String> },
}

enum QuitEvent {
    Saved { id: String, open: Vec<String> },
}

#[derive(Debug, PartialEq, Eq)]
enum QuitEffect {
    None,
    Flush,
}

impl QuitSave {
    fn step(self, event: QuitEvent) -> (QuitSave, QuitEffect) {
        let QuitEvent::Saved { id, open } = event;
        let left: Vec<String> = match self {
            QuitSave::Idle => open.into_iter().filter(|w| *w != id).collect(),
            QuitSave::Saving { left } => left.into_iter().filter(|w| *w != id && open.contains(w)).collect(),
        };
        if left.is_empty() {
            return (QuitSave::Idle, QuitEffect::Flush);
        }
        (QuitSave::Saving { left }, QuitEffect::None)
    }
}

pub fn quit_saved(id: &str) {
    let open = OPEN.with(|o| o.borrow().iter().map(|w| w.id.clone()).collect());
    let effect = QUIT.with(|q| {
        let state = std::mem::take(&mut *q.borrow_mut());
        let (next, effect) = state.step(QuitEvent::Saved { id: id.to_owned(), open });
        *q.borrow_mut() = next;
        effect
    });
    if effect == QuitEffect::Flush {
        crate::storage::flush(opencode_storage::FlushReason::Quit, true);
    }
}

pub fn register(id: &str, handle: WindowHandle, app: AppHandle<App>, life: life::Life) {
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        o.retain(|w| w.id != id);
        o.push(Open { id: id.to_owned(), handle, app, strip: None, life, focused: 0, has_focus: false, reported: false, shown_stamp: 0, shown: Vec::new(), pages: Vec::new() });
    });
    focused(id);
}

pub fn sync_shown(s: &App) {
    if s.window.id.is_empty() {
        return;
    }
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    rune::Tracked::version(&s.tabs).hash(&mut h);
    rune::Tracked::version(&s.route).hash(&mut h);
    let stamp = h.finish().max(1);
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let Some(w) = o.iter_mut().find(|w| w.id == s.window.id) else { return };
        w.reported = true;
        if !crate::servers::runtime::same_cache_refs(s, &w.pages) {
            w.pages = crate::servers::runtime::all_cache_refs(s);
        }
        if w.shown_stamp == stamp {
            return;
        }
        w.shown_stamp = stamp;
        w.shown.clear();
        for t in s.tabs.iter().filter(|t| !t.is_draft()) {
            w.shown.push((t.server.clone(), t.id.clone()));
        }
        if let crate::Route::Session { server, id } = &*s.route
            && !w.shown.iter().any(|(srv, sid)| srv == server && sid == id)
        {
            w.shown.push((server.clone(), id.clone()));
        }
    });
}

pub fn any_other_window_unreported(exclude_id: &str) -> bool {
    OPEN.with(|o| o.borrow().iter().any(|w| w.id != exclude_id && !w.reported))
}

pub fn other_windows_shown(exclude_id: &str, server: &opencode_kit::servers::ServerKey) -> Vec<String> {
    OPEN.with(|o| {
        o.borrow()
            .iter()
            .filter(|w| w.id != exclude_id)
            .flat_map(|w| w.shown.iter().filter(|(srv, _)| srv == server).map(|(_, sid)| sid.clone()))
            .collect()
    })
}

pub fn other_windows_cached_user_messages(exclude_id: &str) -> Vec<String> {
    OPEN.with(|o| {
        o.borrow()
            .iter()
            .filter(|w| w.id != exclude_id)
            .flat_map(|w| w.pages.iter())
            .flat_map(crate::session_pages::CacheRef::user_message_ids)
            .collect()
    })
}

pub fn focused(id: &str) {
    let n = FOCUSES.with(|f| {
        f.set(f.get() + 1);
        f.get()
    });
    OPEN.with(|o| o.borrow_mut().iter_mut().filter(|w| w.id == id).for_each(|w| w.focused = n));
}

pub fn set_focused(id: &str, has_focus: bool) {
    if has_focus {
        focused(id);
    }
    OPEN.with(|o| o.borrow_mut().iter_mut().filter(|w| w.id == id).for_each(|w| w.has_focus = has_focus));
}

pub fn any_focused() -> bool {
    OPEN.with(|o| o.borrow().iter().any(|w| w.life != life::Life::Kept && w.has_focus))
}

pub(crate) fn app_focused(s: &App) -> bool {
    #[cfg(target_os = "linux")]
    {
        (!s.window.hidden && s.window.focused) || any_focused()
    }
    #[cfg(all(not(target_os = "linux"), not(target_arch = "wasm32")))]
    {
        let _ = s;
        rune_notify::app_focused()
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = s;
        false
    }
}

pub fn life(id: &str, event: life::LifeEvent) -> life::LifeEffect {
    let effect = OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let w = o.iter_mut().find(|w| w.id == id)?;
        let (next, effect) = w.life.step(event);
        w.life = next;
        o.retain(|w| w.life != life::Life::Closed);
        Some(effect)
    }).unwrap_or(life::LifeEffect::None);
    match effect {
        life::LifeEffect::SaveIds => store::save_ids(&saved_ids()),
        life::LifeEffect::Forget => {
            store::save_ids(&saved_ids());
            store::forget(id);
        }
        life::LifeEffect::None | life::LifeEffect::Keep => {}
    }
    effect
}

fn saved_ids() -> Vec<String> {
    OPEN.with(|o| o.borrow().iter().filter(|w| w.life.listed()).map(|w| w.id.clone()).collect())
}

pub fn host_window_count() -> usize {
    OPEN.with(|o| o.borrow().iter().filter(|w| w.life.saved()).count())
}

pub fn wake_all_windows() {
    let apps: Vec<AppHandle<App>> = OPEN.with(|o| o.borrow().iter().map(|w| w.app.clone()).collect());
    for app in apps {
        app.wake();
    }
}

pub fn sync_color_scheme(exclude_id: &str, scheme: crate::settings::Scheme) {
    let color_scheme = scheme.color_scheme();
    let others: Vec<AppHandle<App>> = OPEN.with(|o| {
        o.borrow()
            .iter()
            .filter(|w| w.id != exclude_id && w.life != life::Life::Kept)
            .map(|w| w.app.clone())
            .collect()
    });
    for app in others {
        app.update_if(move |s, tx| {
            if s.settings.scheme == scheme {
                return false;
            }
            s.settings.scheme = scheme;
            tx.set_color_scheme(color_scheme);
            tx.instant();
            true
        });
    }
}

pub fn sync_keep_service_running(exclude_id: &str, enabled: bool) {
    let others: Vec<AppHandle<App>> = OPEN.with(|o| {
        o.borrow()
            .iter()
            .filter(|w| w.id != exclude_id && w.life != life::Life::Kept)
            .map(|w| w.app.clone())
            .collect()
    });
    for app in others {
        app.update_if(move |s, _| {
            if s.settings.keep_service_running == enabled {
                return false;
            }
            s.settings.keep_service_running = enabled;
            true
        });
    }
}

pub fn sync_settings(exclude_id: &str, next: &crate::settings::Settings) {
    let others: Vec<AppHandle<App>> = OPEN.with(|o| {
        o.borrow()
            .iter()
            .filter(|w| w.id != exclude_id && w.life != life::Life::Kept)
            .map(|w| w.app.clone())
            .collect()
    });
    for app in others {
        let next = next.clone();
        app.update_if(move |s, tx| {
            if *s.settings == next {
                return false;
            }
            let prev_scheme = s.settings.scheme;
            let prev_fonts = crate::settings::families(&s.settings);
            let prev_layout = s.settings.effective_tab_layout();
            let prev_reduce = s.settings.reduce_motion;
            let prev_term_font = (s.settings.terminal_font, s.settings.terminal_font_name.clone());
            let prev_keybinds = s.settings.keybinds.clone();
            let prev_spell = s.settings.spellcheck_languages.clone();
            *s.settings = next;
            if prev_scheme != s.settings.scheme {
                tx.set_color_scheme(s.settings.scheme.color_scheme());
            }
            let next_fonts = crate::settings::families(&s.settings);
            if prev_fonts != next_fonts {
                tx.set_font_families(next_fonts.0, next_fonts.1);
            }
            if prev_layout != s.settings.effective_tab_layout() {
                s.sync_tab_layout(tx);
            }
            if prev_reduce != s.settings.reduce_motion {
                s.apply_reduce_motion();
            }
            if prev_term_font != (s.settings.terminal_font, s.settings.terminal_font_name.clone()) {
                s.diag.knobs.set(&crate::terminal::TERM_FONT, s.settings.terminal_font as f32);
                crate::terminal::set_custom_font(&s.settings.terminal_font_name);
            }
            if prev_keybinds != s.settings.keybinds {
                crate::keymap::overrides::apply(&s.settings.keybinds);
                crate::menubar::refresh();
            }
            if prev_spell != s.settings.spellcheck_languages {
                rune::spell::set_languages(&s.settings.spellcheck_languages);
            }
            tx.instant();
            true
        });
    }
}

pub fn sync_zoom(exclude_id: &str, level: f32) {
    let others: Vec<AppHandle<App>> = OPEN.with(|o| {
        o.borrow()
            .iter()
            .filter(|w| w.id != exclude_id && w.life != life::Life::Kept)
            .map(|w| w.app.clone())
            .collect()
    });
    for app in others {
        app.update_if(move |s, tx| {
            if (*s.zoom - level).abs() < f32::EPSILON {
                return false;
            }
            *s.zoom = level;
            s.gestures.zoom_pinch.leveled();
            tx.instant();
            true
        });
    }
}

fn close_settings_window() {
    let settings: Vec<AppHandle<App>> = OPEN.with(|o| {
        o.borrow()
            .iter()
            .filter(|w| w.life.is_settings())
            .map(|w| w.app.clone())
            .collect()
    });
    for app in settings {
        app.close();
    }
}
pub fn handle(id: &str) -> Option<WindowHandle> {
    OPEN.with(|o| o.borrow().iter().find(|w| w.id == id && w.life != life::Life::Kept).map(|w| w.handle.clone()))
}

pub fn view_scale(s: &App) -> f32 {
    let win = handle(&s.window.id)
        .and_then(|h| h.scale().map(|s| s as f32))
        .or_else(|| (s.window.scale > 0.0).then_some(s.window.scale))
        .or_else(|| crate::arg("--scale").and_then(|v| v.parse::<f32>().ok()))
        .filter(|&v| v > 0.0);
    match win {
        Some(w) => w * (*s.zoom).clamp(0.25, 4.0),
        None => session_view::scroller::device_scale(),
    }
}

pub fn connect(server: &opencode_kit::client::Server, wake: rune::Waker) -> (Sender<Request>, Sender<Write>, Receiver<Incoming>) {
    opencode_kit::client::connect_workers(server.clone(), wake)
}


impl App {
    pub(crate) fn strip_laid_out(&mut self, rect: [f32; 4]) {
        let rect = rect.map(|v| v * *self.zoom);
        self.window.strip = Some(rect);
        let id = self.window.id.clone();
        OPEN.with(|o| o.borrow_mut().iter_mut().filter(|w| w.id == id).for_each(|w| w.strip = Some(rect)));
    }

    pub(crate) fn poll_window(&mut self) {
        self.poll_tear();
        if self.window.strip.is_some() && self.tab_layout() == crate::layout_state::TabLayout::Inbox {
            self.window.strip = None;
            let id = self.window.id.clone();
            OPEN.with(|o| o.borrow_mut().iter_mut().filter(|w| w.id == id).for_each(|w| w.strip = None));
        }
        if self.window.id.is_empty() || !self.persists() || (*self.clock - self.window.read_at.get()).abs() < 0.5 {
            return;
        }
        self.window.read_at.set(*self.clock);
        let Some(frame) = self.window_frame() else { return };
        if self.window.saved != Some(frame) {
            self.window.saved = Some(frame);
            store::save_frame(&self.window.id, frame);
        }
    }

    fn window_frame(&mut self) -> Option<store::Frame> {
        let p = handle(&self.window.id)?.placement()?;
        self.set_browser_window_minimized(p.minimized);
        if crate::plugin_host::services::app_meta::step_visibility(
            self,
            crate::plugin_host::services::app_meta::VisibilityEvent::Minimized(p.minimized),
        ) {
            crate::plugin_host::bump();
        }
        let (next, frame) = self.window.placement.step(p);
        if self.window.placement != next {
            self.window.placement = next;
        }
        frame
    }

    pub(crate) fn window_closed(&mut self) {
        let id = self.window.id.clone();
        if id.is_empty() {
            return;
        }
        self.window.focused = false;
        set_focused(&id, false);
        let frame = self.window_frame();
        if !self.persists() {
            OPEN.with(|o| o.borrow_mut().retain(|w| w.id != id));
            crate::plugin_host::on_host_window_closed(host_window_count());
            return;
        }
        if self.window.is_settings() {
            let _ = life(&id, life::LifeEvent::Closing { keep: true });
            life(&id, life::LifeEvent::Closed);
            if let Some(frame) = frame.or(self.window.saved) {
                store::save_frame(&id, frame);
            }
            return;
        }
        let last = OPEN.with(|o| !o.borrow().iter().any(|w| w.id != id && w.life.saved()));
        if !last && !rune::quitting() {
            self.keep_closed_window(frame.or(self.window.saved));
        }
        let effect = life(&id, life::LifeEvent::Closing { keep: rune::quitting() || last });
        life(&id, life::LifeEvent::Closed);
        if last {
            close_settings_window();
        }
        crate::plugin_host::on_host_window_closed(host_window_count());
        if effect != life::LifeEffect::Keep {
            return;
        }
        if let Some(frame) = frame {
            store::save_frame(&id, frame);
        }
    }

    pub(crate) fn window_quitting(&mut self) {
        if self.window.id.is_empty() || !self.persists() {
            return;
        }
        if !self.window.is_settings() {
            store::save_ids(&saved_ids());
        }
        if let Some(frame) = self.window_frame() {
            self.window.saved = Some(frame);
            store::save_frame(&self.window.id, frame);
        }
    }
}