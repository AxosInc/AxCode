
#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const MAX_STASH_ENTRIES: usize = 64;
const MAX_STASH_BYTES: usize = 256 << 20;

static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum LiveVm {
    #[default]
    Unbound,
    Active(u64),
    Closed,
}

#[derive(Default)]
struct Inner {
    live_vm: LiveVm,
    entries: HashMap<u64, (u64, Vec<u8>)>,
    total_bytes: usize,
}

#[derive(Clone, Default)]
pub struct ByteStash {
    inner: Arc<Mutex<Inner>>,
}

impl ByteStash {
    pub fn insert(&self, vm: u64, bytes: Vec<u8>) -> Option<u64> {
        let len = bytes.len();
        let mut inner = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match inner.live_vm {
            LiveVm::Closed => return None,
            LiveVm::Active(live) if live != vm => return None,
            LiveVm::Unbound => inner.live_vm = LiveVm::Active(vm),
            LiveVm::Active(_) => {}
        }
        if inner.entries.len() >= MAX_STASH_ENTRIES || inner.total_bytes.saturating_add(len) > MAX_STASH_BYTES {
            return None;
        }
        let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        inner.total_bytes = inner.total_bytes.saturating_add(len);
        inner.entries.insert(token, (vm, bytes));
        Some(token)
    }

    pub fn take(&self, token: u64) -> Option<Vec<u8>> {
        let mut inner = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let (_, bytes) = inner.entries.remove(&token)?;
        inner.total_bytes = inner.total_bytes.saturating_sub(bytes.len());
        Some(bytes)
    }

    pub fn reap(&self, keep_vm: Option<u64>) {
        let mut inner = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        inner.live_vm = match keep_vm {
            Some(vm) => LiveVm::Active(vm),
            None => LiveVm::Closed,
        };
        inner.entries.retain(|_, (vm, _)| Some(*vm) == keep_vm);
        inner.total_bytes = inner.entries.values().map(|(_, b)| b.len()).sum();
    }
}