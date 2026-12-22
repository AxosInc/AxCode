
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek as _, SeekFrom};
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

use super::snapshot::{MAX_SEED_DB_BYTES, MAX_SEED_WAL_BYTES, read_stamp};

const ATTEMPTS: u32 = 3;
const WAL_HEADER: usize = 32;
const FRAME_HEADER: usize = 24;

fn be(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn page_size_ok(size: usize) -> bool {
    size.is_power_of_two() && (512..=65536).contains(&size)
}

fn checksum(big: bool, bytes: &[u8], mut sum: (u32, u32)) -> (u32, u32) {
    let word = |b: &[u8]| {
        let b = [b[0], b[1], b[2], b[3]];
        if big { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) }
    };
    for pair in bytes.chunks_exact(8) {
        sum.0 = sum.0.wrapping_add(word(&pair[..4])).wrapping_add(sum.1);
        sum.1 = sum.1.wrapping_add(word(&pair[4..])).wrapping_add(sum.0);
    }
    sum
}

struct Wal {
    bytes: Vec<u8>,
    page_size: usize,
    at: HashMap<u32, usize>,
    pages: u32,
}

fn committed(bytes: Vec<u8>) -> Option<Wal> {
    if bytes.len() < WAL_HEADER {
        return None;
    }
    let magic = be(&bytes, 0);
    let page_size = be(&bytes, 8) as usize;
    if magic & !1 != 0x377f_0682 || be(&bytes, 4) != 3_007_000 || !page_size_ok(page_size) {
        return None;
    }
    let big = magic & 1 == 1;
    let mut sum = checksum(big, &bytes[..24], (0, 0));
    if sum != (be(&bytes, 24), be(&bytes, 28)) {
        return None;
    }
    let (mut at, mut pending, mut pages) = (HashMap::new(), Vec::new(), 0u32);
    let mut frame = WAL_HEADER;
    while frame + FRAME_HEADER + page_size <= bytes.len() {
        let data = frame + FRAME_HEADER;
        let page = be(&bytes, frame);
        if page == 0 || bytes[frame + 8..frame + 16] != bytes[16..24] {
            break;
        }
        sum = checksum(big, &bytes[data..data + page_size], checksum(big, &bytes[frame..frame + 8], sum));
        if sum != (be(&bytes, frame + 16), be(&bytes, frame + 20)) {
            break;
        }
        pending.push((page, data));
        let size = be(&bytes, frame + 4);
        if size != 0 {
            at.extend(pending.drain(..));
            pages = size;
        }
        frame = data + page_size;
    }
    (pages != 0).then_some(Wal { bytes, page_size, at, pages })
}

struct Image {
    db: File,
    db_len: u64,
    wal: Option<Wal>,
    in_wal: Vec<u32>,
    page_size: u64,
    len: u64,
    pos: u64,
}

impl Read for Image {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let page = u32::try_from(self.pos / self.page_size + 1).map_err(io::Error::other)?;
        let within = (self.pos % self.page_size) as usize;
        let framed = self.wal.as_ref().and_then(|w| Some((w, *w.at.get(&page)?)));
        let n = if let Some((wal, at)) = framed {
            let n = buf.len().min(self.page_size as usize - within);
            buf[..n].copy_from_slice(&wal.bytes[at + within..at + within + n]);
            n
        } else {
            let next = self.in_wal.partition_point(|&p| p < page);
            let end = self.in_wal.get(next).map_or(self.len, |&p| (u64::from(p) - 1) * self.page_size).min(self.len);
            let n = buf.len().min(usize::try_from(end - self.pos).unwrap_or(usize::MAX));
            if self.pos >= self.db_len {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "a page is in neither the database nor its WAL"));
            }
            let n = n.min(usize::try_from(self.db_len - self.pos).unwrap_or(usize::MAX));
            self.db.seek(SeekFrom::Start(self.pos))?;
            self.db.read(&mut buf[..n])?
        };
        for byte in 18..20u64 {
            if (self.pos..self.pos + n as u64).contains(&byte) {
                buf[(byte - self.pos) as usize] = 1;
            }
        }
        self.pos += n as u64;
        Ok(n)
    }
}

fn attempt(db: &Path, wal_file: &Path) -> Result<Connection, String> {
    let before = read_stamp(db, wal_file)?;
    if before.db_len > MAX_SEED_DB_BYTES || before.wal_len > MAX_SEED_WAL_BYTES {
        return Err(format!("{}: over the size cap ({} B, WAL {} B)", db.display(), before.db_len, before.wal_len));
    }
    if fs::symlink_metadata(format!("{}-journal", db.display())).is_ok_and(|m| m.len() > 0) {
        return Err(format!("{}: a rollback journal is beside it", db.display()));
    }
    let wal = match before.wal_len {
        0 => None,
        len => {
            let mut bytes = Vec::with_capacity(len as usize);
            File::open(wal_file).and_then(|f| f.take(len).read_to_end(&mut bytes)).map_err(|e| format!("read {}: {e}", wal_file.display()))?;
            committed(bytes)
        }
    };
    let mut file = File::open(db).map_err(|e| format!("open {}: {e}", db.display()))?;
    let page_size = match &wal {
        Some(wal) => wal.page_size,
        None => {
            let mut header = [0u8; 100];
            file.read_exact(&mut header).map_err(|e| format!("read header {}: {e}", db.display()))?;
            if &header[..16] != b"SQLite format 3\0" {
                return Err(format!("{}: not a database", db.display()));
            }
            match u16::from_be_bytes([header[16], header[17]]) {
                1 => 65536,
                size => usize::from(size),
            }
        }
    };
    if !page_size_ok(page_size) {
        return Err(format!("{}: page size {page_size}", db.display()));
    }
    let page_size = page_size as u64;
    let pages = wal.as_ref().map_or(before.db_len / page_size, |w| u64::from(w.pages));
    let len = pages * page_size;
    if len == 0 || len > MAX_SEED_DB_BYTES {
        return Err(format!("{}: {pages} pages of {page_size} B", db.display()));
    }
    let mut in_wal: Vec<u32> = wal.as_ref().map(|w| w.at.keys().copied().collect()).unwrap_or_default();
    in_wal.sort_unstable();
    let image = Image { db: file, db_len: before.db_len, wal, in_wal, page_size, len, pos: 0 };

    let mut conn = Connection::open_in_memory_with_flags(OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|e| format!("open in memory: {e}"))?;
    conn.deserialize_read_exact("main", image, len as usize, true).map_err(|e| format!("read {}: {e}", db.display()))?;
    if read_stamp(db, wal_file)? != before {
        return Err(format!("{}: written while it was read", db.display()));
    }
    match conn.query_row("PRAGMA integrity_check(1)", [], |r| r.get::<_, String>(0)) {
        Ok(s) if s.eq_ignore_ascii_case("ok") => Ok(conn),
        Ok(other) => Err(format!("integrity_check failed: {other}")),
        Err(e) => Err(format!("integrity_check error: {e}")),
    }
}

fn wal_path(db: &Path) -> String {
    format!("{}-wal", db.display())
}

pub(super) fn open(official_dir: &Path) -> Result<Connection, String> {
    let db = official_dir.join("drafts.sqlite");
    let wal = wal_path(&db);
    let mut last = String::new();
    for attempt_no in 0..ATTEMPTS {
        if attempt_no > 0 {
            std::thread::sleep(Duration::from_millis(10u64 << attempt_no));
        }
        match attempt(&db, wal.as_ref()) {
            Ok(conn) => return Ok(conn),
            Err(why) => last = why,
        }
    }
    Err(last)
}