
fn main() {
    #[cfg(windows)]
    std::process::exit(thin::run());
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod thin {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt as _;
    use std::path::{Path, PathBuf};

    const LIBRARY: &str = "opencode-desktop.dll";
    const ENTRY: &[u8] = b"opencode_desktop_run\0";
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const MB_ICONERROR: u32 = 0x10;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        fn GetStdHandle(which: u32) -> *mut c_void;
    }

    fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
        text.encode_wide().chain([0]).collect()
    }

    fn load(path: &Path) -> Option<*mut c_void> {
        let module = unsafe { LoadLibraryW(wide(path.as_os_str()).as_ptr()) };
        (!module.is_null()).then_some(module)
    }

    pub fn run() -> i32 {
        let Ok(exe) = std::env::current_exe() else { return fail("Windows did not say where this program is.") };
        let library = exe.with_extension("dll");
        let module = load(&library).or_else(|| {
            link_staged(&library)?;
            load(&library)
        });
        let Some(module) = module else {
            return fail(&format!("{} is missing or could not be loaded ({}). Install the app again.", library.display(), std::io::Error::last_os_error()));
        };
        let entry = unsafe { GetProcAddress(module, ENTRY.as_ptr()) };
        if entry.is_null() {
            return fail(&format!("{} is not this app's library. Install the app again.", library.display()));
        }
        let entry: extern "C" fn() -> i32 = unsafe { std::mem::transmute(entry) };
        entry()
    }

    fn link_staged(library: &Path) -> Option<()> {
        let mut args = std::env::args_os().skip(1);
        if args.next()? != "--apply-update" {
            return None;
        }
        let mut own = args.take_while(|a| a != "--");
        own.find(|a| a == "--staged")?;
        let staged = PathBuf::from(own.next()?).join(LIBRARY);
        std::fs::remove_file(library).ok();
        std::fs::hard_link(&staged, library).or_else(|_| std::fs::copy(&staged, library).map(drop)).ok()
    }

    fn fail(message: &str) -> i32 {
        let stream = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
        if !stream.is_null() && stream as isize != -1 {
            eprintln!("opencode-desktop: {message}");
            return 1;
        }
        unsafe {
            let user32 = LoadLibraryW(wide("user32.dll".as_ref()).as_ptr());
            let show = if user32.is_null() { std::ptr::null_mut() } else { GetProcAddress(user32, c"MessageBoxW".as_ptr().cast()) };
            if !show.is_null() {
                let show: extern "system" fn(*mut c_void, *const u16, *const u16, u32) -> i32 = std::mem::transmute(show);
                show(std::ptr::null_mut(), wide(message.as_ref()).as_ptr(), wide("OpenCode".as_ref()).as_ptr(), MB_ICONERROR);
            }
        }
        1
    }
}