
pub fn reveal(path: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = path;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if rune::is_headless() || path.is_empty() {
            return;
        }
        if let Err(e) = harness_log::reveal(path) {
            crate::tasks::log(format!("reveal {path}: {e}"));
        }
    }
}