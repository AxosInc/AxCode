
use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use opencode_storage::{AppStorage, BootPacket, FlushReason, ImportGroup, Lookup, Opening, PluginRecord, Storage, StorageConfig, WindowFrame};
use rune::Waker;
use serde_json::Value;

enum Phase {
    Memory(Storage),
    Opening { opening: Opening },
    Booted { boot: Arc<BootPacket>, opening: Opening, queued: Queued },
    Joining { boot: Arc<BootPacket>, queued: Queued },
    Early { storage: Storage, boot: Arc<BootPacket> },
    Ready(Storage),
}

enum Effect {
    Join(Opening),
    JoinNow(Opening),
    Adopt(Storage, Queued, Opened, Frame),
    Presented(Storage),
}

enum Opened {
    Saving { drafts_replayed: bool, dropped_drafts: Option<(usize, String)> },
    Memory(String),
    InUse,
    Fresh(std::path::PathBuf),
}

impl Opened {
    fn of(report: opencode_storage::BootReport) -> Opened {
        match (report.error, report.damaged) {
            (Some(why), _) if why == opencode_storage::IN_USE => Opened::InUse,
            (Some(why), _) => Opened::Memory(why),
            (None, Some(kept)) => Opened::Fresh(kept),
            (None, None) => {
                #[cfg(not(target_arch = "wasm32"))]
                let dropped_drafts = (report.import.seeded_dropped_drafts > 0).then(|| (report.import.seeded_dropped_drafts, report.import.seeded_source_dir.as_ref().map_or_else(String::new, |p| p.display().to_string())));
                #[cfg(target_arch = "wasm32")]
                let dropped_drafts = None;
                Opened::Saving { drafts_replayed: !report.created && report.journal_replayed, dropped_drafts }
            }
        }
    }
}

enum Frame { Presented, Pending }

enum Event {
    TakeBoot,
    Presented,
    Joined(Storage, Opened),
    Quit,
    Need,
}

pub const DEV: &str = "rune.dev";

static PHASE: Mutex<Option<Phase>> = Mutex::new(None);
static READY: Condvar = Condvar::new();
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Memory(String),
    InUse,
    Waiting,
    Damaged(String),
    Checkpoint,
    FirstRun,
    Saving,
    NotSaving { full: bool, why: String },
    SeedDroppedDrafts { count: usize, official_dir: String },
}

enum BootNotice {
    Booting,
    HeldOwed(Notice),
    HeldTold,
    Owed(Notice),
    Settled,
    DraftsReplayed,
}

enum BootNoticeEvent {
    Held(Notice),
    Adopted { opened: Opened, held_by_another_copy: bool },
    Take,
}

impl BootNotice {
    fn drafts_replayed(&self) -> bool { matches!(self, Self::DraftsReplayed) }

    fn step(&mut self, event: BootNoticeEvent) -> Option<Notice> {
        match (std::mem::replace(self, Self::Settled), event) {
            (Self::Booting, BootNoticeEvent::Held(notice)) => { *self = Self::HeldOwed(notice); None }
            (Self::Booting, BootNoticeEvent::Adopted { opened, .. }) => {
                *self = match opened {
                    Opened::Memory(why) => Self::Owed(Notice::Memory(why)),
                    Opened::InUse => Self::Owed(Notice::InUse),
                    Opened::Fresh(kept) => Self::Owed(Notice::Damaged(kept.display().to_string())),
                    Opened::Saving { dropped_drafts: Some((count, official_dir)), .. } => Self::Owed(Notice::SeedDroppedDrafts { count, official_dir }),
                    Opened::Saving { drafts_replayed: true, dropped_drafts: None } => Self::DraftsReplayed,
                    Opened::Saving { drafts_replayed: false, dropped_drafts: None } => Self::Settled,
                };
                None
            }
            (held @ (Self::HeldOwed(_) | Self::HeldTold), BootNoticeEvent::Adopted { opened, held_by_another_copy }) => {
                let kept_notice = match held { Self::HeldOwed(n) => Some(n), _ => None };
                *self = match opened {
                    Opened::Memory(_) if held_by_another_copy => Self::Owed(Notice::InUse),
                    Opened::Memory(_) => kept_notice.map_or(Self::Settled, Self::Owed),
                    Opened::InUse => Self::Owed(Notice::InUse),
                    Opened::Fresh(kept) => Self::Owed(Notice::Damaged(kept.display().to_string())),
                    Opened::Saving { .. } => Self::Owed(Notice::Saving),
                };
                None
            }
            (Self::HeldOwed(n), BootNoticeEvent::Take) => { *self = Self::HeldTold; Some(n) }
            (Self::Owed(n), BootNoticeEvent::Take) => { *self = Self::Settled; Some(n) }
            (state, _) => { *self = state; None }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WriteStatus { Saving, Failed, DiskFull }

impl WriteStatus {
    fn step(&mut self, trouble: Option<opencode_storage::WriteTrouble>) -> Option<Notice> {
        let next = match &trouble {
            None => Self::Saving,
            Some(opencode_storage::WriteTrouble::Failed(_)) => Self::Failed,
            Some(opencode_storage::WriteTrouble::DiskFull) => Self::DiskFull,
        };
        if next == *self { return None; }
        let was = std::mem::replace(self, next);
        match trouble {
            Some(opencode_storage::WriteTrouble::DiskFull) => Some(Notice::NotSaving { full: true, why: String::new() }),
            Some(opencode_storage::WriteTrouble::Failed(why)) => Some(Notice::NotSaving { full: false, why }),
            None if was != Self::Saving => Some(Notice::Saving),
            None => None,
        }
    }
}

struct Told {
    boot: BootNotice,
    writes: WriteStatus,
}

static TOLD: Mutex<Told> = Mutex::new(Told { boot: BootNotice::Booting, writes: WriteStatus::Saving });

fn told() -> MutexGuard<'static, Told> {
    TOLD.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
static WAKERS: Mutex<Vec<Waker>> = Mutex::new(Vec::new());
#[cfg(not(target_arch = "wasm32"))]
static BOOT_BYTES: std::sync::OnceLock<(usize, usize)> = std::sync::OnceLock::new();

fn step(phase: Phase, event: Event) -> (Phase, Option<Effect>) {
    match (phase, event) {
        (Phase::Opening { opening }, Event::TakeBoot | Event::Presented) => {
            let boot = Arc::new(opening.boot());
            rune::marks::mark("storage.boot");
            if boot.source.held() {
                let notice = match boot.source {
                    opencode_storage::BootSource::Checkpoint | opencode_storage::BootSource::Denied if opencode_storage::held_by_another_copy() => Notice::Waiting,
                    opencode_storage::BootSource::Checkpoint => Notice::Checkpoint,
                    _ => Notice::FirstRun,
                };
                told().boot.step(BootNoticeEvent::Held(notice));
            }
            (Phase::Booted { boot, opening, queued: Queued::default() }, None)
        }
        (Phase::Opening { opening }, Event::Quit) => (Phase::Joining { boot: Arc::default(), queued: Queued::default() }, Some(Effect::JoinNow(opening))),
        (Phase::Booted { boot, mut opening, queued }, Event::Presented) => match opening.try_storage() {
            Some((storage, report)) => (Phase::Ready(storage.clone()), Some(Effect::Adopt(storage, queued, Opened::of(report), Frame::Presented))),
            None => (Phase::Joining { boot, queued }, Some(Effect::Join(opening))),
        },
        (Phase::Booted { boot, .. } | Phase::Joining { boot, .. }, Event::Quit) if boot.source.held() => (Phase::Memory(Storage::memory()), None),
        (Phase::Booted { boot, opening, queued }, Event::Quit) => (Phase::Joining { boot, queued }, Some(Effect::JoinNow(opening))),
        (Phase::Booted { boot, mut opening, queued }, Event::Need) => match opening.try_storage() {
            Some((storage, report)) => (Phase::Early { storage: storage.clone(), boot }, Some(Effect::Adopt(storage, queued, Opened::of(report), Frame::Pending))),
            None => (Phase::Booted { boot, opening, queued }, None),
        },
        (Phase::Joining { queued, .. }, Event::Joined(storage, opened)) => (Phase::Ready(storage.clone()), Some(Effect::Adopt(storage, queued, opened, Frame::Presented))),
        (Phase::Early { storage, .. }, Event::Presented) => (Phase::Ready(storage.clone()), Some(Effect::Presented(storage))),
        (phase, _) => (phase, None),
    }
}

type QueuedPreview = (String, String, Option<(i64, Arc<[u8]>)>);
type StorageTask = Box<dyn FnOnce(&Storage) + Send>;

#[derive(Default)]
struct Queued {
    state: Vec<(String, String, Option<Arc<str>>)>,
    docs: Vec<(String, Option<String>, u64)>,
    frames: Vec<(String, WindowFrame)>,
    forgotten: Vec<String>,
    previews: Vec<QueuedPreview>,
    later: Vec<StorageTask>,
}

impl Queued {
    fn state(&self, name: &str, key: &str) -> Option<Option<Arc<str>>> {
        self.state.iter().rev().find(|(n, k, _)| n == name && k == key).map(|(_, _, v)| v.clone())
    }

    fn doc(&self, key: &str) -> Option<Option<String>> {
        self.docs.iter().rev().find(|(k, ..)| k == key).map(|(_, v, _)| v.clone())
    }

    fn apply(self, s: &Storage) {
        for (name, key, value) in self.state {
            match value {
                Some(v) => s.state().set(&name, &key, v),
                None => s.state().delete(&name, &key),
            };
        }
        for (key, value, rev) in self.docs {
            s.documents().set_rev(&key, value, rev);
        }
        for (id, frame) in self.frames {
            s.windows().set_frame(&id, frame);
        }
        for id in self.forgotten {
            s.windows().forget(&id);
        }
        for (server, session, value) in self.previews {
            s.previews().set(&server, &session, value);
        }
        for f in self.later {
            f(s);
        }
    }
}

fn lock() -> MutexGuard<'static, Option<Phase>> {
    PHASE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn send(event: Event) {
    let effect = {
        let mut guard = lock();
        let Some(phase) = guard.take() else { return };
        let (next, mut effect) = step(phase, event);
        if let Some(Effect::Adopt(_, _, opened, _)) = &mut effect {
            let was_opened = std::mem::replace(opened, Opened::Saving { drafts_replayed: false, dropped_drafts: None });
            let held_by_another_copy = matches!(was_opened, Opened::Memory(_)) && opencode_storage::held_by_another_copy();
            told().boot.step(BootNoticeEvent::Adopted { opened: was_opened, held_by_another_copy });
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Phase::Booted { boot, .. } = &next {
            BOOT_BYTES.get_or_init(|| (boot.len(), boot.plugin_bytes()));
        }
        *guard = Some(next);
        effect
    };
    match effect {
        Some(Effect::Join(opening)) => {
            let spawned = std::thread::Builder::new().name("opencode-storage-join".into()).spawn(move || joined(opening));
            if let Err(e) = spawned {
                eprintln!("opencode-storage: couldn't start the join thread: {e}");
            }
        }
        Some(Effect::JoinNow(opening)) => joined(opening),
        Some(Effect::Adopt(storage, queued, _, frame)) => {
            queued.apply(&storage);
            READY.notify_all();
            if matches!(frame, Frame::Presented) {
                storage.first_frame_presented(Some(Box::new(wake_all)));
                wake_all();
            }
        }
        Some(Effect::Presented(storage)) => {
            storage.first_frame_presented(Some(Box::new(wake_all)));
            wake_all();
        }
        None => {}
    }
}

fn joined(opening: Opening) {
    let (storage, report) = opening.storage();
    send(Event::Joined(storage, Opened::of(report)));
}

pub fn take_notice() -> Option<Notice> {
    let mut t = told();
    if let Some(n) = t.boot.step(BootNoticeEvent::Take) {
        return Some(n);
    }
    t.writes.step(opencode_storage::write_trouble())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn claimed() {
    rune::marks::mark("instance.claimed");
    if let Some(Phase::Opening { opening } | Phase::Booted { opening, .. }) = &*lock() {
        opening.proceed();
    }
}

pub fn drafts_replayed() -> bool {
    told().boot.drafts_replayed()
}

pub(crate) fn wake_all() {
    for w in WAKERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter() {
        w();
    }
}

pub fn start() {
    let phase = match config() {
        Some(config) => Phase::Opening { opening: Storage::open_async(config) },
        None => Phase::Memory(Storage::memory()),
    };
    *lock() = Some(phase);
    rune::marks::mark("storage.started");
    rune::marks::mark("instance.claim");
}

fn config() -> Option<StorageConfig> {
    if !crate::attended() || crate::arg("--fixture").is_some() || crate::demo::requested() {
        return None;
    }
    let mut sidecar = vec![opencode_kit::client::DEFAULT_SERVER.to_owned()];
    sidecar.extend(crate::arg("--server"));
    let groups = ImportGroup::ALL.to_vec();
    let config = StorageConfig::app(AppStorage { data: crate::dirs::data(), updates: crate::dirs::updates(), official: crate::dirs::official(), sidecar, groups, clock: crate::wall_ms })?;
    Some(crate::glyph_masks::early(config.after_claim().on_packet(|| rune::marks::mark("storage.packet"))))
}

pub fn presented() {
    send(Event::TakeBoot);
    send(Event::Presented);
}

pub fn join_for_headless() {
    presented();
    let guard = lock();
    READY
        .wait_timeout_while(guard, Duration::from_secs(5), |g| matches!(g, Some(Phase::Joining { .. })))
        .ok();
}

pub fn on_ready(waker: Waker) {
    let ready = is_ready();
    WAKERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(waker.clone());
    if ready {
        waker();
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn on_disk() -> bool {
    !matches!(&*lock(), Some(Phase::Memory(_)) | None)
}

pub fn is_ready() -> bool {
    matches!(&*lock(), Some(Phase::Ready(_) | Phase::Early { .. } | Phase::Memory(_)) | None)
}

fn with<R>(ready: impl FnOnce(&Storage) -> R, booting: impl FnOnce(&BootPacket, &mut Queued) -> R) -> R {
    let mut guard = lock();
    if matches!(&*guard, Some(Phase::Opening { .. })) {
        drop(guard);
        send(Event::TakeBoot);
        guard = lock();
    }
    match &mut *guard {
        Some(Phase::Ready(s) | Phase::Early { storage: s, .. } | Phase::Memory(s)) => {
            let s = s.clone();
            drop(guard);
            ready(&s)
        }
        Some(Phase::Booted { boot, queued, .. } | Phase::Joining { boot, queued }) => {
            let boot = boot.clone();
            booting(&boot, queued)
        }
        Some(Phase::Opening { .. }) => unreachable!("the boot packet was just taken"),
        None => {
            let s = Storage::memory();
            *guard = Some(Phase::Memory(s.clone()));
            drop(guard);
            ready(&s)
        }
    }
}

pub fn text(name: &str, key: &str) -> Option<Arc<str>> {
    with(|s| s.state().text(name, key), |boot, queued| queued.state(name, key).unwrap_or_else(|| boot.state(name, key).map(Arc::from)))
}

pub fn json(name: &str, key: &str) -> Option<Value> {
    serde_json::from_str(&text(name, key)?).ok()
}

pub fn set(name: &str, key: &str, value: String) {
    put(name, key, Some(Arc::from(value)));
}

pub fn set_json(name: &str, key: &str, value: &Value) {
    set(name, key, value.to_string());
}

pub fn delete(name: &str, key: &str) {
    put(name, key, None);
}

fn put(name: &str, key: &str, value: Option<Arc<str>>) {
    with(
        |s| {
            let before = s.state().revision(name);
            let after = match &value {
                Some(v) => s.state().set(name, key, v.clone()),
                None => s.state().delete(name, key),
            };
            if after != before { s.commit_soon(); }
        },
        |boot, queued| {
            let current = queued.state(name, key).unwrap_or_else(|| boot.state(name, key).map(Arc::from));
            if current != value {
                queued.state.push((name.to_owned(), key.to_owned(), value.clone()));
            }
        },
    );
}

pub fn update(name: &str, key: &str, f: impl FnOnce(&mut serde_json::Map<String, Value>)) {
    let before = json(name, key).filter(Value::is_object).unwrap_or_else(|| Value::Object(Default::default()));
    let mut after = before.clone();
    if let Some(map) = after.as_object_mut() {
        f(map);
    }
    if after != before {
        set_json(name, key, &after);
    }
}

pub fn doc(key: &str) -> Lookup {
    with(
        |s| s.documents().get(key),
        |boot, queued| match queued.doc(key) {
            Some(v) => Lookup::Ready(v.map(Arc::from)),
            None => match boot.document(key) {
                Some(v) => Lookup::Ready(Some(Arc::from(v))),
                None => Lookup::Pending,
            },
        },
    )
}

pub fn set_doc(key: &str, value: Option<String>) {
    let rev = opencode_storage::journal::record(key, value.as_deref());
    put_doc(key, value, rev);
}

pub fn hand_off_doc(key: &str) -> u64 {
    let rev = opencode_storage::journal::latest(key);
    put_doc(key, None, 0);
    rev
}

fn put_doc(key: &str, value: Option<String>, rev: u64) {
    with(
        |s| {
            if s.documents().set_rev(key, value.clone(), rev) { s.commit_soon(); }
        },
        |boot, queued| {
            let current = queued.doc(key).unwrap_or_else(|| boot.document(key).map(str::to_owned));
            if current != value {
                queued.docs.push((key.to_owned(), value.clone(), rev));
            }
        },
    );
}

pub fn doc_keys(prefix: &str) -> Vec<String> {
    with(|s| s.documents().keys(prefix), |_, _| Vec::new())
}

pub fn load_docs(keys: &[&str], done: Box<dyn FnOnce() + Send>) {
    with(|s| s.documents().load(keys, Some(done)), |_, _| {});
}

pub fn window_ids() -> Option<Vec<String>> {
    let ids: Vec<String> = serde_json::from_str(&text("opencode.settings", "windowIds")?).ok()?;
    Some(ids.into_iter().filter(|id| !id.is_empty()).collect())
}

pub fn save_window_ids(ids: &[String]) {
    set_json("opencode.settings", "windowIds", &serde_json::json!(ids));
}

#[cfg(not(target_arch = "wasm32"))]
pub fn frame(id: &str) -> Option<WindowFrame> {
    with(|s| s.windows().frame(id), |boot, queued| queued.frames.iter().rev().find(|(i, _)| i == id).map(|(_, f)| *f).or_else(|| boot.frame(id)))
}

pub fn set_frame(id: &str, frame: WindowFrame) {
    with(
        |s| {
            if s.windows().set_frame(id, frame) { s.commit_soon(); }
        },
        |boot, queued| {
            if queued.frames.iter().rev().find(|(i, _)| i == id).map(|(_, f)| *f).or_else(|| boot.frame(id)) != Some(frame) {
                queued.frames.push((id.to_owned(), frame));
            }
        },
    );
}

pub fn items(name: &str) -> Option<Vec<(String, Arc<str>)>> {
    with(|s| s.state().items(name), |_, _| None)
}

pub fn in_memory() -> bool {
    matches!(&*lock(), Some(Phase::Memory(_)) | None)
}

pub fn is_loaded(name: &str) -> bool {
    with(|s| s.state().is_loaded(name), |_, _| false)
}

pub fn plugin_value(name: &str, key: &str) -> Lookup {
    with(
        |s| s.state().get(name, key),
        |boot, queued| match queued.state(name, key) {
            Some(v) => Lookup::Ready(v),
            None => boot.plugin_value(name, key),
        },
    )
}

pub fn need() -> bool {
    if !is_ready() {
        send(Event::TakeBoot);
        send(Event::Need);
    }
    is_ready()
}

pub fn boot_packet() -> Option<Arc<BootPacket>> {
    match &*lock() {
        Some(Phase::Booted { boot, .. } | Phase::Joining { boot, .. }) => Some(boot.clone()),
        _ => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn boot_bytes() -> Option<(usize, usize)> {
    BOOT_BYTES.get().copied()
}

pub fn plugin_records() -> Option<(BTreeMap<String, bool>, BTreeMap<String, String>)> {
    with(
        |s| Some((s.plugins().overrides().into_iter().collect(), s.plugins().trusted_all().into_iter().collect())),
        |boot, _| boot.plugins_covered().then(|| (boot.plugins().map(|(id, on)| (id.to_owned(), on)).collect(), boot.trusted().map(|(id, sha)| (id.to_owned(), sha.to_owned())).collect())),
    )
}

pub fn plugin_record(id: &str, record: PluginRecord, done: opencode_storage::Done) {
    let id = id.to_owned();
    with_storage(move |s| s.plugins().record(&id, record, Some(done)));
}

pub fn load_state(names: Vec<String>, done: Box<dyn FnOnce() + Send>) {
    with_storage(move |s| {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        s.state().load(&names, Some(done));
    });
}

pub fn with_storage(f: impl FnOnce(&Storage) + Send + 'static) {
    let f: std::cell::Cell<Option<StorageTask>> = std::cell::Cell::new(Some(Box::new(f)));
    with(
        |s| {
            if let Some(f) = f.take() {
                f(s);
            }
        },
        |_, queued| queued.later.extend(f.take()),
    );
}

pub fn forget_window(id: &str) {
    with(
        |s| {
            s.windows().forget(id);
            s.commit_soon();
        },
        |_, queued| queued.forgotten.push(id.to_owned()),
    );
}

pub fn window_rows(id: &str) -> BTreeMap<String, Arc<str>> {
    let name = opencode_storage::window_namespace(id);
    with(
        |s| s.state().items(&name).unwrap_or_default().into_iter().collect(),
        |boot, queued| {
            let mut rows: BTreeMap<String, Arc<str>> = boot.namespace(&name).map(|(k, v)| (k.to_owned(), Arc::from(v))).collect();
            for (n, k, v) in &queued.state {
                if *n == name {
                    match v {
                        Some(v) => rows.insert(k.clone(), v.clone()),
                        None => rows.remove(k),
                    };
                }
            }
            rows
        },
    )
}

pub fn boot_preview(server: &str, session: &str) -> Option<(i64, Vec<u8>)> {
    if let Some(Phase::Early { boot, .. }) = &*lock() {
        return boot.preview(server, session).map(|(at, b)| (at, b.to_vec()));
    }
    with(|_| None, |boot, _| boot.preview(server, session).map(|(at, b)| (at, b.to_vec())))
}

pub fn set_preview(server: &str, session: &str, value: Option<(i64, Arc<[u8]>)>) {
    with(|s| s.previews().set(server, session, value.clone()), |_, queued| queued.previews.push((server.to_owned(), session.to_owned(), value.clone())));
}

pub fn flush(reason: FlushReason, wait: bool) {
    if matches!(reason, FlushReason::Quit | FlushReason::SessionEnd | FlushReason::UpdateRestart) {
        send(Event::Quit);
        let mut guard = lock();
        while matches!(&*guard, Some(Phase::Joining { .. })) {
            guard = READY.wait_timeout(guard, Duration::from_secs(5)).map(|(g, _)| g).unwrap_or_else(|e| e.into_inner().0);
        }
    }
    let storage = match &*lock() { Some(Phase::Ready(s) | Phase::Early { storage: s, .. }) => s.clone(), _ => return };
    let deadline = if wait { Duration::from_secs(2) } else { Duration::ZERO };
    storage.flush(reason, deadline);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn close() {
    crate::launch::last_exit::mark_clean();
    flush(FlushReason::Quit, true);
    let storage = match &*lock() { Some(Phase::Ready(s) | Phase::Early { storage: s, .. }) => s.clone(), _ => return };
    storage.close();
}