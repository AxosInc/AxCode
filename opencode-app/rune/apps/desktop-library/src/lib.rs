#![cfg(windows)]

#[global_allocator]
static ALLOC: procwatch::alloc::Counting<opencode_desktop::OomGuard<mimalloc::MiMalloc>> =
    procwatch::alloc::Counting::new(opencode_desktop::OomGuard(mimalloc::MiMalloc));

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn opencode_desktop_run() -> i32 {
    opencode_desktop::run_native();
    0
}