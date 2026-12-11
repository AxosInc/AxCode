
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use browser_pane::cookies::icons::{AppIcon, application, application_icon};

#[derive(Clone, Default)]
struct Landed(Arc<AtomicBool>);

impl Landed {
    fn tell(&self, waker: &Option<rune::Waker>) {
        self.0.store(true, Ordering::Release);
        if let Some(w) = waker {
            w();
        }
    }

    fn take(&self) -> bool {
        self.0.swap(false, Ordering::AcqRel)
    }
}

pub type Known = Option<Arc<AppIcon>>;

#[derive(Default)]
pub struct AppIcons {
    done: Arc<Mutex<HashMap<String, Known>>>,
    asked: RefCell<HashSet<String>>,
    landed: Landed,
    pub sources: ImportSources,
}

impl AppIcons {
    pub fn get(&self, source_id: &str, waker: Option<rune::Waker>) -> Option<Known> {
        if let Some(known) = self.done.lock().ok().and_then(|d| d.get(source_id).cloned()) {
            return Some(known);
        }
        if !self.asked.borrow_mut().insert(source_id.to_owned()) {
            return None;
        }
        let done = self.done.clone();
        let landed = self.landed.clone();
        let id = source_id.to_owned();
        let spawned = std::thread::Builder::new().name("browser-app-icon".into()).spawn(move || {
            let icon = application(&id).and_then(|path| application_icon(&path)).map(Arc::new);
            if let Ok(mut d) = done.lock() {
                d.insert(id, icon);
            }
            landed.tell(&waker);
        });
        if spawned.is_err()
            && let Ok(mut d) = self.done.lock()
        {
            d.insert(source_id.to_owned(), None);
        }
        None
    }

    pub fn finished(&self) -> usize {
        self.done.lock().map(|d| d.len()).unwrap_or(0)
    }

    pub fn take_landed(&self) -> bool {
        self.landed.take() | self.sources.landed.take()
    }
}

#[derive(Default)]
pub struct ImportSources {
    listed: Arc<Mutex<Option<(rune::time::Instant, Vec<browser_pane::cookies::BrowserSource>)>>>,
    listing: Arc<AtomicBool>,
    generation: Arc<AtomicUsize>,
    landed: Landed,
}

const FRESH: std::time::Duration = std::time::Duration::from_secs(5);

impl ImportSources {
    pub fn get(&self, waker: Option<rune::Waker>) -> Option<Vec<browser_pane::cookies::BrowserSource>> {
        let current = self.listed.lock().ok().and_then(|l| l.clone());
        let stale = current.as_ref().is_none_or(|(at, _)| at.elapsed() >= FRESH);
        if stale && !self.listing.swap(true, Ordering::AcqRel) {
            let listed = self.listed.clone();
            let listing = self.listing.clone();
            let generation = self.generation.clone();
            let landed = self.landed.clone();
            let spawned = std::thread::Builder::new().name("browser-import-sources".into()).spawn(move || {
                let sources = browser_pane::cookies::sources::list_sources();
                if let Ok(mut l) = listed.lock() {
                    *l = Some((rune::time::Instant::now(), sources));
                }
                generation.fetch_add(1, Ordering::AcqRel);
                listing.store(false, Ordering::Release);
                landed.tell(&waker);
            });
            if spawned.is_err() {
                self.listing.store(false, Ordering::Release);
                if let Ok(mut l) = self.listed.lock()
                    && l.is_none()
                {
                    *l = Some((rune::time::Instant::now(), Vec::new()));
                }
            }
        }
        current.map(|(_, s)| s)
    }

    pub fn generation(&self) -> usize {
        self.generation.load(Ordering::Acquire)
    }
}