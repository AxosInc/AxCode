#![allow(unsafe_code)]

use std::time::{Duration, Instant};

use windows_sys::Win32::System::Memory::{PrefetchVirtualMemory, WIN32_MEMORY_RANGE_ENTRY};
use windows_sys::Win32::System::ProcessStatus::{PSAPI_WORKING_SET_EX_INFORMATION, QueryWorkingSetEx};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentThread, GetProcessAffinityMask, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};

const PAGE: usize = 4096;

unsafe extern "C" {
    static __ImageBase: u8;
}

pub(crate) fn base() -> usize {
    &raw const __ImageBase as usize
}
const MAGIC: u32 = u32::from_le_bytes(*b"RLP1");
const JOIN: u32 = 2;
const ASK_JOIN_ONE: u32 = 16;
const ASK_JOIN_MANY: u32 = 6;
const ASK_THREADS: usize = 4;
const SAMPLES: u32 = 16;
const SAMPLES_NO_LIST: u32 = 512;
const AWAY: Duration = Duration::from_micros(25);
const AWAY_SAMPLES: u32 = 2;
const AWAY_SAMPLES_NO_LIST: u32 = 4;
const SETTLED: Duration = Duration::from_millis(750);
const LOOK: Duration = Duration::from_millis(250);
const LOOKS: u32 = 240;
const WORTH_WRITING: u32 = 256;

struct Image {
    base: usize,
    stamp: u32,
    size: u32,
    sections: Vec<(u32, u32)>,
}

type Runs = Vec<(u32, u32)>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Auto,
    All,
    Listed,
}

pub fn ask() {
    let mode = match std::env::var_os("OPENCODE_RUNE_IMAGE_PAGES").as_deref().and_then(|v| v.to_str()) {
        Some("off") => return,
        Some("all") => Mode::All,
        Some("listed") => Mode::Listed,
        _ => Mode::Auto,
    };
    let threads = match std::env::var_os("OPENCODE_RUNE_IMAGE_PAGES_TOUCH").as_deref().and_then(|v| v.to_str()) {
        Some("off") => 0,
        Some("2") => 2,
        _ => 1,
    };
    let ask = match std::env::var_os("OPENCODE_RUNE_IMAGE_PAGES_ASK").as_deref().and_then(|v| v.to_str()) {
        Some("1") => 1,
        _ => (processors() / 2).clamp(1, ASK_THREADS),
    };
    std::thread::Builder::new().name("image-pages".into()).spawn(move || run(mode, threads, ask)).ok();
}

pub fn warm() {
    if std::env::var_os("OPENCODE_RUNE_IMAGE_PAGES").is_some_and(|v| v == "off" || v == "helper-off") {
        return;
    }
    std::thread::Builder::new()
        .name("image-pages".into())
        .spawn(|| {
            if let Some(image) = image() {
                prefetch(&image, &image.sections, 1);
            }
        })
        .ok();
}

fn processors() -> usize {
    let (mut process, mut system) = (0usize, 0usize);
    let known = unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut process, &mut system) } != 0;
    if known && process != 0 {
        return process.count_ones() as usize;
    }
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

fn run(mode: Mode, threads: usize, ask: usize) {
    let Some(image) = image() else { return };
    let path = crate::dirs::cache().map(|dir| dir.join("launch-pages.bin"));
    let listed = path.as_deref().and_then(|p| std::fs::read(p).ok()).and_then(|bytes| decode(&bytes, &image));
    let wanted = match (&listed, mode) {
        (Some(runs), Mode::Auto | Mode::Listed) => Some(runs.clone()),
        (None, Mode::Listed) => None,
        _ => Some(image.sections.clone()),
    };
    if let Some(runs) = &wanted {
        let (samples, slow) = if listed.is_some() { (SAMPLES, AWAY_SAMPLES) } else { (SAMPLES_NO_LIST, AWAY_SAMPLES_NO_LIST) };
        if mode != Mode::Auto || away(&image, runs, samples, slow) {
            prefetch(&image, runs, ask);
            rune::marks::mark("image.pages.asked");
        } else {
            rune::marks::mark("image.pages.present");
        }
    }
    let room = processors() >= 4;
    if let (Some(runs), true) = (&listed, threads > 0 && room && mode != Mode::All) {
        touch(&image, runs, threads);
        rune::marks::mark("image.pages.touched");
    }
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    for _ in 0..LOOKS {
        if rune::marks::marks().iter().any(|(name, _)| *name == "input.ready") {
            break;
        }
        std::thread::sleep(LOOK);
    }
    std::thread::sleep(SETTLED);
    let Some(path) = path else { return };
    let used = held(&image);
    let known = listed.unwrap_or_default();
    let new: u32 = used.iter().map(|&(first, pages)| (first..first + pages).filter(|page| !covers(&known, *page)).count() as u32).sum();
    if new < WORTH_WRITING {
        return;
    }
    let all = join(known.into_iter().chain(used).collect(), JOIN);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).ok();
    }
    let partial = path.with_extension("bin.new");
    if std::fs::write(&partial, encode(&all, &image)).is_ok() {
        std::fs::rename(&partial, &path).ok();
    }
    rune::marks::mark("image.pages.listed");
}

fn image() -> Option<Image> {
    let base = base();
    unsafe {
        let u16_at = |at: usize| std::ptr::read_unaligned((base + at) as *const u16);
        let u32_at = |at: usize| std::ptr::read_unaligned((base + at) as *const u32);
        let pe = u32_at(0x3c) as usize;
        if pe + 24 + 60 > PAGE || u32_at(pe) != u32::from_le_bytes(*b"PE\0\0") {
            return None;
        }
        let (count, optional) = (u16_at(pe + 6) as usize, u16_at(pe + 20) as usize);
        let table = pe + 24 + optional;
        if table + count * 40 > PAGE {
            return None;
        }
        let sections = (0..count)
            .map(|i| table + i * 40)
            .filter(|&at| {
                let name = std::slice::from_raw_parts((base + at) as *const u8, 8);
                name.starts_with(b".text\0") || name.starts_with(b".rdata\0")
            })
            .map(|at| (u32_at(at + 12) / PAGE as u32, u32_at(at + 8).div_ceil(PAGE as u32)))
            .collect();
        Some(Image { base, stamp: u32_at(pe + 8), size: u32_at(pe + 24 + 56), sections })
    }
}

fn away(image: &Image, runs: &[(u32, u32)], samples: u32, enough: u32) -> bool {
    let total: u64 = runs.iter().map(|&(_, pages)| u64::from(pages)).sum();
    let mut slow = 0;
    for i in 0..u64::from(samples) {
        let mut nth = total * (2 * i + 1) / (2 * u64::from(samples));
        let Some(page) = runs.iter().find_map(|&(first, pages)| {
            if nth < u64::from(pages) {
                return Some(u64::from(first) + nth);
            }
            nth -= u64::from(pages);
            None
        }) else {
            continue;
        };
        if (page + 1) * PAGE as u64 > u64::from(image.size) {
            continue;
        }
        let started = Instant::now();
        std::hint::black_box(unsafe { std::ptr::read_volatile((image.base + page as usize * PAGE) as *const u8) });
        if started.elapsed() >= AWAY {
            slow += 1;
            if slow >= enough {
                return true;
            }
        }
    }
    false
}

fn prefetch(image: &Image, runs: &[(u32, u32)], threads: usize) {
    let gap = if threads > 1 { ASK_JOIN_MANY } else { ASK_JOIN_ONE };
    let ranges: Vec<(usize, usize)> = join(runs.to_vec(), gap)
        .into_iter()
        .filter(|&(first, pages)| (first as usize + pages as usize) * PAGE <= image.size as usize)
        .map(|(first, pages)| (image.base + first as usize * PAGE, pages as usize * PAGE))
        .collect();
    if ranges.is_empty() {
        return;
    }
    let ask_for = |part: &[(usize, usize)]| {
        let mut entries: Vec<WIN32_MEMORY_RANGE_ENTRY> = part.iter().map(|&(at, bytes)| WIN32_MEMORY_RANGE_ENTRY { VirtualAddress: at as *mut _, NumberOfBytes: bytes }).collect();
        unsafe { PrefetchVirtualMemory(GetCurrentProcess(), entries.len(), entries.as_mut_ptr(), 0) };
    };
    std::thread::scope(|scope| {
        let mut parts = ranges.chunks(ranges.len().div_ceil(threads.max(1)));
        let first = parts.next();
        for part in parts {
            scope.spawn(move || ask_for(part));
        }
        if let Some(part) = first {
            ask_for(part);
        }
    });
}
fn touch(image: &Image, runs: &[(u32, u32)], threads: usize) {
    let pages: Vec<u32> = runs
        .iter()
        .flat_map(|&(first, pages)| first..first + pages)
        .filter(|&page| image.sections.iter().any(|&(first, pages)| page >= first && page - first < pages))
        .collect();
    let base = image.base;
    let read = move |pages: &[u32]| {
        for &page in pages {
            std::hint::black_box(unsafe { std::ptr::read_volatile((base + page as usize * PAGE) as *const u8) });
        }
    };
    std::thread::scope(|scope| {
        let mut parts = pages.chunks(pages.len().div_ceil(threads).max(1));
        let first = parts.next();
        for part in parts {
            scope.spawn(move || read(part));
        }
        if let Some(part) = first {
            read(part);
        }
    });
}

fn held(image: &Image) -> Runs {
    let mut runs = Runs::new();
    for &(first, pages) in &image.sections {
        let mut info: Vec<PSAPI_WORKING_SET_EX_INFORMATION> = (0..pages as usize)
            .map(|i| PSAPI_WORKING_SET_EX_INFORMATION {
                VirtualAddress: (image.base + (first as usize + i) * PAGE) as *mut _,
                VirtualAttributes: unsafe { std::mem::zeroed() },
            })
            .collect();
        let ok = unsafe { QueryWorkingSetEx(GetCurrentProcess(), info.as_mut_ptr().cast(), (info.len() * std::mem::size_of::<PSAPI_WORKING_SET_EX_INFORMATION>()) as u32) };
        if ok == 0 {
            continue;
        }
        for (i, entry) in info.iter().enumerate() {
            if unsafe { entry.VirtualAttributes.Flags } & 1 == 0 {
                continue;
            }
            let page = first + i as u32;
            match runs.last_mut() {
                Some((start, len)) if *start + *len == page => *len += 1,
                _ => runs.push((page, 1)),
            }
        }
    }
    runs
}

fn covers(runs: &[(u32, u32)], page: u32) -> bool {
    let i = runs.partition_point(|&(first, _)| first <= page);
    i > 0 && page < runs[i - 1].0 + runs[i - 1].1
}

fn join(mut runs: Runs, gap: u32) -> Runs {
    runs.sort_unstable();
    let mut out = Runs::with_capacity(runs.len());
    for (first, pages) in runs {
        match out.last_mut() {
            Some((start, len)) if first <= *start + *len + gap => *len = (*len).max(first + pages - *start),
            _ => out.push((first, pages)),
        }
    }
    out
}

fn encode(runs: &[(u32, u32)], image: &Image) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + runs.len() * 8);
    for word in [MAGIC, image.stamp, image.size, runs.len() as u32] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    for &(first, pages) in runs {
        out.extend_from_slice(&first.to_le_bytes());
        out.extend_from_slice(&pages.to_le_bytes());
    }
    out
}

fn decode(bytes: &[u8], image: &Image) -> Option<Runs> {
    let word = |i: usize| bytes.get(i * 4..i * 4 + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if word(0)? != MAGIC || word(1)? != image.stamp || word(2)? != image.size {
        return None;
    }
    let count = word(3)? as usize;
    if bytes.len() != 16 + count * 8 {
        return None;
    }
    let pages = image.size / PAGE as u32;
    (0..count)
        .map(|i| Some((word(4 + i * 2)?, word(5 + i * 2)?)))
        .map(|run| run.filter(|&(first, len)| len > 0 && first.checked_add(len).is_some_and(|end| end <= pages)))
        .collect()
}