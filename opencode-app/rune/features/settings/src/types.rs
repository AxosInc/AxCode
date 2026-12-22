
use rune::{FontSmoothing, SmoothingSupport};

pub use opencode_runtime::{DockPlacement, NotifyKind, NotifyKinds, ZOOM_LEVELS, ZOOM_MAX, ZOOM_MIN, step_zoom};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Scheme {
    #[default]
    System,
    Light,
    Dark,
}

impl Scheme {
    pub const ALL: [Scheme; 3] = [Scheme::System, Scheme::Light, Scheme::Dark];

    pub fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => opencode_i18n::t!("theme.scheme.system"),
            Self::Light => opencode_i18n::t!("theme.scheme.light"),
            Self::Dark => opencode_i18n::t!("theme.scheme.dark"),
        }
    }

    pub fn parse(name: &str) -> Scheme {
        Self::ALL.into_iter().find(|s| s.name() == name).unwrap_or_default()
    }

    pub const fn color_scheme(self) -> rune::ColorScheme {
        match self {
            Self::System => rune::ColorScheme::System,
            Self::Light => rune::ColorScheme::Light,
            Self::Dark => rune::ColorScheme::Dark,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TabLayout {
    #[default]
    Horizontal,
    Vertical,
    Inbox,
}

impl TabLayout {
    pub const ALL: [TabLayout; 3] = [TabLayout::Horizontal, TabLayout::Vertical, TabLayout::Inbox];

    pub fn name(self) -> &'static str {
        match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
            Self::Inbox => "inbox",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Horizontal => opencode_i18n::t!("settings.general.row.interfaceMode.top"),
            Self::Vertical => opencode_i18n::t!("settings.general.row.interfaceMode.side"),
            Self::Inbox => opencode_i18n::t!("settings.general.row.interfaceMode.inbox"),
        }
    }

    pub fn parse(s: Option<&str>) -> TabLayout {
        Self::ALL.into_iter().find(|l| Some(l.name()) == s).unwrap_or_default()
    }

    pub fn has_sidebar(self) -> bool {
        matches!(self, Self::Vertical | Self::Inbox)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ReduceMotion {
    #[default]
    System,
    On,
    Off,
}

impl ReduceMotion {
    pub const ALL: [ReduceMotion; 3] = [ReduceMotion::System, ReduceMotion::On, ReduceMotion::Off];

    pub fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::On => "on",
            Self::Off => "off",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => opencode_i18n::t!("settings.appearance.row.reduceMotion.system"),
            Self::On => opencode_i18n::t!("settings.appearance.row.reduceMotion.on"),
            Self::Off => opencode_i18n::t!("settings.appearance.row.reduceMotion.off"),
        }
    }

    pub fn parse(s: Option<&str>) -> ReduceMotion {
        Self::ALL.into_iter().find(|m| Some(m.name()) == s).unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextRenderer {
    #[default]
    Default,
    WindfoilMac,
    WindfoilChromium,
    Slug,
    WindfoilRgb,
    ChromiumLike,
    ClearType,
    RetinaLike,
    HintedGpu,
    First,
}

impl TextRenderer {
    pub const ALL: [TextRenderer; 9] = [
        TextRenderer::Default,
        TextRenderer::WindfoilMac,
        TextRenderer::WindfoilChromium,
        TextRenderer::Slug,
        TextRenderer::WindfoilRgb,
        TextRenderer::ChromiumLike,
        TextRenderer::ClearType,
        TextRenderer::RetinaLike,
        TextRenderer::HintedGpu,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::WindfoilMac => "windfoil",
            Self::WindfoilChromium => "windfoil-chromium",
            Self::Slug => "slug",
            Self::WindfoilRgb => "windfoil-rgb",
            Self::ChromiumLike => "chromium",
            Self::ClearType => "cleartype",
            Self::RetinaLike => "retina",
            Self::HintedGpu => "hinted-gpu",
            Self::First => "first",
        }
    }

    pub fn parse(s: Option<&str>) -> TextRenderer {
        match s {
            Some("classic") if cfg!(target_os = "macos") => Self::RetinaLike,
            Some("classic") => Self::ChromiumLike,
            Some("first") => Self::First,
            _ => Self::ALL.into_iter().find(|r| Some(r.name()) == s).unwrap_or_default(),
        }
    }

    pub fn label(self) -> &'static str {
        use opencode_i18n::t;
        match self {
            Self::Default if Self::mac_default() => t!("rune.textRendering.default.mac"),
            Self::Default => t!("rune.textRendering.default"),
            Self::WindfoilMac => t!("rune.textRendering.windfoil"),
            Self::WindfoilChromium => t!("rune.textRendering.windfoilChromium"),
            Self::Slug => t!("rune.textRendering.slug"),
            Self::WindfoilRgb => t!("rune.textRendering.windfoilRgb"),
            Self::ChromiumLike if cfg!(target_os = "windows") => t!("rune.textRendering.chromium.windows"),
            Self::ChromiumLike => t!("rune.textRendering.chromium"),
            Self::ClearType => t!("rune.textRendering.cleartype"),
            Self::RetinaLike => t!("rune.textRendering.retina"),
            Self::HintedGpu => t!("rune.textRendering.hintedGpu"),
            Self::First => t!("rune.textRendering.first"),
        }
    }

    pub fn default_mode() -> FontSmoothing {
        if Self::mac_default() { FontSmoothing::Off } else { FontSmoothing::default() }
    }

    fn mac_default() -> bool {
        FontSmoothing::default() == FontSmoothing::On
    }

    pub fn mode(self) -> Option<FontSmoothing> {
        Some(match self {
            Self::Default => Self::default_mode(),
            Self::WindfoilMac => FontSmoothing::Windfoil,
            Self::WindfoilChromium => FontSmoothing::WindfoilChromium,
            Self::Slug => FontSmoothing::Slug,
            Self::ChromiumLike if cfg!(target_os = "windows") => FontSmoothing::DirectWrite,
            Self::ChromiumLike => FontSmoothing::Hinted,
            Self::RetinaLike => FontSmoothing::On,
            Self::HintedGpu => FontSmoothing::HintedGpu,
            Self::WindfoilRgb => FontSmoothing::WindfoilRgb,
            Self::ClearType => FontSmoothing::ClearType,
            Self::First => FontSmoothing::Off,
        })
    }

    pub fn support(self) -> SmoothingSupport {
        match self.mode() {
            Some(FontSmoothing::ClearType) if !cfg!(target_os = "windows") => {
                SmoothingSupport::No(opencode_i18n::t!("rune.textRendering.reason.windowsOnly"))
            }
            Some(mode) => mode.support(),
            None => SmoothingSupport::No(""),
        }
    }

    pub fn cycle(self) -> TextRenderer {
        let at = Self::ALL.iter().position(|r| *r == self).unwrap_or(0);
        (1..Self::ALL.len())
            .map(|i| Self::ALL[(at + i) % Self::ALL.len()])
            .find(|r| !matches!(r.support(), SmoothingSupport::No(_)))
            .unwrap_or(self)
    }
}

pub const TERMINAL_FONTS: [&str; 4] = ["Commit Mono", "IBM Plex Mono", "SF Mono", "OpenMono"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Font {
    pub name: &'static str,
    pub family: &'static str,
}

const fn font(name: &'static str, family: &'static str) -> Font {
    Font { name, family }
}

pub const UI_FONTS: [Font; 4] = [
    font("Inter", "Inter"),
    font("SF Pro", "System Font, Inter"),
    font("OpenMono", "OpenMono, Inter"),
    font("Commit Mono", "CommitMono, Inter"),
];

pub const CODE_FONTS: [Font; 3] = [
    font("OpenMono", "OpenMono, OpenMono Icons"),
    font("Commit Mono", "CommitMono, OpenMono, OpenMono Icons"),
    font("SF Mono", "ui-monospace, OpenMono, OpenMono Icons"),
];

pub fn font_index(fonts: &[Font], name: Option<&str>) -> usize {
    fonts.iter().position(|f| Some(f.name) == name).unwrap_or(0)
}

pub fn custom_name(fonts: &[Font], name: Option<&str>) -> String {
    let name = name.map(str::trim).unwrap_or("");
    if fonts.iter().any(|f| f.name == name) { String::new() } else { name.to_owned() }
}

pub fn css_family(name: &str) -> String {
    if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
        return name.to_owned();
    }
    format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TerminalMarkShell {
    Pwsh,
    PowerShell,
    Cmd,
    GitBash,
    Wsl,
}

impl TerminalMarkShell {
    pub const ALL: [Self; 5] = [Self::Pwsh, Self::PowerShell, Self::Cmd, Self::GitBash, Self::Wsl];

    pub fn id(self) -> &'static str {
        match self {
            Self::Pwsh => "pwsh",
            Self::PowerShell => "powershell",
            Self::Cmd => "cmd",
            Self::GitBash => "gitbash",
            Self::Wsl => "wsl",
        }
    }

    pub fn setting_key(self) -> &'static str {
        match self {
            Self::Pwsh => "terminal-marks-pwsh",
            Self::PowerShell => "terminal-marks-powershell",
            Self::Cmd => "terminal-marks-cmd",
            Self::GitBash => "terminal-marks-gitbash",
            Self::Wsl => "terminal-marks-wsl",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pwsh => "PowerShell 7",
            Self::PowerShell => "Windows PowerShell",
            Self::Cmd => "cmd",
            Self::GitBash => "Git Bash",
            Self::Wsl => "WSL",
        }
    }
}