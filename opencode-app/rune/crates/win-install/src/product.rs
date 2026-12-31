

pub const EXE: &str = "opencode-desktop.exe";
pub const AXCODE_EXE: &str = "AxCode.exe";
pub const AXCODE_ID: &str = "ai.axcode.desktop";
pub const AXCODE_FOLDER: &str = "ai.axcode.desktop";
pub const AXCODE_SCHEME: &str = "axcode";
pub const AXCODE_GUID: &str = "cc822584-0359-5517-8045-3e13468e393c";
pub const PUBLISHER: &str = "OpenCode";
pub const HOMEPAGE: &str = "https://opencode.ai";
pub const AXCODE_PUBLISHER: &str = "AxCode";
pub const AXCODE_HOMEPAGE: &str = "https://github.com/AxosInc/AxCode";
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
    match channel {
        Some("local") | None => "OpenCode Infinite (Rune)",
        Some("beta") => "AxCode Beta",
        _ => "AxCode",
    }
}

fn axcode_name(channel: Option<&str>) -> &'static str {
    match channel {
        Some("beta") => "AxCode Beta",
        _ => "AxCode",
    }
}

fn axcode_folder(channel: Option<&str>) -> &'static str {
    match channel {
        Some("beta") => "ai.axcode.desktop.beta",
        _ => AXCODE_FOLDER,
    }
}

fn axcode_id(channel: Option<&str>) -> &'static str {
    match channel {
        Some("beta") => "ai.axcode.desktop.beta",
        _ => AXCODE_ID,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Product {
    name: String,
    id: String,
    scheme: String,
    version: String,
    exe: String,
    folder: String,
    uninstall_id: String,
    publisher: &'static str,
    homepage: &'static str,
    official: bool,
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
        let overridden = set(title).is_some() || set(bundle_id).is_some() || set(scheme).is_some();
        let official = !local && !overridden;
        let name = set(title).map_or_else(
            || if official { axcode_name(channel).to_owned() } else { default_name(channel).to_owned() },
            str::to_owned,
        );
        let id = set(bundle_id).map_or_else(
            || if official { axcode_id(channel).to_owned() } else { own(FAMILY, '.') },
            str::to_owned,
        );
        let scheme = set(scheme).map_or_else(
            || if official { AXCODE_SCHEME.to_owned() } else { own("opencode-rune", '-') },
            |s| s.to_ascii_lowercase(),
        );
        let folder = if official {
            axcode_folder(channel).to_owned()
        } else {
            let derived = name
                .replace(" Infinite", "")
                .replace(['(', ')'], "")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            derived
        };
        let uninstall_id = if official && id == AXCODE_ID { AXCODE_GUID.to_owned() } else { id.clone() };
        Product {
            name,
            id,
            scheme,
            version: version.to_owned(),
            exe: if official { AXCODE_EXE.to_owned() } else { EXE.to_owned() },
            folder,
            uninstall_id,
            publisher: if official { AXCODE_PUBLISHER } else { PUBLISHER },
            homepage: if official { AXCODE_HOMEPAGE } else { HOMEPAGE },
            official,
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

    pub fn exe(&self) -> &str {
        &self.exe
    }

    pub fn folder(&self) -> &str {
        &self.folder
    }

    pub fn uninstall_id(&self) -> &str {
        &self.uninstall_id
    }

    pub fn publisher(&self) -> &str {
        self.publisher
    }

    pub fn homepage(&self) -> &str {
        self.homepage
    }

    /// True for the shipped AxCode build that adopts Electron's install, registry entries,
    /// shortcuts, URL scheme and profile folder.
    pub fn official(&self) -> bool {
        self.official
    }

    pub fn with_id(mut self, id: impl Into<String>) -> Product {
        self.id = id.into();
        self.uninstall_id = self.id.clone();
        self.official = false;
        self
    }

    pub fn toast_activator(&self) -> String {
        let hash = self.id.bytes().fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128, |h, b| (h ^ u128::from(b)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b));
        let h = (hash & !(0xf << 76) | (0x4 << 76)) & !(0x3 << 62) | (0x2 << 62);
        format!("{{{:08x}-{:04x}-{:04x}-{:04x}-{:012x}}}", h >> 96, (h >> 80) & 0xffff, (h >> 64) & 0xffff, (h >> 48) & 0xffff, h & 0xffff_ffff_ffff)
    }
}
