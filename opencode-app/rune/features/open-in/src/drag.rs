
use std::cell::RefCell;
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct DragTracker(RefCell<Option<(String, String, Instant)>>);

impl DragTracker {
    pub fn record(&self, physical: &str, rel: &str) {
        *self.0.borrow_mut() = Some((crate::pin_key(physical), rel.to_owned(), Instant::now()));
    }

    pub fn take(&self, path: &Path) -> Option<String> {
        let (dragged, rel, at) = self.0.borrow_mut().take()?;
        if at.elapsed() > Duration::from_secs(30) {
            return None;
        }
        (dragged == crate::pin_key(&path.to_string_lossy())).then_some(rel)
    }
}