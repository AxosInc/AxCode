
#[cfg(target_arch = "wasm32")]
mod browser_history;
#[cfg(target_arch = "wasm32")]
#[allow(deprecated)]
mod web;

#[cfg(target_arch = "wasm32")]
pub use web::start;