#![allow(unsafe_code)]

use std::os::unix::fs::{FileExt, MetadataExt};
use std::time::{Duration, Instant};

const MAGIC: u32 = u32::from_le_bytes(*b"RLP1");
const JOIN: u32 = 2;
const ASK_JOIN: u32 = 16;
const ASK: usize = 128 * 1024;
const SAMPLES: u32 = 16;
const AWAY: Duration = Duration::from_micros(25);
const AWAY_SAMPLES: u32 = 2;
const SETTLED: Duration = Duration::from_millis(750);
const LOOK: Duration = Duration::from_millis(250);
const LOOKS: u32 = 240;
const WORTH_WRITING: u32 = 256;

struct Image {
    base: usize,
    page: usize,
    stamp: u32,
    size: u32,
    pages: u32,
    sections: Runs,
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
    std::thread::Builder::new().name("image-pages".into()).spawn(move || run(mode)).ok();
}

fn run(mode: Mode) {
    let Some(image) = image() else { return };
    let path = crate::dirs::cache().map(|dir| dir.join("launch-pages.bin"));
    let listed = path.as_deref().and_then(|p| std::fs::read(p).ok()).and_then(|bytes| decode(&bytes, &image));
    let wanted = match (&listed, mode) {
        (Some(runs), Mode::Auto | Mode::Listed) => Some(runs.clone()),
        (None, Mode::Listed) => None,
        _ => Some(image.sections.clone()),
    };
    if let Some(runs) = &wanted {
        if mode != Mode::Auto || away(&image, runs) {
            prefetch(&image, runs);
            rune::marks::mark("image.pages.asked");
        } else {
            rune::marks::mark("image.pages.present");
        }
    }

    unsafe { libc::setpriority(libc::PRIO_PROCESS, libc::gettid() as libc::id_t, 10) };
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
    struct Found {
        base: usize,
        loads: Vec<(usize, usize, bool)>,
    }
    unsafe extern "C" fn first(info: *mut libc::dl_phdr_info, _size: libc::size_t, data: *mut libc::c_void) -> libc::c_int {
        unsafe {
            let (info, found) = (&*info, &mut *data.cast::<Found>());
            found.base = info.dlpi_addr as usize;
            if !info.dlpi_phdr.is_null() {
                found.loads = std::slice::from_raw_parts(info.dlpi_phdr, info.dlpi_phnum as usize)
                    .iter()
                    .filter(|header| header.p_type == libc::PT_LOAD)
                    .map(|header| (header.p_vaddr as usize, header.p_memsz as usize, header.p_flags & libc::PF_W != 0))
                    .collect();
            }
        }
        1
    }
    let mut found = Found { base: 0, loads: Vec::new() };
    unsafe { libc::dl_iterate_phdr(Some(first), (&raw mut found).cast()) };
    let page = usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).ok().filter(|page| page.is_power_of_two())?;
    let end = found.loads.iter().map(|&(at, len, _)| at + len).max()?;
    let sections = found
        .loads
        .iter()
        .filter(|&&(_, len, written)| !written && len > 0)
        .map(|&(at, len, _)| ((at / page) as u32, (at % page + len).div_ceil(page) as u32))
        .collect();
    let file = std::fs::metadata("/proc/self/exe").ok()?;
    Some(Image {
        base: found.base,
        page,
        stamp: (file.mtime() as u32) ^ (file.mtime_nsec() as u32).rotate_left(16),
        size: file.len() as u32,
        pages: u32::try_from(end.div_ceil(page)).ok()?,
        sections,
    })
}

fn away(image: &Image, runs: &[(u32, u32)]) -> bool {
    let total: u64 = runs.iter().map(|&(_, pages)| u64::from(pages)).sum();
    let mut slow = 0;
    for i in 0..u64::from(SAMPLES) {
        let mut nth = total * (2 * i + 1) / (2 * u64::from(SAMPLES));
        let Some(page) = runs.iter().find_map(|&(first, pages)| {
            if nth < u64::from(pages) {
                return Some(first + nth as u32);
            }
            nth -= u64::from(pages);
            None
        }) else {
            continue;
        };
        if !readable(image, page) {
            continue;
        }
        let started = Instant::now();
        std::hint::black_box(unsafe { std::ptr::read_volatile((image.base + page as usize * image.page) as *const u8) });
        if started.elapsed() >= AWAY {
            slow += 1;
        }
    }
    slow >= AWAY_SAMPLES
}

fn readable(image: &Image, page: u32) -> bool {
    image.sections.iter().any(|&(first, pages)| page >= first && page - first < pages)
}

fn within(image: &Image, runs: &[(u32, u32)], gap: u32) -> Runs {
    join(runs.to_vec(), gap)
        .into_iter()
        .flat_map(|(first, pages)| {
            image.sections.iter().filter_map(move |&(section, len)| {
                let (from, to) = (first.max(section), (first + pages).min(section + len));
                (from < to).then(|| (from, to - from))
            })
        })
        .collect()
}

fn prefetch(image: &Image, runs: &[(u32, u32)]) {
    for (first, pages) in within(image, runs, ASK_JOIN) {
        let (mut at, end) = (image.base + first as usize * image.page, image.base + (first + pages) as usize * image.page);
        while at < end {
            let len = ASK.min(end - at);
            unsafe { libc::madvise(at as *mut libc::c_void, len, libc::MADV_WILLNEED) };
            at += len;
        }
    }
}

fn held(image: &Image) -> Runs {
    let mut runs = Runs::new();
    let Ok(pagemap) = std::fs::File::open("/proc/self/pagemap") else { return runs };
    for &(first, pages) in &image.sections {
        let mut entries = vec![0u8; pages as usize * 8];
        let at = ((image.base / image.page) as u64 + u64::from(first)) * 8;
        if pagemap.read_exact_at(&mut entries, at).is_err() {
            continue;
        }
        for (i, entry) in entries.chunks_exact(8).enumerate() {
            if entry[7] & 0x80 == 0 {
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
    (0..count)
        .map(|i| Some((word(4 + i * 2)?, word(5 + i * 2)?)))
        .map(|run| run.filter(|&(first, len)| len > 0 && first.checked_add(len).is_some_and(|end| end <= image.pages)))
        .collect()
}