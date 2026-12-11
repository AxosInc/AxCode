
use std::sync::mpsc::Sender;

use cef::rc::Rc as _;
use cef::{
    App, BrowserProcessHandler, CefString, CommandLine, ImplApp, ImplBrowserProcessHandler,
    ImplCommandLine, RequestContextHandler, SchemeRegistrar, Settings, WrapApp,
    WrapBrowserProcessHandler, sys, wrap_app, wrap_browser_process_handler,
};

use crate::profile::Profile;

pub struct CefRuntime {
    profile: Profile,
    stub_root: Option<std::path::PathBuf>,
    stub_lock: Option<std::fs::File>,
    #[cfg(target_os = "macos")]
    _loader: cef::library_loader::LibraryLoader,
}

impl CefRuntime {
    pub fn initialize(
        profile: Profile,
        adapter_luid: Option<(i32, u32)>,
        locale: Option<&str>,
        ext_dirs: &[std::path::PathBuf],
        stub_root: Option<std::path::PathBuf>,
        stub_lock: Option<std::fs::File>,
        io_pipes: Option<String>,
        pump: Sender<crate::Event>,
        windows_sandbox_info: *mut std::ffi::c_void,
        main_args_override: Option<cef::MainArgs>,
    ) -> Self {
        #[cfg(windows)]
        assert!(
            !windows_sandbox_info.is_null(),
            "Windows browser engine requires sandbox_info from CEF bootstrap.exe (RunWinMain)"
        );
        #[cfg(not(windows))]
        let _ = (windows_sandbox_info, main_args_override);

        #[cfg(target_os = "macos")]
        crate::mac_app::ensure_ns_application();

        #[cfg(target_os = "macos")]
        let loader = {
            let exe = std::env::current_exe().expect("current_exe");
            let loader = cef::library_loader::LibraryLoader::new(&exe, false);
            assert!(loader.load(), "failed to load Chromium Embedded Framework");
            loader
        };

        let _ = cef::api_hash(sys::CEF_API_VERSION_LAST, 0);

        #[cfg(unix)]
        let exe_str = std::env::current_exe()
            .ok()
            .and_then(|p| p.into_os_string().into_string().ok())
            .unwrap_or_else(|| "opencode-browser-engine".into());
        #[cfg(unix)]
        let c_exe = std::ffi::CString::new(exe_str).unwrap();
        #[cfg(unix)]
        let argv = [c_exe.as_ptr()];
        #[cfg(unix)]
        let main_args = cef::MainArgs { argc: 1, argv: argv.as_ptr() as *mut *mut _ };
        #[cfg(windows)]
        let main_args = main_args_override.unwrap_or_else(|| cef::args::Args::new().as_main_args().clone());

        #[cfg(target_os = "linux")]
        let browser_subprocess_path = std::env::current_exe()
            .ok()
            .map(|exe| exe.with_file_name(format!("opencode-browser-engine-helper{}", std::env::consts::EXE_SUFFIX)))
            .map(|helper| CefString::from(helper.to_string_lossy().as_ref()))
            .unwrap_or_default();
        #[cfg(not(target_os = "linux"))]
        let browser_subprocess_path = CefString::default();

        let ext_except = (!ext_dirs.is_empty()).then(|| {
            ext_dirs
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(",")
        });
        let mut app = SidecarCefApp::new(
            adapter_luid.map(|(high, low)| format!("{high},{low}")),
            ext_except,
            io_pipes,
            pump,
        );
        let settings = Settings {
            browser_subprocess_path,
            windowless_rendering_enabled: 1,
            external_message_pump: 1,
            no_sandbox: if cfg!(target_os = "linux") { 1 } else { 0 },
            root_cache_path: CefString::from(profile.root.to_string_lossy().as_ref()),
            cache_path: CefString::from(profile.cache.to_string_lossy().as_ref()),
            persist_session_cookies: 1,
            log_severity: sys::cef_log_severity_t::LOGSEVERITY_WARNING.into(),
            log_file: CefString::from(profile.root.join("debug.log").to_string_lossy().as_ref()),
            locale: locale.map(CefString::from).unwrap_or_default(),
            accept_language_list: locale
                .map(|l| if l.starts_with("en") { format!("{l},en") } else { format!("{l},en-US,en") })
                .map(|list| CefString::from(list.as_str()))
                .unwrap_or_default(),
            #[cfg(target_os = "macos")]
            keychain_service_name: CefString::from("OpenCode Browser Safe Storage"),
            #[cfg(target_os = "macos")]
            keychain_account_name: CefString::from("OpenCode Browser"),
            ..Default::default()
        };
        #[cfg(windows)]
        let ok = cef::initialize(Some(&main_args), Some(&settings), Some(&mut app), windows_sandbox_info.cast());
        #[cfg(not(windows))]
        let ok = cef::initialize(Some(&main_args), Some(&settings), Some(&mut app), std::ptr::null_mut());
        assert_eq!(ok, 1, "cef::initialize failed");
        #[cfg(target_os = "linux")]
        {
            use std::io::Write as _;
            eprintln!("browser engine: sandbox: off on Linux in this revision");
            if let Ok(mut log) = std::fs::OpenOptions::new().create(true).append(true).open(profile.root.join("debug.log")) {
                let _ = writeln!(log, "browser engine: sandbox: off on Linux in this revision");
            }
        }
        if let Some(global) = cef::request_context_get_global_context() {
            crate::preview::handler::ban_file_scheme(&global);
        }

        Self {
            profile,
            stub_root,
            stub_lock,
            #[cfg(target_os = "macos")]
            _loader: loader,
        }
    }

    pub fn download_roots(&self) -> crate::downloads::DownloadRoots {
        crate::downloads::DownloadRoots {
            profile: self.profile.root.clone(),
            lasting_profile: self.profile.lasting_root.clone(),
            isolated_base: self.profile.isolated_downloads_base.clone(),
        }
    }
}

impl Drop for CefRuntime {
    fn drop(&mut self) {
        cef::shutdown();
        drop(self.stub_lock.take());
        if let Some(root) = self.stub_root.take() {
            crate::extensions::integrity::cleanup_stub_root(&root);
        }
        crate::downloads::remove_owned(&self.profile.root);
        crate::downloads::remove_owned_isolated(&self.profile.isolated_downloads_base, std::process::id());
        crate::agent::remove_owned_uploads(&self.profile.root);
        if self.profile.temporary {
            let _ = std::fs::remove_dir_all(&self.profile.root);
        }
    }
}

wrap_app! {
    struct SidecarCefApp {
        adapter_luid: Option<String>,
        ext_except: Option<String>,
        io_pipes: Option<String>,
        pump: Sender<crate::Event>,
    }
    impl App {
        fn on_before_command_line_processing(
            &self,
            process_type: Option<&cef::CefStringUtf16>,
            command_line: Option<&mut CommandLine>,
        ) {
            let Some(cmd) = command_line else { return };
            let is_browser_process = process_type.is_none_or(|p| p.to_string().is_empty());
            if is_browser_process {
                for sw in [
                    "remote-debugging-port",
                    "remote-debugging-pipe",
                    "remote-debugging-io-pipes",
                    "load-extension",
                    "load-component-extension",
                    "disable-extensions-except",
                    "disable-extensions",
                    "disable-web-security",
                    "single-process",
                    "in-process-gpu",
                    "gpu-launcher",
                    "allow-file-access-from-files",
                    "user-data-dir",
                    "disable-site-isolation-trials",
                    "proxy-server",
                    "proxy-pac-url",
                    "proxy-bypass-list",
                    "host-resolver-rules",
                    "ignore-certificate-errors",
                    "use-mock-keychain",
                    "password-store",
                    "unsafely-treat-insecure-origin-as-secure",
                    "js-flags",
                    "renderer-cmd-prefix",
                    "utility-cmd-prefix",
                    "force-webrtc-ip-handling-policy",
                    "extensions-on-chrome-urls",
                    "component-updater",
                    "enable-features",
                    "force-fieldtrials",
                    "force-fieldtrial-params",
                    "variations-server-url",
                ] {
                    cmd.remove_switch(Some(&sw.into()));
                }
                #[cfg(not(target_os = "linux"))]
                for sw in [
                    "no-sandbox",
                    "no-sandbox-and-elevated",
                    "disable-gpu-sandbox",
                    "disable-seccomp-filter-sandbox",
                    "disable-namespace-sandbox",
                    "disable-setuid-sandbox",
                    "no-zygote",
                    "browser-subprocess-path",
                    "allow-no-sandbox-job",
                    "disable-win32k-lockdown",
                    "disable-renderer-code-integrity",
                ] {
                    cmd.remove_switch(Some(&sw.into()));
                }
            }
            #[cfg(target_os = "linux")]
            crate::linux_gpu::configure(cmd);
            cmd.append_switch(Some(&"disable-component-extensions-with-background-pages".into()));
            if let Some(dirs) = &self.ext_except {
                cmd.append_switch_with_value(Some(&"disable-extensions-except".into()), Some(&dirs.as_str().into()));
                cmd.append_switch(Some(&"remote-debugging-pipe".into()));
                if let Some(pipes) = &self.io_pipes {
                    cmd.append_switch_with_value(Some(&"remote-debugging-io-pipes".into()), Some(&pipes.as_str().into()));
                }
            } else {
                cmd.append_switch(Some(&"disable-extensions".into()));
            }
            cmd.append_switch(Some(&"disable-chrome-login-prompt".into()));
            cmd.append_switch(Some(&"disable-popup-blocking".into()));
            #[cfg(target_os = "macos")]
            if crate::mac_app::cookie_key() == crate::mac_app::CookieKey::Mock {
                cmd.append_switch(Some(&"use-mock-keychain".into()));
            }
            #[cfg(target_os = "linux")]
            cmd.append_switch_with_value(Some(&"password-store".into()), Some(&"basic".into()));
            cmd.append_switch(Some(&"no-startup-window".into()));
            cmd.append_switch(Some(&"noerrdialogs".into()));
            cmd.append_switch(Some(&"hide-crash-restore-bubble".into()));
            cmd.append_switch(Some(&"disable-component-update".into()));
            cmd.append_switch(Some(&"disable-background-networking".into()));
            cmd.append_switch_with_value(
                Some(&"component-updater".into()),
                Some(&"url-source=http://127.0.0.1:9/".into()),
            );
            for sw in [
                "disable-client-side-phishing-detection",
                "safebrowsing-disable-auto-update",
                "safebrowsing-disable-download-protection",
                "disable-sync",
                "disable-field-trial-config",
                "disable-variations-seed-fetch",
            ] {
                cmd.append_switch(Some(&sw.into()));
            }
            cmd.append_switch_with_value(
                Some(&"autoplay-policy".into()),
                Some(&"no-user-gesture-required".into()),
            );
            cmd.append_switch_with_value(
                Some(&"disable-blink-features".into()),
                Some(&"BackgroundFetch,PeriodicBackgroundSync,WebShare".into()),
            );
            const DISABLED_NET_FEATURES: [&str; 35] = [
                "MediaRouter",
                "DialMediaRouteProvider",
                "CastMediaRouteProvider",
                "WebRtcHideLocalIpsWithMdns",
                "ConnectionAllowlists",
                "AutofillServerCommunication",
                "NetworkTimeServiceQuerying",
                "AimEnabled",
                "SafeBrowsingHashPrefixRealTimeLookups",
                "ExtensionTelemetry",
                "PasswordLeakDetection",
                "AutofillEnableAccountWalletStorage",
                "BrowsingTopics",
                "Fledge",
                "AdInterestGroupAPI",
                "ConversionMeasurement",
                "SharedStorageAPI",
                "PrivateStateTokens",
                "WebPayments",
                "ServiceWorkerPaymentApps",
                "TranslationAPI",
                "LanguageDetectionAPI",
                "OptimizationHints",
                "OptimizationHintsFetching",
                "OnDeviceModelService",
                "OptimizationGuideModelExecution",
                "Translate",
                "FencedFrames",
                "FedCmDelegation",
                "FedCmMultipleIdentityProviders",
                "AIPromptAPI",
                "AISummarizationAPI",
                "AIWriterAPI",
                "AIRewriterAPI",
                "AIProofreadingAPI",
            ];
            let existing = CefString::from(&cmd.switch_value(Some(&"disable-features".into()))).to_string();
            cmd.remove_switch(Some(&"disable-features".into()));
            let mut features: Vec<&str> = existing
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            for feat in DISABLED_NET_FEATURES {
                if !features.contains(&feat) {
                    features.push(feat);
                }
            }
            let merged = features.join(",");
            cmd.append_switch_with_value(Some(&"disable-features".into()), Some(&merged.as_str().into()));
            cmd.append_switch_with_value(
                Some(&"force-webrtc-ip-handling-policy".into()),
                Some(&"disable_non_proxied_udp".into()),
            );
            if let Some(luid) = &self.adapter_luid {
                cmd.append_switch_with_value(Some(&"use-adapter-luid".into()), Some(&luid.as_str().into()));
            }
        }

        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            crate::preview::scheme::register(registrar);
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(SidecarProcessHandler::new(self.pump.clone()))
        }
    }
}

wrap_browser_process_handler! {
    struct SidecarProcessHandler {
        pump: Sender<crate::Event>,
    }
    impl BrowserProcessHandler {
        fn on_schedule_message_pump_work(&self, delay_ms: i64) {
            let _ = self.pump.send(crate::Event::Pump(delay_ms));
        }

        fn default_request_context_handler(&self) -> Option<RequestContextHandler> {
            Some(crate::context::DefaultRequestContextHandler::new())
        }
    }
}