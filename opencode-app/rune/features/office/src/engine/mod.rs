
#[cfg(not(target_arch = "wasm32"))]
pub mod download;
pub mod installer;
#[cfg(not(target_arch = "wasm32"))]
mod process;
pub mod source;
#[cfg(not(target_arch = "wasm32"))]
mod trust;
#[cfg(not(target_arch = "wasm32"))]
mod unpack;

#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};

use office_protocol::{Request, Response};

pub use installer::{Distrust, Fault, Net, OFFICE_ENGINE_REVISION, Version};
#[cfg(not(target_arch = "wasm32"))]
pub use installer::{Installed, installed, set_home};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineStatus {
    Idle,
    Downloading { downloaded_bytes: u64, total_bytes: Option<u64> },
    Verifying,
    Starting,
    Ready,
    Failed(Fault),
}

pub(crate) enum EngineEvent {
    StatusChanged(EngineStatus),
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Message(Box<Response>, Vec<u8>),
}

enum State {
    Idle,
    #[cfg(not(target_arch = "wasm32"))]
    Working { status: EngineStatus, generation: u64 },
    #[cfg(not(target_arch = "wasm32"))]
    Ready { sidecar: process::Sidecar, generation: u64 },
    Failed { fault: Fault, generation: u64 },
}

struct Manager {
    state: Mutex<State>,
    events_tx: Mutex<Option<Sender<EngineEvent>>>,
    events_rx: Mutex<Option<Receiver<EngineEvent>>>,
}

static MANAGER: OnceLock<Manager> = OnceLock::new();

fn manager() -> &'static Manager {
    MANAGER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        Manager {
            state: Mutex::new(State::Idle),
            events_tx: Mutex::new(Some(tx)),
            events_rx: Mutex::new(Some(rx)),
        }
    })
}

fn emit(ev: EngineEvent) {
    if let Ok(guard) = manager().events_tx.lock()
        && let Some(tx) = guard.as_ref()
    {
        tx.send(ev).ok();
    }
    crate::registry::redraw();
}

pub fn status() -> EngineStatus {
    let guard = manager().state.lock().unwrap_or_else(|e| e.into_inner());
    match &*guard {
        State::Idle => EngineStatus::Idle,
        #[cfg(not(target_arch = "wasm32"))]
        State::Working { status, .. } => status.clone(),
        #[cfg(not(target_arch = "wasm32"))]
        State::Ready { .. } => EngineStatus::Ready,
        State::Failed { fault, .. } => EngineStatus::Failed(fault.clone()),
    }
}

pub fn is_installed() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        installer::installed().is_some()
    }
    #[cfg(target_arch = "wasm32")]
    {
        false
    }
}

pub fn ensure_started() {
    let mut guard = manager().state.lock().unwrap_or_else(|e| e.into_inner());
    if !matches!(&*guard, State::Idle) {
        return;
    }
    start_transition(&mut guard);
}

pub fn retry() {
    let mut guard = manager().state.lock().unwrap_or_else(|e| e.into_inner());
    if !matches!(&*guard, State::Idle | State::Failed { .. }) {
        return;
    }
    start_transition(&mut guard);
}

fn start_transition(guard: &mut State) {
    let next_gen = match guard {
        State::Idle => 1,
        #[cfg(not(target_arch = "wasm32"))]
        State::Working { generation, .. } | State::Ready { generation, .. } => *generation + 1,
        State::Failed { generation, .. } => *generation + 1,
    };

    #[cfg(target_arch = "wasm32")]
    {
        *guard = State::Failed { fault: Fault::NotPublished, generation: next_gen };
        emit(EngineEvent::StatusChanged(EngineStatus::Failed(Fault::NotPublished)));
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let initial = if installer::installed().is_some() {
            EngineStatus::Starting
        } else {
            EngineStatus::Downloading { downloaded_bytes: 0, total_bytes: None }
        };
        match std::thread::Builder::new().name("office-engine-boot".into()).spawn(move || boot_worker(next_gen)) {
            Ok(_) => {
                *guard = State::Working { status: initial.clone(), generation: next_gen };
                emit(EngineEvent::StatusChanged(initial));
            }
            Err(e) => {
                let fault = Fault::Launch(format!("could not spawn boot thread: {e}"));
                *guard = State::Failed { fault: fault.clone(), generation: next_gen };
                emit(EngineEvent::StatusChanged(EngineStatus::Failed(fault)));
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn boot_worker(generation: u64) {
    let installed = match installer::installed() {
        Some(found) => found,
        None => {
            let release = match source::latest() {
                Ok(rel) => rel,
                Err(fault) => return fail_boot(generation, fault),
            };
            let result = unpack::install(
                &release,
                |downloaded_bytes, total_bytes| {
                    set_working(generation, EngineStatus::Downloading { downloaded_bytes, total_bytes });
                },
                || set_working(generation, EngineStatus::Verifying),
            );
            match result {
                Ok(found) => found,
                Err(fault) => return fail_boot(generation, fault),
            }
        }
    };

    set_working(generation, EngineStatus::Starting);
    let (sidecar_tx, sidecar_rx) = mpsc::channel();
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(crate::registry::redraw);
    let sidecar = match process::Sidecar::spawn(&installed.bin, sidecar_tx, wake) {
        Ok(s) => s,
        Err(fault) => return fail_boot(generation, fault),
    };

    let still_current = {
        let mut guard = manager().state.lock().unwrap_or_else(|e| e.into_inner());
        let ok = matches!(&*guard, State::Working { generation: cur, .. } if *cur == generation);
        if ok {
            *guard = State::Ready { sidecar, generation };
            true
        } else {
            drop(guard);
            sidecar.shutdown();
            false
        }
    };
    if !still_current {
        return;
    }
    emit(EngineEvent::StatusChanged(EngineStatus::Ready));

    for ev in sidecar_rx {
        match ev {
            process::SidecarEvent::Message(resp, payload) => {
                emit(EngineEvent::Message(resp, payload));
            }
            process::SidecarEvent::Exited { stderr } => {
                let fault = Fault::Stopped { stderr };
                let mut guard = manager().state.lock().unwrap_or_else(|e| e.into_inner());
                if matches!(&*guard, State::Ready { generation: cur, .. } if *cur == generation) {
                    *guard = State::Failed { fault: fault.clone(), generation };
                    drop(guard);
                    emit(EngineEvent::StatusChanged(EngineStatus::Failed(fault)));
                }
                break;
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn set_working(generation: u64, status: EngineStatus) {
    let mut guard = manager().state.lock().unwrap_or_else(|e| e.into_inner());
    if let State::Working { status: cur, generation: g } = &mut *guard
        && *g == generation
    {
        *cur = status.clone();
        drop(guard);
        emit(EngineEvent::StatusChanged(status));
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn fail_boot(generation: u64, fault: Fault) {
    let mut guard = manager().state.lock().unwrap_or_else(|e| e.into_inner());
    if matches!(&*guard, State::Working { generation: cur, .. } if *cur == generation) {
        *guard = State::Failed { fault: fault.clone(), generation };
        drop(guard);
        emit(EngineEvent::StatusChanged(EngineStatus::Failed(fault)));
    }
}

pub(crate) fn send(req: Request, payload: Vec<u8>) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (req, payload);
        false
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let guard = manager().state.lock().unwrap_or_else(|e| e.into_inner());
        match &*guard {
            State::Ready { sidecar, .. } => sidecar.send(req, payload),
            _ => false,
        }
    }
}

pub(crate) fn drain_events() -> Vec<EngineEvent> {
    let mut out = Vec::new();
    if let Ok(guard) = manager().events_rx.lock()
        && let Some(rx) = guard.as_ref()
    {
        while let Ok(ev) = rx.try_recv() {
            out.push(ev);
        }
    }
    out
}

pub fn quit() {
    let previous = {
        let mut guard = manager().state.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::replace(&mut *guard, State::Idle)
    };
    #[cfg(not(target_arch = "wasm32"))]
    if let State::Ready { sidecar, .. } = previous {
        sidecar.shutdown();
    }
    #[cfg(target_arch = "wasm32")]
    let _ = previous;
}

pub fn check_ready() -> Result<String, String> {
    #[cfg(target_arch = "wasm32")]
    {
        Err("Office engine is not supported on wasm32".to_owned())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(found) = installer::installed() {
            let (tx, _rx) = mpsc::channel();
            let sidecar = process::Sidecar::spawn(&found.bin, tx, Arc::new(|| {})).map_err(|f| f.to_string())?;
            sidecar.shutdown();
            Ok(format!("installed sidecar verified ({})", found.bin.display()))
        } else if source::configured() {
            Ok(format!("lazy engine configured ({})", source::source_url()))
        } else {
            Ok("lazy engine not installed (no published source pinned in this build)".to_owned())
        }
    }
}