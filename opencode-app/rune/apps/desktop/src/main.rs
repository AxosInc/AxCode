
#[cfg(all(not(target_arch = "wasm32"), not(code_layers)))]
#[global_allocator]
static ALLOC: procwatch::alloc::Counting<opencode_desktop::OomGuard<mimalloc::MiMalloc>> =
    procwatch::alloc::Counting::new(opencode_desktop::OomGuard(mimalloc::MiMalloc));

#[cfg(code_layers)]
include!("../layers/gen/all.rs");

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    #[cfg(code_layers)]
    opencode_layer_base::on_alloc_failure(opencode_desktop::alloc_failed);
    opencode_desktop::run_native();
}

#[cfg(target_arch = "wasm32")]
fn main() {}