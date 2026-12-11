
#![forbid(unsafe_code)]

pub mod crx;
#[cfg(not(target_arch = "wasm32"))]
pub mod icon;
#[cfg(not(target_arch = "wasm32"))]
pub mod integrity;
#[cfg(not(target_arch = "wasm32"))]
pub mod manager;
pub mod manifest;
pub mod review;
#[cfg(not(target_arch = "wasm32"))]
pub mod sources;
#[cfg(not(target_arch = "wasm32"))]
pub mod zip;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtensionSource {
    Store,
    Browser,
    Folder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoreKind {
    Chrome,
    Edge,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredExtension {
    pub id: String,
    pub directory: String,
    pub enabled: bool,
    pub source: ExtensionSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grants: Option<ReviewedGrants>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExtensionFeature {
    Native,
    PageSync,
    Shortcuts,
    SidePanel,
    Devtools,
    Signin,
    Network,
    BrowserData,
    Management,
    Settings,
    AddressBar,
    NewTab,
    Access,
    UserScripts,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatibilityLevel {
    Supported,
    Partial,
    Unsupported,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnsupportedCause {
    Startup,
    ManifestV2,
    DisallowedPermission,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionCompatibility {
    pub level: CompatibilityLevel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<UnsupportedCause>,
    #[serde(default)]
    pub missing: Vec<ExtensionFeature>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExtensionAccess {
    AllSites,
    SomeSites,
    Cookies,
    Activity,
    Clipboard,
    Proxy,
    BlockRequests,
    ManageExtensions,
    ExternalConnect,
    WebAccessible,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewedGrants {
    #[serde(default)]
    pub access: Vec<ExtensionAccess>,
    #[serde(default)]
    pub hosts: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub externally_connectable: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub web_accessible_resources: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileExtension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    pub source: ExtensionSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub popup: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub changed: bool,
    pub compatibility: ExtensionCompatibility,
    #[serde(default)]
    pub access: Vec<ExtensionAccess>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserExtensionCandidate {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub installed: bool,
    pub compatibility: ExtensionCompatibility,
    #[serde(default)]
    pub access: Vec<ExtensionAccess>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallReview {
    pub unsupported: bool,
    pub token: String,
    pub id: String,
    pub source: ExtensionSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<StoreKind>,
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
    pub compatibility: ExtensionCompatibility,
    pub grants: ReviewedGrants,
    pub sites: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<ReviewedGrants>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallFailure {
    Manifest,
    Download,
    Load,
    Collision,
    Expired,
    Downgrade,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InstallResult {
    Installed { extension: Box<ProfileExtension> },
    Review(Box<InstallReview>),
    Failed { reason: InstallFailure, message: Option<String> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedStartupSpec {
    pub id: String,
    pub sha256: String,
    pub dir: String,
}

impl VerifiedStartupSpec {
    pub fn cli_arg(&self) -> String {
        format!("{}:{}:{}", self.id, self.sha256, self.dir)
    }
}