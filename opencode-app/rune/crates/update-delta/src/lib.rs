
#![forbid(unsafe_code)]

pub mod apply;
#[cfg(feature = "diff")]
pub mod diff;
pub mod format;

pub use apply::{ApplyStats, apply_patch, inspect_patch};
#[cfg(feature = "diff")]
pub use diff::{DiffOptions, DiffStats, ReheaderStats, create_patch, reheader_patch};
pub use format::{Entry, FORMAT_NAME, MAGIC, PatchManifest};