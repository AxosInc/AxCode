
#![forbid(unsafe_code)]

pub mod catalog;
pub mod composer_mode;
pub mod detail;
pub mod draft;
pub mod idle;
pub mod machines;
pub mod pairing;
pub mod server_machine;
pub mod server_pool;
pub mod types;
pub mod window;

pub use catalog::Catalog;
pub use draft::{Entry, SavedDraft};
pub use opencode_kit::SessionMode;
pub use server_pool::ServerPool;
pub use types::{
    ContextFile, DockPlacement, NotifyKind, NotifyKinds, SendResult, TabStatus, TabSummary,
    ZOOM_LEVELS, ZOOM_MAX, ZOOM_MIN, step_zoom,
};