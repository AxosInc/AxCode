
use std::cell::Cell;
use std::ffi::c_void;

use cef::application_mac::{CefAppProtocol, CrAppControlProtocol, CrAppProtocol};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObjectProtocol};
use objc2::{ClassType, DefinedClass, MainThreadMarker, define_class, extern_methods, msg_send};
use objc2_app_kit::{NSApp, NSApplication, NSEvent};

#[derive(Default)]
pub struct AppIvars {
    handling_send_event: Cell<Bool>,
}

define_class!(
    #[unsafe(super(NSApplication))]
    #[name = "OpenCodeCefApplication"]
    #[ivars = AppIvars]
    pub struct OpenCodeCefApplication;

    impl OpenCodeCefApplication {
        #[unsafe(method(sendEvent:))]
        unsafe fn send_event(&self, event: &NSEvent) {
            let prev = self.ivars().handling_send_event.get();
            self.ivars().handling_send_event.set(Bool::YES);
            let _: () = unsafe { msg_send![super(self), sendEvent: event] };
            self.ivars().handling_send_event.set(prev);
        }
    }

    unsafe impl CrAppControlProtocol for OpenCodeCefApplication {
        #[unsafe(method(setHandlingSendEvent:))]
        unsafe fn set_handling_send_event(&self, handling: Bool) {
            self.ivars().handling_send_event.set(handling);
        }
    }

    unsafe impl CrAppProtocol for OpenCodeCefApplication {
        #[unsafe(method(isHandlingSendEvent))]
        unsafe fn is_handling_send_event(&self) -> Bool {
            self.ivars().handling_send_event.get()
        }
    }

    unsafe impl CefAppProtocol for OpenCodeCefApplication {}
);

impl OpenCodeCefApplication {
    extern_methods! {
        #[unsafe(method(sharedApplication))]
        pub fn shared_application() -> Retained<Self>;
    }
}

pub fn ensure_ns_application() {
    let mtm = MainThreadMarker::new().expect("CEF must initialize on the main thread");
    let _ = OpenCodeCefApplication::shared_application();
    assert!(NSApp(mtm).isKindOfClass(OpenCodeCefApplication::class()));
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopDefaultMode: *const c_void;
    fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source_handled: u8) -> i32;
    fn CFStringCreateWithBytes(
        alloc: *const c_void,
        bytes: *const u8,
        num_bytes: isize,
        encoding: u32,
        is_external_representation: u8,
    ) -> *const c_void;
    fn CFRelease(cf: *const c_void);
}

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    fn SecCodeCopySelf(flags: u32, self_code: *mut *const c_void) -> i32;
    fn SecRequirementCreateWithString(text: *const c_void, flags: u32, requirement: *mut *const c_void) -> i32;
    fn SecCodeCheckValidity(code: *const c_void, flags: u32, requirement: *const c_void) -> i32;
    fn SecKeychainCopyDefault(keychain: *mut *const c_void) -> i32;
    fn SecKeychainOpen(path: *const std::ffi::c_char, keychain: *mut *const c_void) -> i32;
    fn SecKeychainGetStatus(keychain: *const c_void, status: *mut u32) -> i32;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CookieKey {
    Keychain,
    Mock,
}

impl CookieKey {
    pub fn name(self) -> &'static str {
        match self {
            CookieKey::Keychain => "keychain",
            CookieKey::Mock => "mock",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "keychain" => Some(CookieKey::Keychain),
            "mock" => Some(CookieKey::Mock),
            _ => None,
        }
    }
}

pub struct KeyDecision {
    pub key: CookieKey,
    pub signed: bool,
}

static COOKIE_KEY: std::sync::OnceLock<CookieKey> = std::sync::OnceLock::new();

pub fn decide_cookie_key() -> KeyDecision {
    let signed = is_developer_id_signed() || debug_override("OPENCODE_BROWSER_FAULT_SIGNED").is_some();
    let mock = std::env::var_os("OPENCODE_BROWSER_MOCK_KEYCHAIN").as_deref() == Some(std::ffi::OsStr::new("1"));
    let key = if signed && !mock && keychain_ready() { CookieKey::Keychain } else { CookieKey::Mock };
    let _ = COOKIE_KEY.set(key);
    KeyDecision { key, signed }
}

pub fn cookie_key() -> CookieKey {
    COOKIE_KEY.get().copied().unwrap_or(CookieKey::Mock)
}

fn debug_override(name: &str) -> Option<std::ffi::OsString> {
    if cfg!(debug_assertions) { std::env::var_os(name).filter(|v| !v.is_empty()) } else { None }
}

fn keychain_ready() -> bool {
    const K_SEC_UNLOCK_STATE_STATUS: u32 = 1;
    const K_SEC_READ_PERM_STATUS: u32 = 2;
    const K_SEC_WRITE_PERM_STATUS: u32 = 4;
    const READY: u32 = K_SEC_UNLOCK_STATE_STATUS | K_SEC_READ_PERM_STATUS | K_SEC_WRITE_PERM_STATUS;
    unsafe {
        let mut keychain: *const c_void = std::ptr::null();
        let opened = match debug_override("OPENCODE_BROWSER_FAULT_KEYCHAIN")
            .and_then(|p| std::ffi::CString::new(p.into_encoded_bytes()).ok())
        {
            Some(path) => SecKeychainOpen(path.as_ptr(), &mut keychain),
            None => SecKeychainCopyDefault(&mut keychain),
        };
        if opened != 0 || keychain.is_null() {
            return false;
        }
        let mut status = 0u32;
        let read = SecKeychainGetStatus(keychain, &mut status);
        CFRelease(keychain);
        read == 0 && status & READY == READY
    }
}

const DEVELOPER_ID_REQUIREMENT: &str = "anchor apple generic and identifier \"co.anomaly.opencode.browser-engine\" and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = \"5NZ4Q7NXJ4\"";

pub fn is_developer_id_signed() -> bool {
    const K_SEC_CS_DEFAULT_FLAGS: u32 = 0;
    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    unsafe {
        let text = CFStringCreateWithBytes(
            std::ptr::null(),
            DEVELOPER_ID_REQUIREMENT.as_ptr(),
            DEVELOPER_ID_REQUIREMENT.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
            0,
        );
        if text.is_null() {
            return false;
        }
        let mut requirement: *const c_void = std::ptr::null();
        let created = SecRequirementCreateWithString(text, K_SEC_CS_DEFAULT_FLAGS, &mut requirement);
        CFRelease(text);
        if created != 0 || requirement.is_null() {
            return false;
        }
        let mut self_code: *const c_void = std::ptr::null();
        if SecCodeCopySelf(K_SEC_CS_DEFAULT_FLAGS, &mut self_code) != 0 || self_code.is_null() {
            CFRelease(requirement);
            return false;
        }
        let status = SecCodeCheckValidity(self_code, K_SEC_CS_DEFAULT_FLAGS, requirement);
        CFRelease(self_code);
        CFRelease(requirement);
        status == 0
    }
}

pub fn pump_run_loop(seconds: f64) {
    unsafe {
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, seconds, 1);
    }
}