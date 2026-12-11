
#![forbid(unsafe_code)]

pub mod queue;

use std::cell::Cell;
use std::hash::{DefaultHasher, Hash, Hasher};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::OnceLock;

use rune::Tx;

pub use queue::Tip;
use queue::{Effect, Event, History, Poll};

const GLOBAL: &str = "opencode.global.dat";
const KEY: &str = "tips.queue";

#[cfg(not(target_arch = "wasm32"))]
static HEX_INSTALLED: OnceLock<bool> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TipRoute(pub u64);

impl TipRoute {
    pub fn from_hash(route: &(impl Hash + ?Sized)) -> Self {
        let mut hasher = DefaultHasher::new();
        route.hash(&mut hasher);
        Self(hasher.finish())
    }
}

pub trait TipsHost: opencode_kernel::AppEnv {
    fn tips(&self) -> &Tips;
    fn tips_mut(&mut self) -> &mut Tips;
    fn is_connected(&self) -> bool;
    fn is_window_open(&self) -> bool;
    fn is_touch_device(&self) -> bool {
        false
    }
    fn route_key(&self) -> TipRoute;
    fn browse_installed(&self) -> Option<bool>;
    fn sync_mcp(&mut self);
    fn read_json(&self, ns: &str, key: &str) -> Option<serde_json::Value>;
    fn write_json(&self, ns: &str, key: &str, val: &serde_json::Value);
    fn show_tip_toast(&mut self, tip: Tip) -> u64;
    fn dismiss_toast(&mut self, id: u64);
    fn open_tip_target(&mut self, tip: Tip, tx: &mut Tx) {
        harness_log::open_url(tx, tip.url());
    }
}

#[derive(Default)]
pub struct Tips {
    state: queue::State,
    last_input: Cell<Option<rune::time::Instant>>,
    last_route: Cell<Option<TipRoute>>,
}

fn load(host: &dyn TipsHost) -> History {
    host.read_json(GLOBAL, KEY).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

fn save(host: &dyn TipsHost, history: &History) {
    if let Ok(v) = serde_json::to_value(history) {
        host.write_json(GLOBAL, KEY, &v);
    }
}

fn now_ms() -> i64 {
    opencode_platform::wall_ms()
}

fn run(host: &mut dyn TipsHost, event: Event) -> bool {
    let mut changed = false;
    let effects = queue::step(&mut host.tips_mut().state, event);
    for effect in effects {
        match effect {
            Effect::SyncMcp => host.sync_mcp(),
            #[cfg(not(target_arch = "wasm32"))]
            Effect::CheckHex => {
                let wake = host.waker();
                if rune::task::spawn("tip-hex", move || {
                    HEX_INSTALLED.get_or_init(hex_client::installed);
                    if let Some(wake) = wake {
                        wake();
                    }
                })
                .is_err()
                {
                    let _ = HEX_INSTALLED.set(false).ok();
                }
            }
            #[cfg(target_arch = "wasm32")]
            Effect::CheckHex => {}
            Effect::Show { tip, history } => {
                let Some(claim) = queue::Claim::take() else { continue };
                if let Some(history) = history.filter(|_| host.persists()) {
                    save(&*host, &history);
                }
                let toast = host.show_tip_toast(tip);
                queue::step(&mut host.tips_mut().state, Event::Opened { tip, toast, claim });
                changed = true;
            }
            Effect::Hide(toast) => {
                host.dismiss_toast(toast);
                changed = true;
            }
            Effect::Write(history) if host.persists() => save(&*host, &history),
            Effect::Write(_) => {}
        }
    }
    changed
}

pub fn poll(host: &mut dyn TipsHost, _tx: &mut Tx) -> bool {
    poll_with(host, false)
}

pub fn on_focus(host: &mut dyn TipsHost, focused: bool) -> bool {
    poll_with(host, focused)
}

fn poll_with(host: &mut dyn TipsHost, focused: bool) -> bool {
    if !host.persists() {
        return false;
    }
    let input = rune::last_input();
    let had_input = host.tips().last_input.replace(input) != input;
    let route = host.route_key();
    let route_changed = match host.tips().last_route.replace(Some(route)) {
        Some(prev) => prev != route,
        None => false,
    };
    let acted = focused || had_input || route_changed;
    let now = now_ms();
    let mut history = load(&*host);
    if history.first_seen == 0 {
        history.first_seen = now;
        save(&*host, &history);
    }
    let poll = Poll {
        clock: host.clock(),
        now,
        history,
        browse_installed: host.browse_installed(),
        #[cfg(target_arch = "wasm32")]
        hex_installed: Some(false),
        #[cfg(not(target_arch = "wasm32"))]
        hex_installed: HEX_INSTALLED.get().copied(),
        touch: host.is_touch_device(),
        online: host.is_connected(),
        open: host.is_window_open(),
        acted,
    };
    run(host, Event::Polled(poll))
}

pub fn dismissed(host: &mut dyn TipsHost, toast: u64, _tx: &mut Tx) {
    let history = load(&*host);
    run(host, Event::Handled { toast, history, now: now_ms() });
}

pub fn installed(host: &mut dyn TipsHost, toast: u64, tip: Tip, tx: &mut Tx) {
    dismissed(host, toast, tx);
    host.open_tip_target(tip, tx);
}

pub fn force(host: &mut dyn TipsHost, tip: Tip) -> bool {
    run(host, Event::Forced(tip))
}