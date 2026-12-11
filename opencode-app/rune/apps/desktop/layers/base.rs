use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

static FAILED: AtomicUsize = AtomicUsize::new(0);

pub fn on_alloc_failure(hook: fn(usize)) {
    FAILED.store(hook as usize, Ordering::Relaxed);
}

pub struct Guard<A>(pub A);

#[cold]
#[inline(never)]
fn failed(requested: usize) {
    let hook = FAILED.load(Ordering::Relaxed);
    if hook != 0 {
        let hook: fn(usize) = unsafe { std::mem::transmute(hook) };
        hook(requested);
    }
}

unsafe impl<A: GlobalAlloc> GlobalAlloc for Guard<A> {
    #[inline(always)]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { self.0.alloc(layout) };
        if p.is_null() {
            failed(layout.size());
        }
        p
    }

    #[inline(always)]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { self.0.alloc_zeroed(layout) };
        if p.is_null() {
            failed(layout.size());
        }
        p
    }

    #[inline(always)]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { self.0.dealloc(ptr, layout) };
    }

    #[inline(always)]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { self.0.realloc(ptr, layout, new_size) };
        if p.is_null() {
            failed(new_size);
        }
        p
    }
}

#[global_allocator]
static ALLOC: procwatch::alloc::Counting<Guard<mimalloc::MiMalloc>> = procwatch::alloc::Counting::new(Guard(mimalloc::MiMalloc));