
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod native;
#[cfg(target_arch = "wasm32")]
pub(crate) mod web;

use std::sync::Arc;

use crate::cache::OutboxCache;
use crate::{Cmd, Done, Loaded, OutboxRow, Storage, StorageError};

pub struct OutboxPut {
    pub row: OutboxRow,
    pub blobs: Vec<(String, Arc<[u8]>)>,
    pub clear_documents: Vec<(String, u64)>,
}

pub type OutboxBuild = Box<dyn FnOnce() -> OutboxPut + Send>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OutboxUpdate {
    pub state: String,
    pub why: String,
    pub after_check: Option<String>,
    pub restored: bool,
    pub operation_json: String,
}

pub struct OutboxEntry {
    pub row: OutboxRow,
    pub blobs: Vec<(String, Arc<[u8]>)>,
}

pub type OutboxRead = Box<dyn FnOnce(Result<Vec<OutboxEntry>, StorageError>) + Send>;

pub(crate) enum OutboxOp {
    Put(OutboxBuild),
    Update { server: String, id: String, update: OutboxUpdate },
    Delete { server: String, id: String },
    Read { server: String, adopt: Vec<String>, done: OutboxRead },
}

pub(crate) fn offline(op: OutboxOp, done: Option<Done>) {
    let error = || StorageError("storage is in memory: nothing is kept".into());
    match op {
        OutboxOp::Read { done, .. } => done(Err(error())),
        _ => {
            if let Some(done) = done {
                done(Err(error()));
            }
        }
    }
}

pub(crate) fn cached(outbox: &mut OutboxCache, write: &Written) {
    let OutboxCache::Loaded(all) = outbox else { return };
    match write {
        Written::Put(row) => {
            let list = all.entry(row.server.clone()).or_default();
            match list.iter_mut().find(|r| r.id == row.id) {
                Some(r) => *r = row.clone(),
                None => list.push(row.clone()),
            }
            list.sort_by_key(|r| r.seq);
        }
        Written::Update { server, id, update } => {
            if let Some(r) = all.get_mut(server).and_then(|l| l.iter_mut().find(|r| r.id == *id)) {
                r.state.clone_from(&update.state);
                r.why.clone_from(&update.why);
                r.after_check.clone_from(&update.after_check);
                r.restored = update.restored;
                r.operation_json.clone_from(&update.operation_json);
            }
        }
        Written::Delete { server, id } => {
            if let Some(list) = all.get_mut(server) {
                list.retain(|r| r.id != *id);
            }
        }
    }
}

pub(crate) enum Written {
    Put(OutboxRow),
    Update { server: String, id: String, update: OutboxUpdate },
    Delete { server: String, id: String },
}

pub struct OutboxStore<'a> {
    pub(crate) storage: &'a Storage,
}

impl OutboxStore<'_> {
    pub fn rows(&self, server: &str) -> Option<Vec<OutboxRow>> {
        match &self.storage.cache().outbox {
            OutboxCache::Loaded(all) => Some(all.get(server).cloned().unwrap_or_default()),
            OutboxCache::Unloaded => None,
        }
    }

    pub fn servers(&self) -> Option<Vec<String>> {
        match &self.storage.cache().outbox {
            OutboxCache::Loaded(all) => Some(all.keys().cloned().collect()),
            OutboxCache::Unloaded => None,
        }
    }

    pub fn load(&self, done: Option<Loaded>) {
        if matches!(self.storage.cache().outbox, OutboxCache::Loaded(_)) {
            if let Some(done) = done {
                done();
            }
            return;
        }
        self.storage.send(Cmd::LoadOutbox { done });
    }

    pub fn read(&self, server: &str, adopt: Vec<String>, done: OutboxRead) {
        self.storage.send(Cmd::Outbox { op: OutboxOp::Read { server: server.to_owned(), adopt, done }, done: None });
    }

    pub fn put(&self, build: OutboxBuild, done: Option<Done>) {
        self.storage.send(Cmd::Outbox { op: OutboxOp::Put(build), done });
    }

    pub fn update(&self, server: &str, id: &str, update: OutboxUpdate, done: Option<Done>) {
        self.storage.send(Cmd::Outbox { op: OutboxOp::Update { server: server.to_owned(), id: id.to_owned(), update }, done });
    }

    pub fn delete(&self, server: &str, id: &str, done: Option<Done>) {
        self.storage.send(Cmd::Outbox { op: OutboxOp::Delete { server: server.to_owned(), id: id.to_owned() }, done });
    }
}