
#[cfg(feature = "engine")]
pub mod aes128;
#[cfg(feature = "engine")]
pub mod chromium;
#[cfg(feature = "engine")]
pub mod database;
#[cfg(feature = "engine")]
pub mod firefox;
pub mod format;
pub mod host;
#[cfg(feature = "engine")]
pub mod icons;
#[cfg(feature = "engine")]
pub mod local_storage;
#[cfg(feature = "engine")]
pub mod safari;
pub mod sites;
#[cfg(feature = "engine")]
pub mod sources;

use serde::{Deserialize, Serialize};

use crate::protocol::WireCookie;

pub const PROBE_COOKIE_HOST: &str = "cookie-check.opencode.invalid";
pub const PROBE_COOKIE_URL: &str = "https://cookie-check.opencode.invalid/";
pub const PROBE_COOKIE_NAME: &str = "opencode_cookie_check";

pub const MAX_COOKIE_FILE_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserEngineKind {
    Chromium,
    Firefox,
    Safari,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserProfileInfo {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserSource {
    pub id: String,
    pub name: String,
    pub engine: BrowserEngineKind,
    pub profiles: Vec<BrowserProfileInfo>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CookieHost {
    pub host: String,
    pub expires: Option<f64>,
    pub used: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSite {
    pub site: String,
    pub cookies: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SiteListOrder {
    Recent,
    Name,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportFailure {
    Key,
    Access,
    Locked,
    Read,
    Format,
    Storage,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SiteList {
    Listed {
        sites: Vec<ProfileSite>,
        order: SiteListOrder,
    },
    Failed {
        reason: ImportFailure,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CookieRead {
    pub cookies: Vec<WireCookie>,
    pub protected: u32,
    pub failed: u32,
    pub skipped: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ImportResult {
    Imported {
        imported: u32,
        skipped: u32,
        protected: u32,
        failed: u32,
    },
    Failed {
        reason: ImportFailure,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProfileEvent {
    CookiesListed {
        request_id: u64,
        cookies: Vec<WireCookie>,
    },
    CookiesImported {
        request_id: u64,
        imported: u32,
        failed: u32,
    },
    ProbeReady {
        request_id: u64,
        written: bool,
        cache_dir: String,
    },
    ActionDone {
        request_id: u64,
        ok: bool,
    },
}

#[cfg(feature = "engine")]
pub fn read_cookie_file(path: &std::path::Path) -> Result<CookieRead, ImportFailure> {
    let bytes = database::read_regular_bounded(path, MAX_COOKIE_FILE_BYTES)?;
    let text = String::from_utf8(bytes).map_err(|_| ImportFailure::Format)?;
    format::parse_cookie_file(&text).ok_or(ImportFailure::Format)
}