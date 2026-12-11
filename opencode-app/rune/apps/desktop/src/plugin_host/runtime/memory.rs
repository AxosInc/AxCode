
use serde_json::{Value, json};

pub fn report() -> String {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let usage = procwatch::usage();
        let heap = procwatch::alloc::heap().map_or(Value::Null, |h| {
            let tags: serde_json::Map<String, Value> = h.tags.iter().map(|(name, bytes)| ((*name).to_owned(), json!(bytes))).collect();
            json!({ "live": h.live, "peak": h.peak, "allocations": h.allocations, "largest": h.largest, "tags": tags })
        });
        json!({
            "footprint": usage.footprint,
            "footprintPeak": usage.footprint_peak,
            "resident": usage.resident,
            "heap": heap,
        })
        .to_string()
    }
    #[cfg(target_arch = "wasm32")]
    {
        json!({
            "footprint": Value::Null,
            "footprintPeak": Value::Null,
            "resident": Value::Null,
            "heap": Value::Null,
        })
        .to_string()
    }
}

#[cfg(feature = "alloc-sites")]
static VMS: std::sync::Mutex<Vec<(String, usize)>> = std::sync::Mutex::new(Vec::new());

pub fn collect_garbage(app: &crate::App) {
    for p in app.plugins.list.iter() { if let Some(s) = p.script() { s.collect_garbage(); } }
    super::app_half::each(|a| { a.script.collect_garbage(); None::<()> });
}

#[cfg(feature = "alloc-sites")]
pub fn publish_vms(app: &crate::App) {
    let mut vms: Vec<(String, usize)> = app.plugins.list.iter().filter_map(|p| p.script().map(|s| (p.half.id.to_string(), s.memory()))).collect();
    vms.extend(super::app_half::each(|a| Some((format!("{}@app", a.half.id), a.script.memory()))));
    if let Ok(mut v) = VMS.lock() {
        *v = vms;
    }
}

#[cfg(all(feature = "alloc-sites", not(target_arch = "wasm32")))]
pub fn register_reports() {
    opencode_storage::count_sqlite_memory();
    procwatch::alloc::sites::contribute("plugin-vms", || VMS.lock().map(|v| v.iter().map(|(id, bytes)| format!("vm {bytes} {id}\n")).collect()).unwrap_or_default());
    procwatch::alloc::sites::contribute("sqlite", || {
        let (used, high) = opencode_storage::sqlite_memory();
        format!("sqlite {used} {high}\n")
    });
    procwatch::alloc::sites::contribute("mimalloc-pages", mimalloc_pages);
}

#[cfg(all(feature = "alloc-sites", not(target_arch = "wasm32")))]
#[allow(unsafe_code)]
fn mimalloc_pages() -> String {
    #[repr(C)]
    struct Area { blocks: *mut std::ffi::c_void, reserved: usize, committed: usize, used: usize, block_size: usize, full_block_size: usize, reserved1: *mut std::ffi::c_void }
    type Visit = unsafe extern "C" fn(*const std::ffi::c_void, *const Area, *mut std::ffi::c_void, usize, *mut std::ffi::c_void) -> bool;
    unsafe extern "C" {
        fn mi_heap_main() -> *mut std::ffi::c_void;
        fn mi_heap_visit_blocks(heap: *mut std::ffi::c_void, visit_blocks: bool, visitor: Visit, arg: *mut std::ffi::c_void) -> bool;
        fn mi_heap_visit_abandoned_blocks(heap: *mut std::ffi::c_void, visit_blocks: bool, visitor: Visit, arg: *mut std::ffi::c_void) -> bool;
    }
    unsafe extern "C" fn visit(_: *const std::ffi::c_void, area: *const Area, block: *mut std::ffi::c_void, _: usize, arg: *mut std::ffi::c_void) -> bool {
        let (area, by) = unsafe { (&*area, &mut *arg.cast::<std::collections::BTreeMap<usize, [usize; 4]>>()) };
        if block.is_null() {
            let e = by.entry(area.block_size).or_default();
            e[0] += 1;
            e[1] += area.committed;
            e[2] += area.used * area.block_size;
            e[3] += os_committed(area.blocks as usize, area.reserved);
        }
        true
    }
    let mut out = String::new();
    for (name, abandoned) in [("live", false), ("abandoned", true)] {
        let mut by = std::collections::BTreeMap::<usize, [usize; 4]>::new();
        let arg = (&raw mut by).cast();
        unsafe { if abandoned { mi_heap_visit_abandoned_blocks(mi_heap_main(), false, visit, arg); } else { mi_heap_visit_blocks(mi_heap_main(), false, visit, arg); } }
        let mut rows: Vec<_> = by.into_iter().collect();
        rows.sort_by_key(|(_, [_, _, u, os])| std::cmp::Reverse(os.saturating_sub(*u)));
        let total = rows.iter().fold([0usize; 4], |t, (_, r)| [t[0] + r[0], t[1] + r[1], t[2] + r[2], t[3] + r[3]]);
        out.push_str(&format!("{name} total {} {} {} {}\n", total[0], total[1], total[2], total[3]));
        for (size, [pages, committed, used, os]) in rows.iter().take(30) {
            out.push_str(&format!("{name} size {size} {pages} {committed} {used} {os}\n"));
        }
    }
    unsafe extern "C" {
        fn mi_stats_print_out(out: unsafe extern "C" fn(*const std::ffi::c_char, *mut std::ffi::c_void), arg: *mut std::ffi::c_void);
    }
    unsafe extern "C" fn line(msg: *const std::ffi::c_char, arg: *mut std::ffi::c_void) {
        let (msg, out) = unsafe { (std::ffi::CStr::from_ptr(msg), &mut *arg.cast::<String>()) };
        for l in msg.to_string_lossy().lines() { out.push_str("stats "); out.push_str(l); out.push('\n'); }
    }
    unsafe { mi_stats_print_out(line, (&raw mut out).cast()) };
    out.push_str(&arena_slices());
    out
}

#[cfg(all(feature = "alloc-sites", target_os = "windows"))]
#[allow(unsafe_code)]
fn os_committed(start: usize, len: usize) -> usize {
    #[repr(C)]
    struct Info { base: usize, alloc_base: usize, alloc_protect: u32, partition: u16, size: usize, state: u32, protect: u32, kind: u32 }
    unsafe extern "system" {
        fn VirtualQuery(addr: usize, info: *mut Info, len: usize) -> usize;
    }
    let (mut at, end, mut sum) = (start, start + len, 0);
    while at < end {
        let mut info = Info { base: 0, alloc_base: 0, alloc_protect: 0, partition: 0, size: 0, state: 0, protect: 0, kind: 0 };
        if unsafe { VirtualQuery(at, &mut info, std::mem::size_of::<Info>()) } == 0 || info.size == 0 { break; }
        let stop = (info.base + info.size).min(end);
        if info.state == 0x1000 { sum += stop - at; }
        at = stop;
    }
    sum
}

#[cfg(all(feature = "alloc-sites", not(target_os = "windows"), not(target_arch = "wasm32")))]
fn os_committed(_start: usize, _len: usize) -> usize {
    0
}

#[cfg(all(feature = "alloc-sites", not(target_arch = "wasm32")))]
#[allow(unsafe_code)]
fn arena_slices() -> String {
    unsafe extern "C" {
        fn mi_register_output(out: Option<unsafe extern "C" fn(*const std::ffi::c_char, *mut std::ffi::c_void)>, arg: *mut std::ffi::c_void);
        fn mi_arenas_print();
    }
    unsafe extern "C" fn take(msg: *const std::ffi::c_char, arg: *mut std::ffi::c_void) {
        let (msg, out) = unsafe { (std::ffi::CStr::from_ptr(msg), &mut *arg.cast::<String>()) };
        out.push_str(&msg.to_string_lossy());
    }
    let mut raw = String::new();
    unsafe {
        mi_register_output(Some(take), (&raw mut raw).cast());
        mi_arenas_print();
        mi_register_output(None, std::ptr::null_mut());
    }
    let mut plain = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '\x1B' { for c in chars.by_ref() { if c == 'm' { break; } } continue; }
        plain.push(c);
    }
    let mut counts = std::collections::BTreeMap::<char, usize>::new();
    let mut out = String::new();
    for line in plain.lines() {
        let body = line.trim_start();
        if body.split_whitespace().next().is_some_and(|w| w.chars().all(|c| c.is_ascii_digit())) {
            for c in body.chars().skip_while(|c| c.is_ascii_digit() || *c == ' ') {
                if "pfsPFSim~_.".contains(c) { *counts.entry(c).or_default() += 1; }
            }
        }
        out.push_str("arena-map ");
        out.push_str(line);
        out.push('\n');
    }
    let mut head: String = counts.iter().map(|(k, n)| format!("arena-slices {k} {n}\n")).collect();
    head.push_str(&out);
    head
}