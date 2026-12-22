
use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::{Read as _, Write as _};
use std::path::Path;

use flate2::read::DeflateDecoder;
use icu_normalizer::DecomposingNormalizer;

pub const MAX_ENTRIES: usize = 10_000;
pub const MAX_ENTRY_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_PATH_BYTES: usize = 1024;
pub const MAX_SEGMENT_BYTES: usize = 255;
pub const MAX_DEPTH: usize = 64;
pub const MAX_SEEN_DIRS: usize = 65_536;

const CRITICAL_FLAG_MASK: u16 = (1 << 0) | (1 << 3) | (1 << 6) | (1 << 11);

#[derive(Clone, Debug)]
pub struct ZipEntry {
    pub segments: Vec<String>,
    pub directory: bool,
    pub method: u16,
    pub crc32: u32,
    pub data_start: usize,
    pub compressed: usize,
    pub size: u64,
}

pub fn entry_path(name: &str) -> Option<Vec<String>> {
    let body = name.strip_suffix('/').unwrap_or(name);
    if body.len() > MAX_PATH_BYTES
        || body.starts_with('/')
        || body
            .chars()
            .any(|c| c.is_control() || matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
    {
        return None;
    }
    let mut segments = Vec::new();
    for seg in body.split('/') {
        if seg == "." {
            continue;
        }
        if seg.is_empty()
            || seg.len() > MAX_SEGMENT_BYTES
            || seg == ".."
            || seg.ends_with('.')
            || seg.ends_with(' ')
        {
            return None;
        }
        let stem = seg.split('.').next().unwrap_or(seg);
        if browser_policy::is_windows_device_name(stem) {
            return None;
        }
        segments.push(seg.to_owned());
        if segments.len() > MAX_DEPTH {
            return None;
        }
    }
    Some(segments)
}

fn valid_zip64_trailer(
    zip: &[u8],
    cd_start: usize,
    cd_size: u32,
    count: usize,
    cd_end: usize,
    eocd: usize,
) -> bool {
    if cd_end == eocd {
        return true;
    }
    let Some(loc_off) = eocd.checked_sub(20) else {
        return false;
    };
    if loc_off < cd_end || read_u32_le(zip, loc_off) != Some(0x0706_4b50) {
        return false;
    }
    let Some(z64_disk) = read_u32_le(zip, loc_off + 4) else { return false };
    let Some(z64_off) = read_u64_le(zip, loc_off + 8) else { return false };
    let Some(total_disks) = read_u32_le(zip, loc_off + 16) else { return false };
    if z64_disk != 0 || total_disks != 1 || z64_off != cd_end as u64 {
        return false;
    }
    if read_u32_le(zip, cd_end) != Some(0x0606_4b50) {
        return false;
    }
    let Some(rec_len_tail) = read_u64_le(zip, cd_end + 4) else { return false };
    let Some(rec_end) = (cd_end as u64).checked_add(12).and_then(|v| v.checked_add(rec_len_tail)) else {
        return false;
    };
    if rec_len_tail < 44 || rec_end != loc_off as u64 {
        return false;
    }
    let Some(z64_disk_num) = read_u32_le(zip, cd_end + 16) else { return false };
    let Some(z64_cd_disk) = read_u32_le(zip, cd_end + 20) else { return false };
    let Some(z64_disk_entries) = read_u64_le(zip, cd_end + 24) else { return false };
    let Some(z64_total_entries) = read_u64_le(zip, cd_end + 32) else { return false };
    let Some(z64_cd_size) = read_u64_le(zip, cd_end + 40) else { return false };
    let Some(z64_cd_offset) = read_u64_le(zip, cd_end + 48) else { return false };
    z64_disk_num == 0
        && z64_cd_disk == 0
        && z64_disk_entries == count as u64
        && z64_total_entries == count as u64
        && z64_cd_size == u64::from(cd_size)
        && z64_cd_offset == cd_start as u64
}

fn parse_windows_83_alias(name: &str) -> Option<(String, u32, String)> {
    let (stem, ext) = match name.split_once('.') {
        Some((s, e)) => (s, e),
        None => (name, ""),
    };
    if stem.len() > 8 || ext.len() > 3 || ext.contains('.') {
        return None;
    }
    let (prefix, digits) = stem.rsplit_once('~')?;
    if prefix.is_empty() || digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let num = digits.parse::<u32>().ok()?;
    if num == 0 {
        return None;
    }
    Some((prefix.to_ascii_uppercase(), num, ext.to_ascii_uppercase()))
}

fn windows_83_long_basis(name: &str) -> Option<(String, String)> {
    let valid_83_char = |b: u8| {
        b.is_ascii_alphanumeric()
            || matches!(b, b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'(' | b')' | b'-' | b'@' | b'^' | b'_' | b'`' | b'{' | b'}' | b'~')
    };
    let already_83 = match name.split_once('.') {
        Some((s, e)) => {
            !s.is_empty()
                && s.len() <= 8
                && !e.is_empty()
                && e.len() <= 3
                && !e.contains('.')
                && s.bytes().all(valid_83_char)
                && e.bytes().all(valid_83_char)
        }
        None => !name.is_empty() && name.len() <= 8 && name.bytes().all(valid_83_char),
    };
    if already_83 {
        return None;
    }
    let (raw_stem, raw_ext) = match name.rsplit_once('.') {
        Some((s, e)) => (s, e),
        None => (name, ""),
    };
    let clean_stem: String = raw_stem
        .bytes()
        .filter(|&b| valid_83_char(b) && b != b'.' && b != b' ')
        .map(|b| (b as char).to_ascii_uppercase())
        .collect();
    let clean_ext: String = raw_ext
        .bytes()
        .filter(|&b| valid_83_char(b) && b != b'.' && b != b' ')
        .take(3)
        .map(|b| (b as char).to_ascii_uppercase())
        .collect();
    Some((clean_stem, clean_ext))
}

fn has_windows_83_collision(entries: &[String]) -> bool {
    let mut long_bases: Vec<(String, String)> = Vec::new();
    let mut aliases: Vec<(String, u32, String)> = Vec::new();
    for name in entries {
        if let Some(alias) = parse_windows_83_alias(name) {
            aliases.push(alias);
        } else if let Some(basis) = windows_83_long_basis(name) {
            long_bases.push(basis);
        }
    }
    if aliases.is_empty() || long_bases.is_empty() {
        return false;
    }
    for (prefix, num, ext) in &aliases {
        for (long_stem, long_ext) in &long_bases {
            if long_ext != ext {
                continue;
            }
            if *num <= 4 {
                let expected_len = long_stem.len().min(6);
                if prefix.as_str() == &long_stem[..expected_len] {
                    return true;
                }
            } else {
                let min_prefix = long_stem.len().min(2);
                if min_prefix > 0 && prefix.starts_with(&long_stem[..min_prefix]) {
                    return true;
                }
            }
        }
    }
    false
}

fn read_u64_le(data: &[u8], off: usize) -> Option<u64> {
    let end = off.checked_add(8)?;
    let b = data.get(off..end)?;
    Some(u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
}

pub fn read_zip(zip: &[u8]) -> Option<Vec<ZipEntry>> {
    let eocd = find_eocd(zip)?;
    if eocd.checked_add(22)? > zip.len() {
        return None;
    }
    let comment_len = read_u16_le(zip, eocd + 20)? as usize;
    if eocd.checked_add(22)?.checked_add(comment_len)? != zip.len() {
        return None;
    }
    let disk_num = read_u16_le(zip, eocd + 4)?;
    let cd_disk = read_u16_le(zip, eocd + 6)?;
    let disk_entries = read_u16_le(zip, eocd + 8)?;
    let total_entries = read_u16_le(zip, eocd + 10)?;
    let cd_size = read_u32_le(zip, eocd + 12)?;
    let cd_offset = read_u32_le(zip, eocd + 16)?;
    if disk_num != 0
        || cd_disk != 0
        || disk_entries != total_entries
        || total_entries == u16::MAX
        || cd_size == u32::MAX
        || cd_offset == u32::MAX
    {
        return None;
    }
    let count = total_entries as usize;
    if count > MAX_ENTRIES {
        return None;
    }
    let cd_start = cd_offset as usize;
    let cd_end = cd_start.checked_add(cd_size as usize)?;
    if !valid_zip64_trailer(zip, cd_start, cd_size, count, cd_end, eocd) {
        return None;
    }

    let nfd = DecomposingNormalizer::new_nfd();
    let mut list = Vec::with_capacity(count);
    let mut offset = cd_start;
    let mut total_uncompressed: u64 = 0;
    let mut seen_kind: HashMap<String, bool> = HashMap::with_capacity(count);
    let mut seen_dirs: HashSet<String> = HashSet::new();
    let mut dir_children: HashMap<String, Vec<String>> = HashMap::new();

    for _ in 0..count {
        let (entry, next) = parse_cd_entry(zip, offset, cd_start)?;
        if next > cd_end {
            return None;
        }
        total_uncompressed = total_uncompressed.checked_add(entry.size)?;
        if total_uncompressed > MAX_TOTAL_BYTES {
            return None;
        }
        if !entry.segments.is_empty() {
            let norm_segs: Vec<String> = entry
                .segments
                .iter()
                .map(|s| nfd.normalize(&s.to_lowercase()).into_owned())
                .collect();
            let key = norm_segs.join("/");
            if let Some(&prev_is_dir) = seen_kind.get(&key) {
                if !entry.directory || !prev_is_dir {
                    return None;
                }
            } else {
                seen_kind.insert(key.clone(), entry.directory);
                let parent_key = if norm_segs.len() > 1 {
                    norm_segs[..norm_segs.len() - 1].join("/")
                } else {
                    String::new()
                };
                if let Some(leaf) = entry.segments.last() {
                    dir_children.entry(parent_key).or_default().push(leaf.clone());
                }
            }
            let mut prefix = String::with_capacity(key.len());
            for ancestor in &norm_segs[..norm_segs.len().saturating_sub(1)] {
                if !prefix.is_empty() {
                    prefix.push('/');
                }
                prefix.push_str(ancestor);
                if seen_kind.get(&prefix) == Some(&false) {
                    return None;
                }
                if !seen_dirs.contains(&prefix) {
                    if seen_dirs.len() >= MAX_SEEN_DIRS {
                        return None;
                    }
                    seen_dirs.insert(prefix.clone());
                }
            }
            if !entry.directory && seen_dirs.contains(&key) {
                return None;
            }
        }
        list.push(entry);
        offset = next;
    }
    if offset != cd_end {
        return None;
    }
    if dir_children.values().any(|names| has_windows_83_collision(names)) {
        return None;
    }
    Some(list)
}

pub fn unpack_zip(zip: &[u8], dest_dir: &Path) -> Result<(), String> {
    let entries = read_zip(zip).ok_or_else(|| "The extension package is damaged or unsafe.".to_owned())?;
    std::fs::create_dir_all(dest_dir).map_err(|e| format!("Could not create staging folder: {e}"))?;
    let root_meta = std::fs::symlink_metadata(dest_dir)
        .map_err(|e| format!("Could not verify staging folder: {e}"))?;
    if !root_meta.is_dir() || crate::integrity::is_reparse_or_symlink(&root_meta) {
        return Err("Staging folder is not a regular directory.".into());
    }

    let mut created_files: Vec<std::path::PathBuf> = Vec::new();
    let mut created_dirs: Vec<std::path::PathBuf> = Vec::new();

    let result = (|| -> Result<(), String> {
        for entry in entries {
            if entry.segments.is_empty() {
                continue;
            }
            let mut target = dest_dir.to_path_buf();
            for seg in &entry.segments {
                target.push(seg);
            }
            if entry.directory {
                create_dir_no_symlink(dest_dir, &entry.segments, &mut created_dirs)?;
                continue;
            }
            if entry.segments.len() > 1 {
                create_dir_no_symlink(
                    dest_dir,
                    &entry.segments[..entry.segments.len() - 1],
                    &mut created_dirs,
                )?;
            }
            let body = &zip[entry.data_start..entry.data_start + entry.compressed];
            let out: Vec<u8> = if entry.method == 0 {
                body.to_vec()
            } else {
                let mut decoded = Vec::with_capacity((entry.size as usize).min(1024 * 1024));
                DeflateDecoder::new(body)
                    .take(entry.size + 1)
                    .read_to_end(&mut decoded)
                    .map_err(|_| "The extension package is damaged.".to_owned())?;
                decoded
            };
            if out.len() as u64 != entry.size {
                return Err("The extension package size did not match its header.".into());
            }
            if crc32fast::hash(&out) != entry.crc32 {
                return Err("The extension package failed CRC-32 verification.".into());
            }
            let mut file = open_new_no_follow(&target)
                .map_err(|e| format!("Could not create extension file cleanly: {e}"))?;
            created_files.push(target);
            file.write_all(&out)
                .map_err(|e| format!("Could not write extension file: {e}"))?;
        }
        Ok(())
    })();

    if result.is_err() {
        for f in created_files.into_iter().rev() {
            std::fs::remove_file(f).ok();
        }
        for d in created_dirs.into_iter().rev() {
            std::fs::remove_dir(d).ok();
        }
    }
    result
}

fn open_new_no_follow(path: &Path) -> std::io::Result<std::fs::File> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.custom_flags(libc::O_NOFOLLOW);
    }
    opts.open(path)
}

fn create_dir_no_symlink(
    root: &Path,
    segments: &[String],
    created_dirs: &mut Vec<std::path::PathBuf>,
) -> Result<(), String> {
    let mut cur = root.to_path_buf();
    for seg in segments {
        cur.push(seg);
        match std::fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if !meta.is_dir() || crate::integrity::is_reparse_or_symlink(&meta) {
                    return Err("Refusing to traverse non-directory or symlink while unpacking.".into());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir(&cur).map_err(|e| format!("Could not create directory: {e}"))?;
                created_dirs.push(cur.clone());
            }
            Err(e) => return Err(format!("Could not inspect directory while unpacking: {e}")),
        }
    }
    Ok(())
}

fn find_eocd(data: &[u8]) -> Option<usize> {
    if data.len() < 22 {
        return None;
    }
    let min_pos = data.len().saturating_sub(22 + 65_535);
    let mut pos = data.len() - 22;
    loop {
        if &data[pos..pos + 4] == b"PK\x05\x06" {
            let comment = read_u16_le(data, pos + 20)? as usize;
            if pos.checked_add(22)?.checked_add(comment)? == data.len() {
                return Some(pos);
            }
        }
        if pos == min_pos {
            return None;
        }
        pos -= 1;
    }
}

fn parse_cd_entry(data: &[u8], at: usize, cd_start: usize) -> Option<(ZipEntry, usize)> {
    if at.checked_add(46)? > data.len() || read_u32_le(data, at)? != 0x0201_4b50 {
        return None;
    }
    let version_made_by = read_u16_le(data, at + 4)?;
    let flags = read_u16_le(data, at + 8)?;
    let method = read_u16_le(data, at + 10)?;
    let crc32 = read_u32_le(data, at + 16)?;
    let compressed_u32 = read_u32_le(data, at + 20)?;
    let size_u32 = read_u32_le(data, at + 24)?;
    let name_len = read_u16_le(data, at + 28)? as usize;
    let extra_len = read_u16_le(data, at + 30)? as usize;
    let comment_len = read_u16_le(data, at + 32)? as usize;
    let disk_start = read_u16_le(data, at + 34)?;
    let ext_attr = read_u32_le(data, at + 38)?;
    let local_u32 = read_u32_le(data, at + 42)?;

    if disk_start != 0 || compressed_u32 == u32::MAX || size_u32 == u32::MAX || local_u32 == u32::MAX {
        return None;
    }
    let next = at
        .checked_add(46)?
        .checked_add(name_len)?
        .checked_add(extra_len)?
        .checked_add(comment_len)?;
    if next > data.len() {
        return None;
    }
    let name_bytes = &data[at + 46..at + 46 + name_len];
    let name = std::str::from_utf8(name_bytes).ok()?;
    let segments = entry_path(name)?;
    let directory = name.ends_with('/');

    if (flags & ((1 << 0) | (1 << 6))) != 0 {
        return None;
    }
    let host_os = version_made_by >> 8;
    if host_os == 3 || host_os == 19 {
        let mode = (ext_attr >> 16) & 0o170_000;
        if mode != 0 && mode != 0o100_000 && mode != 0o040_000 {
            return None;
        }
    }
    if matches!(host_os, 0 | 10 | 11 | 14) && (ext_attr & 0x0400) != 0 {
        return None;
    }
    if !directory && segments.is_empty() {
        return None;
    }
    if method != 0 && method != 8 {
        return None;
    }
    let size = u64::from(size_u32);
    let compressed = compressed_u32 as usize;
    if directory {
        if size != 0 || crc32 != 0 {
            return None;
        }
        if method == 0 && compressed != 0 {
            return None;
        }
        if method == 8 && compressed > 16 {
            return None;
        }
    } else if size > MAX_ENTRY_BYTES || (method == 0 && compressed_u32 != size_u32) {
        return None;
    }

    let local = local_u32 as usize;
    if local.checked_add(30)? > cd_start || read_u32_le(data, local)? != 0x0403_4b50 {
        return None;
    }
    let local_flags = read_u16_le(data, local + 6)?;
    let local_method = read_u16_le(data, local + 8)?;
    let local_crc32 = read_u32_le(data, local + 14)?;
    let local_comp = read_u32_le(data, local + 18)?;
    let local_size = read_u32_le(data, local + 22)?;
    if (local_flags & ((1 << 0) | (1 << 6))) != 0
        || (local_flags & CRITICAL_FLAG_MASK) != (flags & CRITICAL_FLAG_MASK)
        || local_method != method
    {
        return None;
    }
    if (flags & (1 << 3)) == 0
        && (local_crc32 != crc32 || local_comp != compressed_u32 || local_size != size_u32)
    {
        return None;
    }

    let local_name_len = read_u16_le(data, local + 26)? as usize;
    let local_extra_len = read_u16_le(data, local + 28)? as usize;
    let local_name_end = local.checked_add(30)?.checked_add(local_name_len)?;
    if local_name_end > cd_start || &data[local + 30..local_name_end] != name_bytes {
        return None;
    }
    let data_start = local_name_end.checked_add(local_extra_len)?;
    let data_end = data_start.checked_add(compressed)?;
    if data_end > cd_start {
        return None;
    }
    if directory && method == 8 && compressed > 0 {
        let mut probe = Vec::new();
        DeflateDecoder::new(&data[data_start..data_end])
            .take(1)
            .read_to_end(&mut probe)
            .ok()?;
        if !probe.is_empty() {
            return None;
        }
    }

    Some((
        ZipEntry { segments, directory, method, crc32, data_start, compressed, size },
        next,
    ))
}

fn read_u16_le(data: &[u8], off: usize) -> Option<u16> {
    let end = off.checked_add(2)?;
    let b = data.get(off..end)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn read_u32_le(data: &[u8], off: usize) -> Option<u32> {
    let end = off.checked_add(4)?;
    let b = data.get(off..end)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}