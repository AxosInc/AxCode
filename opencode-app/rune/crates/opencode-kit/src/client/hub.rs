
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use rune::Waker;
use rune::time::Instant;

use super::worker::{read_events, spawn_workers};
use super::{Incoming, Request, Server, Write};

pub struct EventHub {
    base: String,
    fan: Arc<Mutex<Fan>>,
}

enum Fan {
    Open(Vec<Sub>),
    Closed,
}

struct Sub {
    tx: Sender<Incoming>,
    wake: Waker,
    only: Option<&'static str>,
}

impl Sub {
    fn wants(&self, m: &Incoming) -> bool {
        self.only.is_none_or(|ty| matches!(m, Incoming::Event { ty: t, .. } if t == ty))
    }

    fn send(&self, batch: &[Incoming]) -> bool {
        let mut sent = false;
        for m in batch.iter().filter(|m| self.wants(m)) {
            if self.tx.send(m.clone()).is_err() {
                return false;
            }
            sent = true;
        }
        if sent {
            (self.wake)();
        }
        true
    }
}

impl EventHub {
    pub fn start(server: Server, idle: Duration) -> EventHub {
        let fan = Arc::new(Mutex::new(Fan::Open(Vec::new())));
        let (events, inbox) = channel();
        let to = fan.clone();
        let base = server.base.clone();
        let wake: Waker = Arc::new(|| {});
        #[cfg(target_arch = "wasm32")]
        {
            if let Err(e) = rune::task::serve("opencode-events-fan", inbox, move |m| fan_one(m, &to)) {
                eprintln!("opencode-kit: couldn't start opencode-events-fan task: {e}");
                *fan.lock().unwrap_or_else(|err| err.into_inner()) = Fan::Closed;
            } else {
                read_events(&server, idle, &events, &wake);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Err(e) = std::thread::Builder::new().name("opencode-events-fan".into()).spawn(move || fan_out(&inbox, &to)) {
                eprintln!("opencode-kit: couldn't spawn opencode-events-fan thread: {e}");
                *fan.lock().unwrap_or_else(|err| err.into_inner()) = Fan::Closed;
            } else if let Err(e) = std::thread::Builder::new()
                .name("opencode-events".into())
                .spawn(move || read_events(&server, idle, &events, &wake))
            {
                eprintln!("opencode-kit: couldn't spawn opencode-events thread: {e}");
            }
        }
        EventHub { base, fan }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn subscribe(&self, wake: Waker) -> Receiver<Incoming> {
        self.add(wake, None)
    }

    pub fn subscribe_to(&self, ty: &'static str, wake: Waker) -> Receiver<Incoming> {
        self.add(wake, Some(ty))
    }

    fn add(&self, wake: Waker, only: Option<&'static str>) -> Receiver<Incoming> {
        let (tx, rx) = channel();
        if let Fan::Open(subs) = &mut *self.fan.lock().unwrap_or_else(|e| e.into_inner()) {
            subs.push(Sub { tx, wake, only });
        }
        rx
    }
}

impl Drop for EventHub {
    fn drop(&mut self) {
        *self.fan.lock().unwrap_or_else(|e| e.into_inner()) = Fan::Closed;
    }
}

pub const HUB_AT: &str = "hubAt";

static EPOCH: OnceLock<Instant> = OnceLock::new();

pub fn heard_at(data: &serde_json::Value) -> Option<Instant> {
    Some(*EPOCH.get()? + Duration::from_micros(data[HUB_AT].as_u64()?))
}

#[cfg(not(target_arch = "wasm32"))]
fn fan_out(inbox: &Receiver<Incoming>, fan: &Mutex<Fan>) {
    let epoch = *EPOCH.get_or_init(Instant::now);
    while let Ok(first) = inbox.recv() {
        let heard = epoch.elapsed().as_micros() as u64;
        let mut batch: Vec<Incoming> = std::iter::once(first).chain(inbox.try_iter()).collect();
        for m in &mut batch {
            if let Incoming::Event { data, .. } = m
                && let Some(map) = data.as_object_mut()
            {
                map.insert(HUB_AT.into(), heard.into());
            }
        }
        let Fan::Open(subs) = &mut *fan.lock().unwrap_or_else(|e| e.into_inner()) else { return };
        subs.retain(|sub| sub.send(&batch));
    }
}

#[cfg(target_arch = "wasm32")]
fn fan_one(mut m: Incoming, fan: &Mutex<Fan>) -> std::ops::ControlFlow<()> {
    let epoch = *EPOCH.get_or_init(Instant::now);
    if let Incoming::Event { data, .. } = &mut m
        && let Some(map) = data.as_object_mut()
    {
        map.insert(HUB_AT.into(), (epoch.elapsed().as_micros() as u64).into());
    }
    let Fan::Open(subs) = &mut *fan.lock().unwrap_or_else(|e| e.into_inner()) else { return std::ops::ControlFlow::Break(()) };
    subs.retain(|sub| sub.send(std::slice::from_ref(&m)));
    std::ops::ControlFlow::Continue(())
}

pub fn connect_workers(server: Server, wake: Waker) -> (Sender<Request>, Sender<Write>, Receiver<Incoming>) {
    let (inbox_tx, inbox) = channel();
    let (req_tx, write_tx) = spawn_workers(&server, &inbox_tx, &wake);
    (req_tx, write_tx, inbox)
}