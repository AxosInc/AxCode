
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use opencode_kit::client::Server;
use rune::time::Instant;
use serde_json::Value;

use super::{Fetch, FetchOpts};

pub struct Early {
    path: String,
    answer: Receiver<Option<Value>>,
    asked: Instant,
}

const FRESH: Duration = Duration::from_secs(10);

impl Early {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn ask(server: &Server, path: String) -> Option<Early> {
        let (out, answer) = std::sync::mpsc::channel();
        let (server, asked_path) = (server.clone(), path.clone());
        std::thread::Builder::new()
            .name("opencode-first-page".into())
            .spawn(move || {
                out.send(server.read_media_refs(&asked_path).ok()).ok();
            })
            .ok()?;
        Some(Early { path, answer, asked: Instant::now() })
    }
}

pub(super) fn fetch(server: Server, early: Option<Early>) -> Fetch {
    let early = Mutex::new(early);
    Arc::new(move |path, opts: FetchOpts| {
        let taken = if opts.single_message {
            None
        } else {
            let mut slot = early.lock().unwrap_or_else(PoisonError::into_inner);
            match &*slot {
                Some(e) if e.asked.elapsed() >= FRESH => {
                    *slot = None;
                    None
                }
                Some(e) if e.path == path => slot.take(),
                _ => None,
            }
        };
        if let Some(Ok(Some(value))) = taken.map(|early| early.answer.recv()) {
            return Ok(value);
        }
        server.read_message_page(path, opts.explicit_open, opts.single_message).map(|(value, t)| {
            crate::telemetry::note_read(t.first_byte, t.bytes, t.parsing);
            value
        })
    })
}