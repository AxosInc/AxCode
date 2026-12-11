
use std::path::Path;

pub struct Resources<'a> {
    icon: &'a Path,
    manifest: &'a Path,
    description: &'a str,
    product: &'a str,
    file_name: &'a str,
    version: &'a str,
}

impl<'a> Resources<'a> {
    pub fn new(icon: &'a Path, manifest: &'a Path, file_name: &'a str, version: &'a str) -> Self {
        Resources { icon, manifest, description: "", product: "", file_name, version }
    }

    pub fn names(mut self, description: &'a str, product: &'a str) -> Self {
        self.description = description;
        self.product = product;
        self
    }
}

pub fn embed(r: &Resources) -> Result<(), String> {
    println!("cargo:rerun-if-changed={}", r.icon.display());
    println!("cargo:rerun-if-changed={}", r.manifest.display());
    let mut res = winresource::WindowsResource::new();
    res.set_icon(&r.icon.to_string_lossy()).set_manifest_file(&r.manifest.to_string_lossy());
    version(&mut res, r.file_name, r.version, r.description, r.product);
    res.compile().map_err(|e| format!("windows resources: {e}"))
}

pub fn embed_library(icon: &Path, file_name: &str, version_text: &str, description: &str, product: &str) -> Result<(), String> {
    println!("cargo:rerun-if-changed={}", icon.display());
    let mut res = winresource::WindowsResource::new();
    res.set_icon(&icon.to_string_lossy());
    version(&mut res, file_name, version_text, description, product);
    res.compile().map_err(|e| format!("windows resources: {e}"))
}

fn version(res: &mut winresource::WindowsResource, file_name: &str, version: &str, description: &str, product: &str) {
    let packed = pack(version);
    res.set("FileDescription", description)
        .set("ProductName", product)
        .set("CompanyName", crate::PUBLISHER)
        .set("OriginalFilename", file_name)
        .set("InternalName", file_name.trim_end_matches(".exe").trim_end_matches(".dll"))
        .set("FileVersion", version)
        .set("ProductVersion", version)
        .set("LegalCopyright", "")
        .set_version_info(winresource::VersionInfo::FILEVERSION, packed)
        .set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed);
}

pub fn pack(version: &str) -> u64 {
    let (core, pre) = version.split_once('-').unwrap_or((version, ""));
    let mut parts = core.split('.').map(|p| p.parse::<u16>().unwrap_or(0));
    let mut next = || u64::from(parts.next().unwrap_or(0));
    let (major, minor, patch) = (next(), next(), next());
    let digits: String = pre.chars().rev().take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect();
    let build = u64::from(digits.parse::<u16>().unwrap_or(0));
    (major << 48) | (minor << 32) | (patch << 16) | build
}