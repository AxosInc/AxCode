
use std::collections::BTreeSet;
use std::path::Path;

use rusty_leveldb::{DB, LdbIterator, Options};

use super::ImportFailure;
use super::database::{SnapshotScratch, snapshot_directory};

const MAX_LOCAL_STORAGE_BYTES: u64 = 256 * 1024 * 1024;

pub fn sites_with_local_storage(profile: &Path, scratch: &SnapshotScratch) -> Result<Vec<String>, ImportFailure> {
    let folder = profile.join("Default").join("Local Storage").join("leveldb");
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    snapshot_directory(&folder, scratch, MAX_LOCAL_STORAGE_BYTES, |copy| {
        let options = Options { create_if_missing: false, paranoid_checks: false, ..Options::default() };
        let mut db = DB::open(copy, options).map_err(|_| ImportFailure::Read)?;
        let mut it = db.new_iter().map_err(|_| ImportFailure::Read)?;
        let mut sites = BTreeSet::new();
        while let Some((key, _)) = it.next() {
            if let Some(site) = item_site(&key)
                && !site.starts_with("chrome-extension://")
            {
                sites.insert(site);
            }
        }
        drop(it);
        let _ = db.close();
        Ok(sites.into_iter().collect())
    })
}

fn item_site(key: &[u8]) -> Option<String> {
    let rest = key.strip_prefix(b"_")?;
    let end = rest.iter().position(|b| *b == 0)?;
    Some(String::from_utf8_lossy(&rest[..end]).into_owned())
}