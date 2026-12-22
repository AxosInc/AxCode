
use std::cell::OnceCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use hex_client::Presence;
use rune::Waker;

use crate::DictationHost;

pub(crate) enum Backend {
    Fake,
    Hex { file: PathBuf, support: PathBuf },
}

impl Backend {
    pub(crate) fn watch(&self, wake: Option<&Waker>) -> Option<Presence> {
        match self {
            Backend::Fake => Some(Presence::Running),
            Backend::Hex { .. } if hex_client::MIC_WITHOUT_HEX => None,
            Backend::Hex { file, support } => WATCH.with(|w| {
                let w = w.get_or_init(|| Watch::spawn(file.clone(), support.clone()));
                if let Some(wake) = wake {
                    w.wakes.lock().unwrap_or_else(|e| e.into_inner()).push(wake.clone());
                }
                w.presence()
            }),
        }
    }
}

fn arg(name: &str) -> Option<String> {
    let a = rune::extra_args();
    a.iter().position(|x| x == name).and_then(|i| a.get(i + 1).cloned())
}

pub(crate) fn detect(host: &dyn DictationHost) -> Backend {
    let headless = host.is_headless() || arg("--scene").is_some() || arg("--fixture").is_some();
    if std::env::var_os("SEER_HEX").is_none() && headless {
        return Backend::Fake;
    }
    let support = host.hex_support_dir().unwrap_or_default();
    Backend::Hex { file: hex_client::discovery(&support), support }
}

thread_local! {
    static WATCH: OnceCell<Watch> = const { OnceCell::new() };
}

struct Watch {
    seen: Arc<AtomicU8>,
    wakes: Arc<Mutex<Vec<Waker>>>,
}

impl Watch {
    fn spawn(file: PathBuf, support: PathBuf) -> Watch {
        use notify::Watcher as _;
        let seen = Arc::new(AtomicU8::new(0));
        let wakes: Arc<Mutex<Vec<Waker>>> = Arc::default();
        let woken = wakes.clone();
        let (changed, changes) = mpsc::channel::<()>();
        let slot = seen.clone();
        drop(std::thread::Builder::new().name("hex-presence".to_owned()).spawn(move || {
            let mut watcher = notify::recommended_watcher(move |_: notify::Result<notify::Event>| {
                let _ = changed.send(()).ok();
            })
            .ok();
            let dir = file.parent().map(PathBuf::from).unwrap_or_default();
            let mut watching: Option<PathBuf> = None;
            loop {
                let target = dir.ancestors().find(|d| d.is_dir()).map(PathBuf::from);
                if target != watching
                    && let (Some(w), Some(to)) = (watcher.as_mut(), &target)
                {
                    if let Some(old) = &watching {
                        drop(w.unwatch(old));
                    }
                    drop(w.watch(to, notify::RecursiveMode::NonRecursive));
                    watching = target;
                }
                let now = match hex_client::presence(&file, &support) {
                    Presence::Missing => 1,
                    Presence::Stopped => 2,
                    Presence::Running => 3,
                };
                if slot.swap(now, Ordering::AcqRel) != now {
                    for wake in woken.lock().unwrap_or_else(|e| e.into_inner()).iter() {
                        wake();
                    }
                }
                if changes.recv().is_err() {
                    return;
                }
                while changes.recv_timeout(std::time::Duration::from_millis(50)).is_ok() {}
            }
        }));
        Watch { seen, wakes }
    }

    fn presence(&self) -> Option<Presence> {
        match self.seen.load(Ordering::Acquire) {
            1 => Some(Presence::Missing),
            2 => Some(Presence::Stopped),
            3 => Some(Presence::Running),
            _ => None,
        }
    }
}