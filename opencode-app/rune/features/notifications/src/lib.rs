
#![forbid(unsafe_code)]

pub mod actions;
pub mod host;
pub mod plugin;

use std::collections::VecDeque;
use std::sync::Mutex;

use opencode_kit::servers::ServerKey;
use rune::{Tx, Waker};
use serde_json::Value;

pub use actions::{Ask, Choice, Outcome};
pub use host::{NotificationReply, NotificationsHost};
pub use plugin::{PLUGIN_CAP, PluginNotice, claim_plugin_notice, clear_plugin_notifications, post_plugin_os};
pub use opencode_runtime::{NotifyKind, NotifyKind as Kind, NotifyKinds, NotifyKinds as Kinds};

pub const CAP: usize = 40;
const ASKED: usize = 500;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: String,
    pub kind: Kind,
    pub title: &'static str,
    pub body: String,
    pub session: String,
    pub ask: Option<actions::Ask>,
    pub window: String,
}

pub trait Sink {
    fn focused(&self) -> bool;
    fn post(&mut self, note: &Note, server: &str);
    fn remove(&mut self, id: &str);
    fn post_raw(&mut self, _id: &str, _title: &str, _body: &str, _info: &[(&str, &str)]) -> bool {
        false
    }
}

#[derive(Default)]
enum SinkState {
    #[default]
    Uninitialized,
    Unavailable,
    Ready(Box<dyn Sink>),
}

enum SinkEvent {
    Probe { available: bool },
    Install(Option<Box<dyn Sink>>),
}

enum SinkEffect {
    None,
    ConnectSystem,
}

fn step_sink(state: &mut SinkState, event: SinkEvent) -> SinkEffect {
    match event {
        SinkEvent::Probe { available } => {
            if !matches!(state, SinkState::Uninitialized) {
                return SinkEffect::None;
            }
            if available {
                *state = SinkState::Ready(Box::new(System));
                SinkEffect::ConnectSystem
            } else {
                *state = SinkState::Unavailable;
                SinkEffect::None
            }
        }
        SinkEvent::Install(sink) => {
            *state = match sink {
                Some(sink) => SinkState::Ready(sink),
                None => SinkState::Unavailable,
            };
            SinkEffect::None
        }
    }
}

#[derive(Default)]
pub struct Notifier {
    state: SinkState,
}

pub(crate) static CLICKS: Mutex<Vec<rune_notify::Click>> = Mutex::new(Vec::new());
static WAKERS: Mutex<Vec<Waker>> = Mutex::new(Vec::new());

#[derive(Default)]
pub struct Coordinator {
    shown: VecDeque<(String, String)>,
    asked: VecDeque<String>,
    ext_shown: VecDeque<(String, String, String, String)>,
    ext_evicted: Vec<(String, String, String)>,
    pub(crate) plugin_shown: VecDeque<(String, String, String)>,
    pub(crate) plugin_claimed: VecDeque<String>,
    pub(crate) plugin_seq: u64,
}

pub const EXT_CAP: usize = 10;

thread_local! {
    static COORDINATOR: std::cell::RefCell<Coordinator> = std::cell::RefCell::default();
}

impl Coordinator {
    fn claim(&mut self, server: &str, id: &str) -> bool {
        let key = format!("{server}\0{id}");
        if self.asked.contains(&key) {
            return false;
        }
        if self.asked.len() >= ASKED {
            self.asked.pop_front();
        }
        self.asked.push_back(key);
        true
    }
}

impl Notifier {
    pub fn shows(&self) -> bool {
        matches!(self.state, SinkState::Ready(_))
    }

    pub fn set_sink(&mut self, sink: Option<Box<dyn Sink>>) {
        step_sink(&mut self.state, SinkEvent::Install(sink));
    }

    fn click(click: rune_notify::Click) {
        CLICKS.lock().unwrap_or_else(|e| e.into_inner()).push(click);
        for wake in WAKERS.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            wake();
        }
    }

    fn post(&mut self, note: Note, server: &str, host_focused: bool) {
        let SinkState::Ready(sink) = &mut self.state else {
            return;
        };
        if host_focused || sink.focused() {
            return;
        }
        COORDINATOR.with_borrow_mut(|c| {
            c.shown.retain(|(id, _)| *id != note.id);
            if c.shown.len() >= CAP
                && let Some((oldest, _)) = c.shown.pop_front()
            {
                sink.remove(&oldest);
            }
            sink.post(&note, server);
            c.shown.push_back((note.id, server.to_owned()));
        });
    }

    fn take_out(&mut self, id: &str) {
        let SinkState::Ready(sink) = &mut self.state else {
            return;
        };
        COORDINATOR.with_borrow_mut(|c| {
            let before = c.shown.len() + c.ext_shown.len() + c.plugin_shown.len();
            c.shown.retain(|(shown, _)| shown != id);
            c.ext_shown.retain(|(shown, ..)| shown != id);
            c.plugin_shown.retain(|(shown, ..)| shown != id);
            if c.shown.len() + c.ext_shown.len() + c.plugin_shown.len() != before {
                sink.remove(id);
            }
        });
    }
}

pub fn clear_all_extensions(host: &mut dyn NotificationsHost) -> Vec<(String, String)> {
    if COORDINATOR.with_borrow(|c| c.ext_shown.is_empty()) {
        return Vec::new();
    }
    let window = host.window_id().to_owned();
    let gone: Vec<String> = COORDINATOR.with_borrow(|c| {
        c.ext_shown
            .iter()
            .map(|(.., owner)| owner)
            .filter(|owner| **owner != window && !host.window_exists(owner))
            .cloned()
            .collect()
    });
    let SinkState::Ready(sink) = &mut host.notifier_mut().state else {
        return Vec::new();
    };
    COORDINATOR.with_borrow_mut(|c| {
        let mut cleared = Vec::new();
        c.ext_shown.retain(|(os_id, ext, notif, owner)| {
            if *owner != window && !gone.contains(owner) {
                return true;
            }
            sink.remove(os_id);
            if *owner == window {
                cleared.push((ext.clone(), notif.clone()));
            }
            false
        });
        cleared
    })
}

pub fn take_extension_evicted(host: &dyn NotificationsHost) -> Vec<(String, String)> {
    let window = host.window_id();
    COORDINATOR.with_borrow_mut(|c| {
        let mut mine = Vec::new();
        c.ext_evicted.retain(|(owner, ext, notif)| {
            if owner == window {
                mine.push((ext.clone(), notif.clone()));
                return false;
            }
            host.window_exists(owner)
        });
        mine
    })
}

pub fn strip_bidi(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
        .collect()
}

pub fn answered(host: &mut dyn NotificationsHost, id: &str) {
    host.notifier_mut().take_out(&format!("req-{id}"));
}

pub fn seen(host: &mut dyn NotificationsHost, session: &str) {
    host.notifier_mut().take_out(&format!("run-{session}"));
}

pub fn quitting(host: &mut dyn NotificationsHost) {
    let own_base = host.own_server_base();
    let SinkState::Ready(sink) = &mut host.notifier_mut().state else {
        return;
    };
    let own = ServerKey::sidecar();
    COORDINATOR.with_borrow_mut(|c| {
        c.shown.retain(|(id, server)| {
            let ends = id.starts_with("req-") && click_server(own_base.as_deref(), server) == own;
            if ends {
                sink.remove(id);
            }
            !ends
        });
        for (id, ..) in c.ext_shown.drain(..) {
            sink.remove(&id);
        }
        for (id, ..) in c.plugin_shown.drain(..) {
            sink.remove(&id);
        }
    });
}

pub fn extension_notifications_allowed(host: &dyn NotificationsHost) -> bool {
    let prefs = host.notification_prefs();
    host.notifier().shows() && (prefs.agent || prefs.permissions || prefs.questions || prefs.errors)
}

pub fn post_extension(
    host: &mut dyn NotificationsHost,
    os_id: &str,
    title: &str,
    body: &str,
    ext_id: &str,
    notif_id: &str,
) -> bool {
    if !extension_notifications_allowed(host) {
        return false;
    }
    let window = host.window_id().to_owned();
    let SinkState::Ready(sink) = &mut host.notifier_mut().state else {
        return false;
    };
    let info = [
        ("kind", "extension"),
        ("ext_id", ext_id),
        ("ext_notif_id", notif_id),
        ("window", window.as_str()),
    ];
    let (title, body) = (strip_bidi(title), strip_bidi(body));
    COORDINATOR.with_borrow_mut(|c| {
        c.ext_shown.retain(|(id, ..)| id != os_id);
        while c.ext_shown.len() >= EXT_CAP
            && let Some((oldest, ext, notif, owner)) = c.ext_shown.pop_front()
        {
            sink.remove(&oldest);
            c.ext_evicted.push((owner, ext, notif));
        }
        let posted = sink.post_raw(os_id, &title, &body, &info);
        if posted {
            c.ext_shown.push_back((os_id.to_owned(), ext_id.to_owned(), notif_id.to_owned(), window.clone()));
        }
        posted
    })
}

pub fn clear_extension(host: &mut dyn NotificationsHost, os_id: &str) {
    host.notifier_mut().take_out(os_id);
}

fn decide(host: &dyn NotificationsHost, ty: &str, data: &Value, sid: &str, running_child: bool) -> Option<(Kind, &'static str, String, String)> {
    if host.is_session_silenced(sid) {
        return None;
    }
    let prefs = host.notification_prefs();
    match ty {
        "session.execution.succeeded" if prefs.agent => {
            if running_child || !host.is_root_session(sid) {
                return None;
            }
            let title = host.tab_title(sid)?;
            Some((Kind::Agent, Kind::Agent.title(), sid.to_owned(), if title.is_empty() { sid.to_owned() } else { title }))
        }
        "session.execution.failed" if prefs.errors => {
            if !host.is_root_session(sid) {
                return None;
            }
            let title = host.tab_title(sid)?;
            let body = if title.is_empty() {
                opencode_i18n::t!("notification.session.error.fallbackDescription").to_owned()
            } else {
                title
            };
            Some((Kind::Error, Kind::Error.title(), sid.to_owned(), body))
        }
        "permission.asked" | "form.created" => {
            let (kind, title, asker) = request(ty, data, sid)?;
            let required = data["metadata"]["required"].as_bool() == Some(true);
            if host.is_session_silenced(&asker) || !prefs.get(kind) || (ty == "permission.asked" && !required && host.auto_accepts_permission(&asker)) {
                return None;
            }
            let target = if host.tab_title(&asker).is_some() {
                asker.clone()
            } else {
                host.root_session_id(&asker).to_owned()
            };
            host.tab_title(&target)?;
            let body = host.session_title(&asker).filter(|t| !t.is_empty()).unwrap_or(asker);
            Some((kind, title, target, body))
        }
        _ => None,
    }
}

fn request(ty: &str, data: &Value, sid: &str) -> Option<(Kind, &'static str, String)> {
    let form = if data["form"].is_object() { &data["form"] } else { data };
    let session = form["sessionID"].as_str().or(data["sessionID"].as_str()).unwrap_or(sid).to_owned();
    if ty == "permission.asked" {
        return Some((Kind::Permission, Kind::Permission.title(), session));
    }
    match form["metadata"]["kind"].as_str()? {
        "question" => Some((Kind::Question, Kind::Question.title(), session)),
        "mcp-elicitation" => Some((Kind::Question, opencode_i18n::t!("notification.elicitation.title"), session)),
        "websearch.provider" => Some((Kind::Permission, Kind::Permission.title(), session)),
        _ => None,
    }
}

pub fn notify_event(host: &mut dyn NotificationsHost, ty: &str, data: &Value, sid: &str, running_child: bool, claim: &mut dyn FnMut(bool) -> bool) -> bool {
    if !host.notifier().shows() {
        return false;
    }
    let decided = decide(host, ty, data, sid, running_child);
    if !claim(decided.is_some()) {
        return false;
    }
    let Some((kind, title, session, body)) = decided else {
        return false;
    };
    if matches!(ty, "permission.asked" | "form.created") {
        let id = if data["form"].is_object() { &data["form"]["id"] } else { &data["id"] };
        let id = id.as_str().unwrap_or("");
        let server = host.active_server_key().as_str().to_owned();
        if id.is_empty() || !COORDINATOR.with_borrow_mut(|c| c.claim(&server, id)) {
            return false;
        }
    }
    let (id, body, ask) = match actions::ask(ty, data) {
        Some(ask) => (format!("req-{}", ask.request()), actions::body(&body, &ask), Some(ask)),
        None => (format!("run-{session}"), body, None),
    };
    let server = host.active_server_key().as_str().to_owned();
    let window = host.window_id().to_owned();
    let focused = host.is_window_focused();
    let note = Note { id, kind, title, body, session, ask, window };
    host.notifier_mut().post(note, &server, focused);
    true
}

pub fn on_action(host: &mut dyn NotificationsHost, click: &mut rune_notify::Click) -> actions::Outcome {
    actions::act(host, click)
}

pub fn poll(host: &mut dyn NotificationsHost, tx: &mut Tx) -> bool {
    if matches!(host.notifier().state, SinkState::Uninitialized) && host.persists() {
        let available = rune_notify::available();
        if matches!(step_sink(&mut host.notifier_mut().state, SinkEvent::Probe { available }), SinkEffect::ConnectSystem) {
            connect_system(host);
        }
    }
    let mut opened = false;
    for mut click in actions::take(host) {
        if click.get("kind") == Some("plugin") {
            let plugin_id = click.get("plugin_id").unwrap_or("").to_owned();
            let callback_id = click.get("callback_id").unwrap_or("").to_owned();
            let session = click.get("session").unwrap_or("").to_owned();
            let from = click.get("server").unwrap_or("").to_owned();
            let orphaned_window_cb = callback_id.starts_with("w:")
                && click.get("window") != Some(host.window_id());
            if host.is_live() && !(session.is_empty() && orphaned_window_cb) {
                host.activate_window(click.activation_token());
            }
            host.notifier_mut().take_out(&click.id);
            if !session.is_empty() {
                let own_base = host.own_server_base();
                let server = click_server(own_base.as_deref(), &from);
                host.open_session_from_notification(&server, &session, tx);
            }
            if !plugin_id.is_empty() && !callback_id.is_empty() {
                host.on_plugin_notification_clicked(&plugin_id, &callback_id, tx);
            }
            opened = true;
            continue;
        }
        if click.get("kind") == Some("extension") {
            let ext_id = click.get("ext_id").unwrap_or("").to_owned();
            let notif_id = click.get("ext_notif_id").unwrap_or("").to_owned();
            if !ext_id.is_empty() && !notif_id.is_empty() {
                if host.is_live() {
                    host.activate_window(click.activation_token());
                }
                host.notifier_mut().take_out(&click.id);
                host.on_extension_notification_clicked(&ext_id, &notif_id);
                opened = true;
            }
            continue;
        }
        match on_action(host, &mut click) {
            actions::Outcome::Answered => {
                opened = true;
                continue;
            }
            actions::Outcome::Wait => {
                CLICKS.lock().unwrap_or_else(|e| e.into_inner()).push(click);
                continue;
            }
            actions::Outcome::Open => {}
        }
        let (session, from) = (click.get("session").unwrap_or(""), click.get("server").unwrap_or(""));
        if session.is_empty() {
            continue;
        }
        if host.is_live() {
            host.activate_window(click.activation_token());
        }
        let own_base = host.own_server_base();
        let server = click_server(own_base.as_deref(), from);
        host.open_session_from_notification(&server, session, tx);
        opened = true;
    }
    opened
}

fn click_server(own_base: Option<&str>, from: &str) -> ServerKey {
    if from.is_empty() || own_base == Some(from) {
        return ServerKey::sidecar();
    }
    ServerKey::new(from)
}

fn connect_system(host: &dyn NotificationsHost) {
    if let Some(waker) = host.waker() {
        WAKERS.lock().unwrap_or_else(|e| e.into_inner()).push(waker);
    }
    rune_notify::on_click(Notifier::click);
}

struct System;

impl Sink for System {
    fn focused(&self) -> bool {
        rune_notify::app_focused()
    }

    fn post(&mut self, note: &Note, server: &str) {
        let n = rune_notify::Notification::new(&note.id, note.title)
            .body(&note.body)
            .info("session", &note.session)
            .info("server", server)
            .info("window", &note.window);
        rune_notify::post(&note.ask.as_ref().map_or(n.clone(), |ask| actions::buttons(n, ask)));
    }

    fn remove(&mut self, id: &str) {
        rune_notify::remove(&[id]);
    }

    fn post_raw(&mut self, id: &str, title: &str, body: &str, info: &[(&str, &str)]) -> bool {
        let mut n = rune_notify::Notification::new(id, title).body(body);
        for &(k, v) in info {
            n = n.info(k, v);
        }
        rune_notify::post(&n)
    }
}

pub fn clicked(click: &rune_notify::Click) {
    Notifier::click(click.clone());
}

pub fn identify(product: &win_install::Product, headless: bool) {
    if headless {
        return;
    }
    #[cfg(target_os = "windows")]
    if let Err(e) = rune_notify::adopt(&rune_notify::Identity::new(product.id(), product.name())) {
        eprintln!("notifications: {e}");
    }
    #[cfg(target_os = "linux")]
    if let Err(e) = rune_notify::register(&rune_notify::Identity::new("opencode-rune", product.name())) {
        eprintln!("notifications: {e}");
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let _ = product;
}

#[cfg(target_os = "windows")]
pub fn settle_identity(product: &win_install::Product, headless: bool) {
    static SETTLED: std::sync::Once = std::sync::Once::new();
    if headless {
        return;
    }
    let product = product.clone();
    SETTLED.call_once(move || settle_once(product));
}

#[cfg(target_os = "windows")]
fn settle_once(product: win_install::Product) {
    let spawned = std::thread::Builder::new().name("opencode-identity".into()).spawn(move || {
        let started = rune::time::Instant::now();
        let Some(root) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(std::path::Path::to_path_buf)) else {
            return;
        };
        let found = win_install::settle_identity(&product, &root);
        if let Some(done) = win_install::repair_scheme(&product, &root) {
            eprintln!("notifications: {done}");
        }
        if found == win_install::Identity::Installed
            && let Err(e) = rune_notify::adopt(&rune_notify::Identity::new(product.id(), product.name()).activation(product.scheme()))
        {
            eprintln!("notifications: {e}");
        }
        if let Err(e) = rune_notify::serve_activations(&product.toast_activator()) {
            eprintln!("notifications: toast activator: {e}");
        }
        eprintln!("notifications: {} ({found:?}), settled in {} µs off the UI thread", product.id(), started.elapsed().as_micros());
    });
    if let Err(e) = spawned {
        eprintln!("notifications: {e}");
    }
}

#[cfg(not(target_os = "windows"))]
pub fn settle_identity(product: &win_install::Product, headless: bool) {
    let _ = (product, headless);
}

pub fn take_activation(args: &[String], product: &win_install::Product) {
    if !args.iter().any(|a| a == "--toast-activated" || a.eq_ignore_ascii_case("-Embedding")) {
        return;
    }
    if let Some(click) = rune_notify::wait_activation(&product.toast_activator(), std::time::Duration::from_secs(5)) {
        Notifier::click(click);
    }
}