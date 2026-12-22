
use std::path::PathBuf;
use std::sync::OnceLock;

pub fn path(name: &str) -> Option<PathBuf> {
    static RESOURCES: OnceLock<Option<PathBuf>> = OnceLock::new();
    let resources = RESOURCES.get_or_init(|| {
        let exe = std::env::current_exe().ok()?;
        let resources = exe.parent()?.parent()?.join("Resources");
        resources.is_dir().then_some(resources)
    });
    Some(resources.as_ref()?.join(name))
}

#[allow(unsafe_code)]
pub fn map(name: &str) -> Option<&'static [u8]> {
    use std::os::fd::AsRawFd;
    let file = std::fs::File::open(path(name)?).ok()?;
    let len = usize::try_from(file.metadata().ok()?.len()).ok().filter(|len| *len > 0)?;
    let at = unsafe { libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ, libc::MAP_PRIVATE, file.as_raw_fd(), 0) };
    if at == libc::MAP_FAILED {
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts(at.cast::<u8>(), len) })
}