
use crate::installer::PauseReason;

pub(crate) fn pause_reason(update: bool) -> Option<PauseReason> {
    imp::pause_reason(update)
}

pub(crate) fn set_background_priority(background: bool) {
    imp::set_background_priority(background);
}

pub(crate) fn lift_for_quit() {
    imp::lift_for_quit();
}

pub(crate) fn input_idle() -> Option<std::time::Duration> {
    imp::input_idle()
}

pub(crate) fn idle_priority(command: &mut std::process::Command) {
    imp::idle_priority(command);
}

pub(crate) fn peak_memory(child: &std::process::Child) -> Option<u64> {
    imp::peak_memory(child)
}

pub(crate) fn free_space(dir: &std::path::Path) -> Option<u64> {
    imp::free_space(dir)
}

pub(crate) fn pid_alive(pid: u32) -> bool {
    imp::pid_alive(pid)
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod imp {
    use windows::Networking::Connectivity::{NetworkCostType, NetworkInformation};
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN, THREAD_MODE_BACKGROUND_END,
    };

    use crate::installer::PauseReason;

    pub(super) fn pause_reason(update: bool) -> Option<PauseReason> {
        let mut status = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut status) }.is_ok() {
            if status.SystemStatusFlag == 1 {
                return Some(PauseReason::BatterySaver);
            }
            if update && status.ACLineStatus == 0 {
                return Some(PauseReason::OnBattery);
            }
        }
        metered().then_some(PauseReason::Metered)
    }

    fn metered() -> bool {
        let cost = NetworkInformation::GetInternetConnectionProfile().and_then(|p| p.GetConnectionCost());
        let Ok(cost) = cost else { return false };
        let kind = cost.NetworkCostType().unwrap_or(NetworkCostType::Unknown);
        matches!(kind, NetworkCostType::Fixed | NetworkCostType::Variable)
            || cost.Roaming().unwrap_or(false)
            || cost.OverDataLimit().unwrap_or(false)
            || cost.ApproachingDataLimit().unwrap_or(false)
    }

    pub(super) fn input_idle() -> Option<std::time::Duration> {
        use windows::Win32::System::SystemInformation::GetTickCount;
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
        let mut last = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if !unsafe { GetLastInputInfo(&mut last) }.as_bool() {
            return None;
        }
        let now = unsafe { GetTickCount() };
        Some(std::time::Duration::from_millis(u64::from(now.wrapping_sub(last.dwTime))))
    }

    pub(super) fn idle_priority(command: &mut std::process::Command) {
        use std::os::windows::process::CommandExt;
        use windows::Win32::System::Threading::{CREATE_NO_WINDOW, IDLE_PRIORITY_CLASS};
        command.creation_flags(IDLE_PRIORITY_CLASS.0 | CREATE_NO_WINDOW.0);
    }

    pub(super) fn peak_memory(child: &std::process::Child) -> Option<u64> {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
        let mut counters = PROCESS_MEMORY_COUNTERS::default();
        let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        unsafe { GetProcessMemoryInfo(HANDLE(child.as_raw_handle()), &mut counters, size) }.ok()?;
        Some(counters.PeakWorkingSetSize as u64)
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSetInformationThread(thread: windows::Win32::Foundation::HANDLE, class: u32, information: *const core::ffi::c_void, length: u32) -> i32;
    }
    const IO_PRIORITY: u32 = 22;
    const IO_NORMAL: u32 = 2;

    static LOW: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());

    pub(super) fn set_background_priority(background: bool) {
        let mode = if background { THREAD_MODE_BACKGROUND_BEGIN } else { THREAD_MODE_BACKGROUND_END };
        unsafe { SetThreadPriority(GetCurrentThread(), mode) }.ok();
        let id = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
        let mut low = LOW.lock().unwrap_or_else(|e| e.into_inner());
        low.retain(|&thread| thread != id);
        if background {
            low.push(id);
        }
    }

    pub(super) fn lift_for_quit() {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenThread, THREAD_PRIORITY_NORMAL, THREAD_SET_INFORMATION};
        const PAGE_PRIORITY: u32 = 24;
        let (io, page) = (IO_NORMAL, 5u32);
        let low = std::mem::take(&mut *LOW.lock().unwrap_or_else(|e| e.into_inner()));
        for id in low {
            unsafe {
                let Ok(thread) = OpenThread(THREAD_SET_INFORMATION, false, id) else { continue };
                NtSetInformationThread(thread, IO_PRIORITY, (&raw const io).cast(), 4);
                NtSetInformationThread(thread, PAGE_PRIORITY, (&raw const page).cast(), 4);
                SetThreadPriority(thread, THREAD_PRIORITY_NORMAL).ok();
                CloseHandle(thread).ok();
            }
        }
    }

    pub(super) fn pid_alive(pid: u32) -> bool {
        use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
        use windows::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
        unsafe {
            let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
            let mut code = 0u32;
            let running = GetExitCodeProcess(process, &mut code).is_err() || code == STILL_ACTIVE.0 as u32;
            CloseHandle(process).ok();
            running
        }
    }

    pub(super) fn free_space(dir: &std::path::Path) -> Option<u64> {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut free = 0u64;
        unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(windows::core::PCWSTR(wide.as_ptr()), Some(&mut free), None, None) }.ok()?;
        Some(free)
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[allow(unsafe_code)]
mod imp {
    use crate::installer::PauseReason;

    #[cfg(target_os = "linux")]
    pub(super) fn pause_reason(_update: bool) -> Option<PauseReason> {
        None
    }

    #[cfg(target_os = "linux")]
    pub(super) fn input_idle() -> Option<std::time::Duration> {
        None
    }

    #[cfg(target_os = "macos")]
    pub(super) fn input_idle() -> Option<std::time::Duration> {
        #[link(name = "CoreGraphics", kind = "framework")]
        unsafe extern "C" {
            fn CGEventSourceSecondsSinceLastEventType(state: i32, event: u32) -> f64;
        }
        let seconds = unsafe { CGEventSourceSecondsSinceLastEventType(0, u32::MAX) };
        (seconds.is_finite() && seconds >= 0.0).then(|| std::time::Duration::from_secs_f64(seconds))
    }

    pub(super) fn idle_priority(command: &mut std::process::Command) {
        use std::os::unix::process::CommandExt;
        unsafe {
            command.pre_exec(|| {
                libc::setpriority(libc::PRIO_PROCESS, 0, 19);
                #[cfg(target_os = "macos")]
                libc::setpriority(libc::PRIO_DARWIN_PROCESS, 0, libc::PRIO_DARWIN_BG);
                Ok(())
            });
        }
    }

    pub(super) fn peak_memory(_child: &std::process::Child) -> Option<u64> {
        None
    }

    pub(super) fn lift_for_quit() {}

    #[cfg(target_os = "macos")]
    pub(super) fn pause_reason(_update: bool) -> Option<PauseReason> {
        if mac::low_power() {
            return Some(PauseReason::BatterySaver);
        }
        mac::metered().then_some(PauseReason::Metered)
    }

    #[cfg(target_os = "macos")]
    mod mac {
        use std::ffi::{c_char, c_int, c_void};
        use std::sync::Once;
        use std::sync::atomic::{AtomicU8, Ordering};
        use std::time::Duration;

        const SEEN: u8 = 1;
        const EXPENSIVE: u8 = 2;
        const CONSTRAINED: u8 = 4;
        static PATH: AtomicU8 = AtomicU8::new(0);
        static WATCH: Once = Once::new();
        const FIRST_ANSWER: Duration = Duration::from_millis(250);

        #[repr(C)]
        struct Block {
            isa: *const c_void,
            flags: c_int,
            reserved: c_int,
            invoke: unsafe extern "C" fn(*const Block, *mut c_void),
            descriptor: *const BlockDescriptor,
        }

        #[repr(C)]
        struct BlockDescriptor {
            reserved: usize,
            size: usize,
        }

        static DESCRIPTOR: BlockDescriptor = BlockDescriptor { reserved: 0, size: std::mem::size_of::<Block>() };
        const BLOCK_IS_GLOBAL: c_int = 1 << 28;

        #[link(name = "Network", kind = "framework")]
        unsafe extern "C" {
            fn nw_path_monitor_create() -> *mut c_void;
            fn nw_path_monitor_set_queue(monitor: *mut c_void, queue: *mut c_void);
            fn nw_path_monitor_set_update_handler(monitor: *mut c_void, handler: *const Block);
            fn nw_path_monitor_start(monitor: *mut c_void);
            fn nw_path_is_expensive(path: *mut c_void) -> bool;
            fn nw_path_is_constrained(path: *mut c_void) -> bool;
        }

        #[link(name = "Foundation", kind = "framework")]
        #[link(name = "objc")]
        unsafe extern "C" {
            static _NSConcreteGlobalBlock: [*const c_void; 32];
            fn dispatch_get_global_queue(identifier: isize, flags: usize) -> *mut c_void;
            fn objc_getClass(name: *const c_char) -> *mut c_void;
            fn sel_registerName(name: *const c_char) -> *mut c_void;
            fn objc_msgSend();
        }

        unsafe extern "C" fn path_changed(_: *const Block, path: *mut c_void) {
            let mut bits = SEEN;
            if unsafe { nw_path_is_expensive(path) } {
                bits |= EXPENSIVE;
            }
            if unsafe { nw_path_is_constrained(path) } {
                bits |= CONSTRAINED;
            }
            PATH.store(bits, Ordering::Release);
        }

        pub(super) fn metered() -> bool {
            WATCH.call_once(|| {
                let block: &'static Block = Box::leak(Box::new(Block {
                    isa: unsafe { (&raw const _NSConcreteGlobalBlock).cast() },
                    flags: BLOCK_IS_GLOBAL,
                    reserved: 0,
                    invoke: path_changed,
                    descriptor: &raw const DESCRIPTOR,
                }));
                unsafe {
                    let monitor = nw_path_monitor_create();
                    if monitor.is_null() {
                        return;
                    }
                    nw_path_monitor_set_queue(monitor, dispatch_get_global_queue(0x11, 0));
                    nw_path_monitor_set_update_handler(monitor, block);
                    nw_path_monitor_start(monitor);
                }
                let asked = rune::time::Instant::now();
                while PATH.load(Ordering::Acquire) & SEEN == 0 && asked.elapsed() < FIRST_ANSWER {
                    std::thread::sleep(Duration::from_millis(5));
                }
            });
            PATH.load(Ordering::Acquire) & (EXPENSIVE | CONSTRAINED) != 0
        }

        pub(super) fn low_power() -> bool {
            unsafe {
                let class = objc_getClass(c"NSProcessInfo".as_ptr());
                if class.is_null() {
                    return false;
                }
                type Send<R> = unsafe extern "C" fn(*mut c_void, *mut c_void) -> R;
                let object = std::mem::transmute::<unsafe extern "C" fn(), Send<*mut c_void>>(objc_msgSend);
                let info = object(class, sel_registerName(c"processInfo".as_ptr()));
                if info.is_null() {
                    return false;
                }
                let flag = std::mem::transmute::<unsafe extern "C" fn(), Send<i8>>(objc_msgSend);
                flag(info, sel_registerName(c"isLowPowerModeEnabled".as_ptr())) != 0
            }
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn set_background_priority(_background: bool) {}

    #[cfg(target_os = "macos")]
    pub(super) fn set_background_priority(background: bool) {
        let class = if background {
            libc::qos_class_t::QOS_CLASS_BACKGROUND
        } else {
            libc::qos_class_t::QOS_CLASS_USER_INITIATED
        };
        let _ = unsafe { libc::pthread_set_qos_class_self_np(class, 0) };
    }

    pub(super) fn pid_alive(pid: u32) -> bool {
        unsafe { libc::kill(pid as libc::pid_t, 0) == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH) }
    }

    pub(super) fn free_space(dir: &std::path::Path) -> Option<u64> {
        use std::os::unix::ffi::OsStrExt;
        let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        (unsafe { libc::statvfs(path.as_ptr(), &mut stat) } == 0).then(|| stat.f_bavail as u64 * stat.f_frsize as u64)
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod imp {
    use crate::installer::PauseReason;

    pub(super) fn pause_reason(_update: bool) -> Option<PauseReason> {
        None
    }

    pub(super) fn input_idle() -> Option<std::time::Duration> {
        None
    }

    pub(super) fn idle_priority(_command: &mut std::process::Command) {}

    pub(super) fn peak_memory(_child: &std::process::Child) -> Option<u64> {
        None
    }

    pub(super) fn set_background_priority(_background: bool) {}

    pub(super) fn lift_for_quit() {}

    pub(super) fn free_space(_dir: &std::path::Path) -> Option<u64> {
        None
    }

    pub(super) fn pid_alive(_pid: u32) -> bool {
        true
    }
}