
#![recursion_limit = "256"]

pub mod address;
#[cfg(feature = "engine")]
mod background;
#[cfg(feature = "engine")]
mod cef_runtime;
mod client;
pub mod cookies;
pub mod device;
#[cfg(feature = "engine")]
mod download;
mod ended;
#[cfg(all(feature = "engine", target_os = "linux"))]
mod dmabuf;
#[cfg(feature = "engine")]
mod engine_log;
pub mod extensions;
#[cfg(all(feature = "engine", target_os = "linux"))]
mod fd_lines;
pub mod find;
mod frame;
pub mod history;
pub mod installer;
mod keys;
#[cfg(all(feature = "engine", target_os = "macos"))]
pub mod mach_pipe;
mod machine;
pub use browser_policy as policy;
#[cfg(feature = "engine")]
mod prefetch;
#[cfg(all(feature = "engine", windows))]
mod private_dir;
pub mod preview;
#[cfg(feature = "engine")]
pub mod profile;
pub mod prompts;
pub mod protocol;
pub mod residency;
mod scroll_cursor;
#[cfg(feature = "engine")]
mod sidecar;
mod site_zoom;
#[cfg(feature = "engine")]
mod source;
mod surface;
pub mod tools;
#[cfg(feature = "engine")]
mod transport;
#[cfg(feature = "engine")]
mod trust;
#[cfg(feature = "engine")]
mod unpack;

pub use address::{bare_url, host_of, resolve_address};
pub use client::{BrowserHost, BrowserTab, CdpEvent};
pub use surface::EmbedKeyOutcome;
pub use extensions::{
    ExtensionLifecycleEvent, ExtensionOpenRequest, FILTER_READY_DEADLINE, FilterGateState,
    OpenExtensionPopup, POPUP_MAX_H, POPUP_MAX_W, POPUP_MIN_H, POPUP_MIN_W, PopupAnchor,
    PopupPlacement, PopupRect, PopupState, StartupExtensionSpec, popup_bounds,
};
pub use find::{FindEvent, FindState, PageDiagnostic};
pub use frame::TabSurface;
pub use installer::{Distrust, Ended, ENGINE_DOWNLOAD_MB, ENGINE_REVISION, EngineStatus, Failure, Fault, Net, PauseReason, Version};
pub use policy::{
    Refusal, allowed_destination, check_cdp, destination_origin, file_url_within, frame_guard,
    local_file_path, normalize_url, refusal, subresource_allowed, with_scheme,
};
#[cfg(feature = "engine")]
pub use profile::shared_profile_dir;
pub use cookies::{
    BrowserEngineKind, BrowserProfileInfo, BrowserSource, CookieHost, CookieRead, ImportFailure,
    ImportResult, ProfileEvent, ProfileSite, SiteList, SiteListOrder,
};
pub use protocol::CursorKind;
pub use protocol::{
    AuthChallenge, ContextKind, ContextMenuCommand, CookieSameSite, DialogKind, DownloadFile,
    DownloadSaveRequest, DownloadState, ExtensionActionSnapshot, ExtensionMenuGroup,
    ExtensionMenuItem, ExtensionMenuItemKind, PageContextMenu, PageDialog,
    PermissionKind, PermissionPrompt, PreviewKindTag, PreviewSpec, RemoteProxyConfig, WireCookie,
};
pub use preview::{PreviewFetchRequest, PreviewResponder};
pub use protocol::PickedElement;
pub use prompts::{
    BlockedGuardReason, PermissionDecision, PermissionStore, SiteDecision, SitePermissions,
    SiteSetting, TabDriver,
};
pub use residency::{ExtensionWakeRequest, ResidencyEffects, ResidencyEvent, TabResidency};
pub use site_zoom::ZoomStore;