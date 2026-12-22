
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static FILE: OnceLock<(PathBuf, File)> = OnceLock::new();

pub(crate) fn get(path: &Path) -> io::Result<&'static File> {
    if let Some((_, file)) = FILE.get() {
        return Ok(file);
    }
    let file = std::fs::OpenOptions::new().read(true).write(true).open(path)?;
    FILE.set((path.to_path_buf(), file)).ok();
    FILE.get().map(|(_, f)| f).ok_or_else(|| io::Error::other("the database's descriptor"))
}