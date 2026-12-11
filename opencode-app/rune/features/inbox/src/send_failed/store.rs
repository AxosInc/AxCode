
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};

use opencode_kit::client::Write;
use opencode_storage::{self as storage, Storage, StorageOp};
use rune::Waker;

use super::{Log, Sent, row};

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Store {
    #[default]
    Memory,
    Reading { server: String },
    Open { server: String },
}

impl Store {
    pub(super) fn server(&self) -> Option<&str> {
        match self {
            Store::Memory => None,
            Store::Reading { server } | Store::Open { server } => Some(server),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Row {
    #[default]
    None,
    Written,
}

pub(super) enum Mail {
    Read(Result<Vec<Sent>, String>),
    NotSaved { id: String, handoff: Option<u32> },
    NotSent { id: String, handoff: u32 },
}

pub(super) enum Forward {
    #[cfg(not(target_arch = "wasm32"))]
    Gate { gate: std::sync::mpsc::SyncSender<bool>, handoff: u32 },
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    After { writer: std::sync::mpsc::Sender<Write>, write: Box<Write>, handoff: u32 },
}

impl Forward {
    fn handoff(&self) -> u32 {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Forward::Gate { handoff, .. } => *handoff,
            Forward::After { handoff, .. } => *handoff,
        }
    }

    fn settle(self, saved: bool, to: &str, id: String) {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Forward::Gate { gate, handoff } => {
                if gate.send(saved).is_err() && saved {
                    post(to, Mail::NotSent { id, handoff });
                }
            }
            Forward::After { writer, write, handoff } => {
                if saved && writer.send(*write).is_err() {
                    post(to, Mail::NotSent { id, handoff });
                }
            }
        }
    }
}

#[derive(Default)]
struct Mailbox {
    mail: Vec<(String, Mail)>,
    wakers: Vec<(String, Waker)>,
}

static MAILBOX: Mutex<Mailbox> = Mutex::new(Mailbox { mail: Vec::new(), wakers: Vec::new() });

fn mailbox() -> std::sync::MutexGuard<'static, Mailbox> {
    MAILBOX.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn post(server: &str, mail: Mail) {
    let wake: Vec<Waker> = {
        let mut m = mailbox();
        m.mail.push((server.to_owned(), mail));
        m.wakers.iter().filter(|(s, _)| s == server).map(|(_, w)| w.clone()).collect()
    };
    wake.iter().for_each(|w| w());
}

pub(super) fn listen(server: &str, waker: Option<Waker>) {
    let Some(waker) = waker else { return };
    let mut m = mailbox();
    if !m.wakers.iter().any(|(s, w)| s == server && std::sync::Arc::ptr_eq(w, &waker)) {
        m.wakers.push((server.to_owned(), waker));
    }
}

pub(super) fn take(server: &str) -> Vec<Mail> {
    let mut m = mailbox();
    if !m.mail.iter().any(|(s, _)| s == server) {
        return Vec::new();
    }
    let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut m.mail).into_iter().partition(|(s, _)| s == server);
    m.mail = rest;
    mine.into_iter().map(|(_, mail)| mail).collect()
}

pub(super) fn read_op(base: &str, window: &str) -> StorageOp {
    let adopt = [format!("server\n{base}"), format!("{window}\n{base}")]
        .map(|scope| format!("sha256:{}", opencode_storage::chunk::blob_id(scope.as_bytes())))
        .to_vec();
    let server = base.to_owned();
    Box::new(move |st: &Storage| {
        st.outbox().read(
            &server.clone(),
            adopt,
            Box::new(move |rows| {
                let rows = rows.map(|rows| rows.into_iter().map(row::sent).collect()).map_err(|e| e.to_string());
                post(&server, Mail::Read(rows));
            }),
        );
    })
}

pub(super) fn next_seq() -> i64 {
    static LAST: AtomicI64 = AtomicI64::new(0);
    let now = opencode_platform::wall_ms().saturating_mul(1000);
    let mut last = LAST.load(Ordering::Relaxed);
    loop {
        let next = now.max(last.saturating_add(1024));
        match LAST.compare_exchange_weak(last, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return next,
            Err(seen) => last = seen,
        }
    }
}

impl Log {
    pub(super) fn persist_op(&mut self, id: &str, forward: Option<Forward>) -> Option<StorageOp> {
        let server = self.store.server().map(str::to_owned)?;
        let s = self.sent.iter_mut().find(|s| s.id == id)?;
        if !s.journaled {
            return None;
        }
        if s.phase == super::Phase::Accepted {
            if std::mem::take(&mut s.row) == Row::Written {
                let id = id.to_owned();
                return Some(Box::new(move |st: &Storage| st.outbox().delete(&server, &id, None)));
            }
            return None;
        }
        let first = s.row == Row::None;
        s.row = Row::Written;
        let handoff = forward.as_ref().map(Forward::handoff);
        let (to, row_id) = (server.clone(), id.to_owned());
        let done: opencode_storage::Done = Box::new(move |result| match (result, forward) {
            (Ok(()), Some(f)) => {
                rune::marks::mark("outbox.committed");
                f.settle(true, &to, row_id);
            }
            (Ok(()), None) => {}
            (Err(e), forward) => {
                eprintln!("opencode-rune: outbox row {row_id} not saved: {e}");
                if let Some(f) = forward {
                    f.settle(false, &to, row_id.clone());
                }
                if first || handoff.is_some() {
                    post(&to, Mail::NotSaved { id: row_id, handoff });
                }
            }
        });
        rune::marks::mark("outbox.put");
        if first {
            let build = {
                let snapshot = s.clone();
                s.left_draft = super::LeftDraft::None;
                let (server, s) = (server.clone(), snapshot);
                Box::new(move || row::build(server, s)) as opencode_storage::OutboxBuild
            };
            return Some(Box::new(move |st: &Storage| st.outbox().put(build, Some(done))));
        }
        let update = row::update(s);
        let id = id.to_owned();
        Some(Box::new(move |st: &Storage| st.outbox().update(&server, &id, update, Some(done))))
    }

    pub(super) fn persist(&mut self, id: &str, forward: Option<Forward>) {
        if let Some(op) = self.persist_op(id, forward) {
            storage::with_storage(op);
        }
    }

    pub(super) fn forget_op(&mut self, s: &mut Sent) -> Option<StorageOp> {
        let server = self.store.server().map(str::to_owned)?;
        if std::mem::take(&mut s.row) == Row::Written {
            let id = s.id.clone();
            return Some(Box::new(move |st: &Storage| st.outbox().delete(&server, &id, None)));
        }
        None
    }

    pub(super) fn forget(&mut self, s: &mut Sent) {
        if let Some(op) = self.forget_op(s) {
            storage::with_storage(op);
        }
    }
}