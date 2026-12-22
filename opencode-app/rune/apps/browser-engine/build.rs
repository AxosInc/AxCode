fn main() {
    println!("cargo::rerun-if-env-changed=DEP_CEF_DLL_WRAPPER_CEF_DIR");
    if let Ok(cef_dir) = std::env::var("DEP_CEF_DLL_WRAPPER_CEF_DIR") {
        println!("cargo::rustc-env=OPENCODE_CEF_DIR={cef_dir}");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo::rustc-link-arg-bins=-Wl,-rpath,$ORIGIN");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
        let manifest = std::path::Path::new(dir.trim_start_matches(r"\\?\")).join("win").join("engine.exe.manifest");
        println!("cargo::rerun-if-changed={}", manifest.display());
        println!("cargo::rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo::rustc-link-arg-bins=/MANIFESTINPUT:{}", manifest.display());
        println!("cargo::rustc-link-arg-bins=/STACK:8388608");

        println!("cargo::rustc-link-arg-cdylib=/IGNORE:4199");
        for dll in [
            "libcef.dll",
            "advapi32.dll",
            "comctl32.dll",
            "crypt32.dll",
            "d3d11.dll",
            "dwmapi.dll",
            "dxgi.dll",
            "gdi32.dll",
            "hid.dll",
            "iphlpapi.dll",
            "ole32.dll",
            "oleaut32.dll",
            "powrprof.dll",
            "propsys.dll",
            "rpcrt4.dll",
            "secur32.dll",
            "setupapi.dll",
            "shell32.dll",
            "shlwapi.dll",
            "user32.dll",
            "userenv.dll",
            "winhttp.dll",
            "winmm.dll",
            "wintrust.dll",
            "ws2_32.dll",
        ] {
            println!("cargo::rustc-link-arg-cdylib=/DELAYLOAD:{dll}");
        }
    }
}