
pub const EXE: &str = "opencode-desktop.exe";
pub const PUBLISHER: &str = "OpenCode";
pub const HOMEPAGE: &str = "https://opencode.ai";
pub const OPENCODE_SCHEME: &str = "opencode";
pub(crate) const FAMILY: &str = "anomaly.opencode-rune";

pub fn side_by_side(channel: Option<&str>) -> Option<&'static str> {
    match channel {
        Some("stable") => Some("stable"),
        Some("beta") => Some("beta"),
        _ => None,
    }
}

pub fn default_name(channel: Option<&str>) -> &'static str {
    match side_by_side(channel) {
        Some("stable") => "OpenCode Infinite (Rune) Stable",
        Some(_) => "OpenCode Infinite (Rune) Beta",
        None => "OpenCode Infinite (Rune)",
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Product {
    name: String,
    id: String,
    scheme: String,
    version: String,
}

impl Product {
    pub fn from_build(title: Option<&str>, bundle_id: Option<&str>, channel: Option<&str>, scheme: Option<&str>, version: &str) -> Product {
        fn set(v: Option<&str>) -> Option<&str> {
            v.filter(|v| !v.is_empty())
        }
        let local = set(channel).is_none_or(|c| c == "local");
        let own = |dev: &str, sep: char| match (local, side_by_side(channel)) {
            (true, _) => format!("{dev}{sep}dev"),
            (false, Some(c)) => format!("{dev}{sep}{c}"),
            (false, None) => dev.to_owned(),
        };
        Product {
            name: set(title).unwrap_or(default_name(channel)).to_owned(),
            id: set(bundle_id).map_or_else(|| own(FAMILY, '.'), str::to_owned),
            scheme: set(scheme).map_or_else(|| own("opencode-rune", '-'), str::to_owned).to_ascii_lowercase(),
            version: version.to_owned(),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    pub fn family(&self) -> &str {
        FAMILY
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn with_id(mut self, id: impl Into<String>) -> Product {
        self.id = id.into();
        self
    }

    pub fn toast_activator(&self) -> String {
        let hash = self.id.bytes().fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128, |h, b| (h ^ u128::from(b)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b));
        let h = (hash & !(0xf << 76) | (0x4 << 76)) & !(0x3 << 62) | (0x2 << 62);
        format!("{{{:08x}-{:04x}-{:04x}-{:04x}-{:012x}}}", h >> 96, (h >> 80) & 0xffff, (h >> 64) & 0xffff, (h >> 48) & 0xffff, h & 0xffff_ffff_ffff)
    }
    pub fn folder(&self) -> String {
        self.name
            .replace(" Infinite", "")
            .replace(['(', ')'], "")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

}