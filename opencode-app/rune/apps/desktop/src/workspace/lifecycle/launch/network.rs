use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(super) struct Change {
    changed: AtomicBool,
    _wake: rune::Waker,
}
impl Change {
    pub(super) fn take(&self) -> bool {
        self.changed.swap(false, Ordering::AcqRel)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(super) fn subscribe(_: rune::Waker) -> Option<Arc<Change>> {
    None
}

#[cfg(target_os = "windows")]
static BELL: std::sync::Mutex<Option<std::sync::mpsc::Sender<()>>> = std::sync::Mutex::new(None);

#[cfg(target_os = "windows")]
fn ring() {
    if let Some(tx) = BELL.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        tx.send(()).ok();
    }
}

pub(super) fn simulate() {
    #[cfg(target_os = "windows")]
    ring();
}

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
pub(super) fn subscribe(wake: rune::Waker) -> Option<Arc<Change>> {
    use std::ffi::c_void;
    use std::sync::atomic::AtomicI32;
    use std::sync::{Mutex, OnceLock, Weak, mpsc};
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{FreeLibrary, HANDLE, NO_ERROR, WIN32_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        MIB_IPINTERFACE_ROW, MIB_NOTIFICATION_TYPE, MibAddInstance, MibDeleteInstance,
        NotifyIpInterfaceChange, PNETWORK_CONNECTIVITY_HINT_CHANGE_CALLBACK,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_UNSPEC, NL_NETWORK_CONNECTIVITY_HINT};
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    use windows_sys::Win32::System::Power::{DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, PowerRegisterSuspendResumeNotification};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND};
    type GetNetworkConnectivityHintFn = unsafe extern "system" fn(*mut NL_NETWORK_CONNECTIVITY_HINT) -> WIN32_ERROR;
    type NotifyNetworkConnectivityHintChangeFn = unsafe extern "system" fn(
        PNETWORK_CONNECTIVITY_HINT_CHANGE_CALLBACK,
        *const c_void,
        bool,
        *mut HANDLE,
    ) -> WIN32_ERROR;
    static WINDOWS: Mutex<Vec<Weak<Change>>> = Mutex::new(Vec::new());
    static WATCH: OnceLock<bool> = OnceLock::new();
    static LEVEL: AtomicI32 = AtomicI32::new(-1);
    unsafe extern "system" fn reach_changed(_: *const c_void, hint: NL_NETWORK_CONNECTIVITY_HINT) {
        if LEVEL.swap(hint.ConnectivityLevel, Ordering::AcqRel) != hint.ConnectivityLevel {
            ring();
        }
    }
    unsafe extern "system" fn interface_changed(_: *const c_void, _: *const MIB_IPINTERFACE_ROW, kind: MIB_NOTIFICATION_TYPE) {
        if kind == MibAddInstance || kind == MibDeleteInstance {
            ring();
        }
    }
    unsafe extern "system" fn power_changed(_: *const c_void, kind: u32, _: *const c_void) -> u32 {
        if matches!(kind, PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND) {
            ring();
        }
        0
    }
    fn register_connectivity_hint(handle: &mut HANDLE) -> bool {
        let iphlpapi = unsafe {
            LoadLibraryExW(windows_sys::core::w!("iphlpapi.dll"), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32)
        };
        if iphlpapi.is_null() {
            return false;
        }
        let get_hint = unsafe { GetProcAddress(iphlpapi, c"GetNetworkConnectivityHint".as_ptr().cast()) };
        let notify_hint = unsafe { GetProcAddress(iphlpapi, c"NotifyNetworkConnectivityHintChange".as_ptr().cast()) };
        let registered = if let (Some(get_hint), Some(notify_hint)) = (get_hint, notify_hint) {
            let get_hint: GetNetworkConnectivityHintFn = unsafe { std::mem::transmute(get_hint) };
            let notify_hint: NotifyNetworkConnectivityHintChangeFn = unsafe { std::mem::transmute(notify_hint) };
            let mut now: NL_NETWORK_CONNECTIVITY_HINT = unsafe { std::mem::zeroed() };
            if unsafe { get_hint(&mut now) } == NO_ERROR {
                LEVEL.store(now.ConnectivityLevel, Ordering::Release);
            }
            let status = unsafe { notify_hint(Some(reach_changed), std::ptr::null(), false, handle) };
            status == NO_ERROR
        } else {
            false
        };
        if !registered {
            unsafe { FreeLibrary(iphlpapi) };
        }
        registered
    }
    let started = WATCH.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<()>();
        *BELL.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
        let thread = std::thread::Builder::new().name("network-change".into()).spawn(move || {
            while rx.recv().is_ok() {
                while rx.recv_timeout(Duration::from_millis(150)).is_ok() {}
                opencode_kit::client::Server::wake_reconnects();
                opencode_kit::client::verify_streams();
                WINDOWS.lock().unwrap_or_else(|e| e.into_inner()).retain(|w| {
                    let Some(w) = w.upgrade() else { return false };
                    w.changed.store(true, Ordering::Release);
                    (w._wake)();
                    true
                });
            }
        });
        if thread.is_err() {
            return false;
        }
        let mut handle: HANDLE = std::ptr::null_mut();
        let net = register_connectivity_hint(&mut handle)
            || unsafe { NotifyIpInterfaceChange(AF_UNSPEC, Some(interface_changed), std::ptr::null(), false, &mut handle) } == NO_ERROR;
        let params: &'static mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(power_changed), Context: std::ptr::null_mut() }));
        let mut registration: *mut c_void = std::ptr::null_mut();
        let woke = unsafe { PowerRegisterSuspendResumeNotification(DEVICE_NOTIFY_CALLBACK, std::ptr::from_mut(params).cast(), &mut registration) } == NO_ERROR;
        net || woke
    });
    if !started {
        return None;
    }
    let w = Arc::new(Change { changed: AtomicBool::new(false), _wake: wake });
    WINDOWS.lock().unwrap_or_else(|e| e.into_inner()).push(Arc::downgrade(&w));
    Some(w)
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub(super) fn subscribe(wake: rune::Waker) -> Option<Arc<Change>> {
    use std::{
        io::Read,
        os::fd::FromRawFd,
        sync::{Mutex, OnceLock, Weak},
    };
    static WINDOWS: Mutex<Vec<Weak<Change>>> = Mutex::new(Vec::new());
    static WATCH: OnceLock<bool> = OnceLock::new();
    unsafe extern "C" {
        fn notify_register_file_descriptor(name: *const std::ffi::c_char, fd: *mut i32, flags: i32, token: *mut i32) -> u32;
        fn notify_cancel(token: i32) -> u32;
    }
    let started = WATCH.get_or_init(|| {
        std::thread::Builder::new()
            .name("network-change".into())
            .spawn(|| {
                let (mut fd, mut token) = (-1, 0);
                if unsafe { notify_register_file_descriptor(c"com.apple.system.config.network_change".as_ptr(), &mut fd, 0, &mut token) } != 0 {
                    return;
                }
                if fd < 0 {
                    unsafe { notify_cancel(token) };
                    return;
                }
                let mut file = std::mem::ManuallyDrop::new(unsafe { std::fs::File::from_raw_fd(fd) });
                while file.read_exact(&mut [0; 4]).is_ok() {
                    opencode_kit::client::Server::wake_reconnects();
                    opencode_kit::client::verify_streams();
                    WINDOWS.lock().unwrap().retain(|w| {
                        if let Some(w) = w.upgrade() {
                            w.changed.store(true, Ordering::Release);
                            (w._wake)();
                            true
                        } else {
                            false
                        }
                    });
                }
                unsafe { notify_cancel(token) };
            })
            .is_ok()
    });
    if !started {
        return None;
    }
    let w = Arc::new(Change { changed: AtomicBool::new(false), _wake: wake });
    WINDOWS.lock().unwrap().push(Arc::downgrade(&w));
    Some(w)
}