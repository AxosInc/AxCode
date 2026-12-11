use std::sync::{Arc, OnceLock};

use cef::{CommandLine, ImplCommandLine};

use crate::dmabuf_frames::{Gpu, Transport};

#[derive(Clone, Copy, Debug)]
enum Ozone {
    X11,
    Wayland,
    Headless,
}

static OZONE: OnceLock<Ozone> = OnceLock::new();

fn set(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|s| !s.is_empty())
}

#[allow(unsafe_code)]
fn x_answers() -> bool {
    if !set("DISPLAY") {
        return false;
    }
    unsafe {
        let lib = libc::dlopen(c"libxcb.so.1".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
        if lib.is_null() {
            return false;
        }
        let (connect, has_error, disconnect) = (
            libc::dlsym(lib, c"xcb_connect".as_ptr()),
            libc::dlsym(lib, c"xcb_connection_has_error".as_ptr()),
            libc::dlsym(lib, c"xcb_disconnect".as_ptr()),
        );
        if connect.is_null() || has_error.is_null() || disconnect.is_null() {
            return false;
        }
        let connect: unsafe extern "C" fn(*const libc::c_char, *mut i32) -> *mut libc::c_void = std::mem::transmute(connect);
        let has_error: unsafe extern "C" fn(*mut libc::c_void) -> i32 = std::mem::transmute(has_error);
        let disconnect: unsafe extern "C" fn(*mut libc::c_void) = std::mem::transmute(disconnect);
        let connection = connect(std::ptr::null(), std::ptr::null_mut());
        let ok = !connection.is_null() && has_error(connection) == 0;
        if !connection.is_null() {
            disconnect(connection);
        }
        ok
    }
}

pub fn plan(node: Option<String>) -> Option<String> {
    let x = x_answers();
    let wayland = set("WAYLAND_DISPLAY") || set("WAYLAND_SOCKET");
    let ozone = match (x, wayland) {
        (true, _) => Ozone::X11,
        (false, true) => Ozone::Wayland,
        (false, false) => {
            eprintln!(
                "browser engine: no display answers (WAYLAND_DISPLAY unset, DISPLAY {}); headless ozone",
                if set("DISPLAY") { "doesn't answer" } else { "unset" }
            );
            Ozone::Headless
        }
    };
    let _ = OZONE.set(ozone);
    node.filter(|_| matches!(ozone, Ozone::X11))
}

fn ozone() -> Ozone {
    OZONE.get().copied().unwrap_or(Ozone::Headless)
}

pub fn is_x11() -> bool {
    matches!(ozone(), Ozone::X11)
}

pub fn transport(gpu: Option<Result<Arc<Gpu>, String>>) -> Transport {
    let ozone = ozone();
    match gpu {
        Some(Ok(gpu)) => {
            eprintln!("browser engine: ozone={ozone:?} transport=dmabuf ({})", gpu.node);
            Transport::Dmabuf(gpu)
        }
        Some(Err(reason)) => {
            eprintln!("browser engine: ozone={ozone:?} transport=bgra ({reason})");
            Transport::Bgra
        }
        None => {
            eprintln!("browser engine: ozone={ozone:?} transport=bgra");
            Transport::Bgra
        }
    }
}

pub fn configure(cmd: &mut CommandLine) {
    let value = |key: &str, val: &str| cmd.append_switch_with_value(Some(&key.into()), Some(&val.into()));
    let platform = match ozone() {
        Ozone::X11 => "x11",
        Ozone::Wayland => "wayland",
        Ozone::Headless => "headless",
    };
    value("ozone-platform", platform);
    value("use-gl", "angle");
    value("use-angle", "vulkan");
    value("enable-features", "Vulkan,WebGPUService,VulkanFromANGLE,DefaultANGLEVulkan");
    cmd.append_switch(Some(&"disable-software-rasterizer".into()));
}