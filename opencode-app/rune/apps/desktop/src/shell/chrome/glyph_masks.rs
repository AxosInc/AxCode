
use opencode_storage::StorageConfig;

const KEY: &str = "rune.text.masks";
const VERSION: i64 = 1;

pub fn early(config: StorageConfig) -> StorageConfig {
    config.early_cache(KEY, VERSION, |bytes| {
        rune::text::mask_cache::offer(&bytes);
        rune::marks::mark("storage.early_cache");
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn start() {
    if !crate::storage::on_disk() {
        return;
    }
    rune::text::mask_cache::save_with(|bytes| crate::storage::with_storage(move |s| s.caches().put(KEY, VERSION, bytes.into())));
}