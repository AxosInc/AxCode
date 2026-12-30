
pub trait Choice: Copy + PartialEq + Default + 'static {
    const ALL: &'static [Self];
    fn name(self) -> &'static str;
    fn label(self) -> &'static str;

    fn parse(name: Option<&str>) -> Self {
        Self::ALL.iter().copied().find(|c| Some(c.name()) == name).unwrap_or_default()
    }
}

#[macro_export]
macro_rules! choice {
    ($(#[$doc:meta])* $ty:ident { $($(#[$vdoc:meta])* $v:ident => $name:literal, $label:literal),+ $(,)? } default $d:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $ty {
            $($(#[$vdoc])* $v,)+
        }

        impl Default for $ty {
            fn default() -> Self { $ty::$d }
        }

        impl $crate::prefs::Choice for $ty {
            const ALL: &'static [Self] = &[$($ty::$v),+];
            fn name(self) -> &'static str { match self { $($ty::$v => $name),+ } }
            fn label(self) -> &'static str { match self { $($ty::$v => opencode_i18n::t!($label)),+ } }
        }
    };
}
pub use crate::choice;

choice! {
    StartIn { Project => "project", "rune.settings.newSession.startIn.project", Directory => "directory", "rune.settings.newSession.startIn.directory" } default Project
}

choice! {
    Worktree { Default => "default", "rune.settings.newSession.worktree.default", New => "new", "rune.settings.newSession.worktree.new", LastUsed => "last-used", "rune.settings.newSession.worktree.lastUsed" } default Default
}

impl crate::prefs::Choice for opencode_runtime::SessionMode {
    const ALL: &'static [Self] = &[
        opencode_runtime::SessionMode::Build,
        opencode_runtime::SessionMode::Plan,
        opencode_runtime::SessionMode::Auto,
    ];
    fn name(self) -> &'static str { opencode_runtime::SessionMode::name(self) }
    fn label(self) -> &'static str {
        match self {
            opencode_runtime::SessionMode::Build => opencode_i18n::t!("settings.general.row.defaultMode.build"),
            opencode_runtime::SessionMode::Plan => opencode_i18n::t!("settings.general.row.defaultMode.plan"),
            opencode_runtime::SessionMode::Auto => opencode_i18n::t!("settings.general.row.defaultMode.auto"),
        }
    }
}

impl Worktree {
    pub fn migrate(old: Option<&str>) -> Worktree {
        match old {
            Some("new") => Worktree::New,
            _ => Worktree::Default,
        }
    }
}

choice! {
    SubagentSidebar { Inline => "inline", "settings.general.row.subagentSidebar.inline", Pane => "pane", "settings.general.row.subagentSidebar.pane" } default Inline
}

choice! {
    FollowUp { Queue => "queue", "settings.general.row.followUpBehavior.queue", Steer => "steer", "settings.general.row.followUpBehavior.steer" } default Steer
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum QuestionSubmitKey {
    #[default]
    Enter,
    ModEnter,
}

impl QuestionSubmitKey {
    pub const ALL: [QuestionSubmitKey; 2] = [QuestionSubmitKey::Enter, QuestionSubmitKey::ModEnter];

    pub fn name(self) -> &'static str {
        match self {
            QuestionSubmitKey::Enter => "enter",
            QuestionSubmitKey::ModEnter => "mod+enter",
        }
    }

    pub fn parse(name: Option<&str>) -> Self {
        Self::ALL.into_iter().find(|c| Some(c.name()) == name).unwrap_or_default()
    }

    pub fn other(self) -> &'static str {
        match self {
            QuestionSubmitKey::Enter => "shift+enter",
            QuestionSubmitKey::ModEnter => "enter",
        }
    }
}

choice! {
    TimelineWidth { Focused => "focused", "settings.timeline.row.width.focused", Comfortable => "comfortable", "settings.timeline.row.width.comfortable", Wide => "wide", "settings.timeline.row.width.wide" } default Comfortable
}

impl TimelineWidth {
    pub fn width(self) -> opencode_ui::style::Width {
        match self {
            TimelineWidth::Focused => opencode_ui::style::Width::Focused,
            TimelineWidth::Comfortable => opencode_ui::style::Width::Comfortable,
            TimelineWidth::Wide => opencode_ui::style::Width::Wide,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FileLinks {
    #[default]
    SidePanel,
    FileManager,
}

impl Choice for FileLinks {
    const ALL: &'static [Self] = &[FileLinks::SidePanel, FileLinks::FileManager];

    fn name(self) -> &'static str {
        match self {
            FileLinks::SidePanel => "side-panel",
            FileLinks::FileManager => "file-manager",
        }
    }

    fn label(self) -> &'static str {
        match self {
            FileLinks::SidePanel => opencode_i18n::t!("rune.settings.timeline.row.fileLinks.sidePanel"),
            FileLinks::FileManager if cfg!(target_os = "macos") => opencode_i18n::t!("session.header.reveal.finder"),
            FileLinks::FileManager if cfg!(windows) => opencode_i18n::t!("session.header.reveal.fileExplorer"),
            FileLinks::FileManager => opencode_i18n::t!("session.header.reveal.containingFolder"),
        }
    }
}

choice! {
    BackgroundActivity { Off => "off", "settings.timeline.row.backgroundActivity.off", Left => "left", "settings.timeline.row.backgroundActivity.left", Center => "center", "settings.timeline.row.backgroundActivity.center", Right => "right", "settings.timeline.row.backgroundActivity.right" } default Left
}

choice! {
    Organize { List => "list", "settings.experimental.sidebarOrganize.list", Projects => "projects", "home.projects", Customize => "customize", "settings.experimental.sidebarOrganize.customize", Recent => "recent", "settings.experimental.sidebarOrganize.recent", Consolidated => "consolidated", "settings.experimental.sidebarOrganize.consolidated" } default List
}

impl Organize {
    pub fn options() -> &'static [Organize] {
        let channel = crate::build_channel();
        if !cfg!(target_arch = "wasm32") && (matches!(channel, "local" | "dev") || channel.starts_with("pr-")) {
            &[Organize::List, Organize::Customize, Organize::Recent, Organize::Consolidated]
        } else {
            &[Organize::List, Organize::Customize]
        }
    }

    pub fn effective(self) -> Organize {
        if self == Organize::Projects {
            return if Organize::options().contains(&Organize::Consolidated) {
                Organize::Consolidated
            } else {
                Organize::Customize
            };
        }
        if Organize::options().contains(&self) { self } else { Organize::default() }
    }
}

choice! {
    Navigation { Tabs => "tabs", "settings.general.row.navigation.tabs", List => "list", "settings.general.row.navigation.list" } default Tabs
}

choice! {
    TabGrouping { None => "none", "settings.general.row.tabGrouping.none", Project => "project", "settings.general.row.tabGrouping.project", Server => "server", "settings.general.row.tabGrouping.server" } default None
}

pub fn question_composer_available() -> bool {
    let channel = crate::build_channel();
    matches!(channel, "local" | "dev") || channel.starts_with("pr-")
}

impl crate::Settings {
    pub fn question_composer_with_default(&self, default: bool) -> bool {
        question_composer_available() && self.question_composer.unwrap_or(default)
    }

    pub fn question_composer(&self) -> bool {
        self.question_composer_with_default(true)
    }

    pub fn smooth_timeline(&self) -> bool {
        self.smooth_timeline.unwrap_or(false)
    }

    pub fn readability(&self) -> bool {
        self.readability.unwrap_or(false)
    }

    pub fn new_code_mode_timeline(&self) -> bool {
        self.new_code_mode_timeline.unwrap_or(false)
    }
}

pub const SOUNDS: &[(&str, opencode_i18n::Key)] = &[
    ("alert-01", opencode_i18n::key!("sound.option.alert01")), ("alert-02", opencode_i18n::key!("sound.option.alert02")), ("alert-03", opencode_i18n::key!("sound.option.alert03")), ("alert-04", opencode_i18n::key!("sound.option.alert04")), ("alert-05", opencode_i18n::key!("sound.option.alert05")),
    ("alert-06", opencode_i18n::key!("sound.option.alert06")), ("alert-07", opencode_i18n::key!("sound.option.alert07")), ("alert-08", opencode_i18n::key!("sound.option.alert08")), ("alert-09", opencode_i18n::key!("sound.option.alert09")), ("alert-10", opencode_i18n::key!("sound.option.alert10")),
    ("bip-bop-01", opencode_i18n::key!("sound.option.bipbop01")), ("bip-bop-02", opencode_i18n::key!("sound.option.bipbop02")), ("bip-bop-03", opencode_i18n::key!("sound.option.bipbop03")), ("bip-bop-04", opencode_i18n::key!("sound.option.bipbop04")), ("bip-bop-05", opencode_i18n::key!("sound.option.bipbop05")),
    ("bip-bop-06", opencode_i18n::key!("sound.option.bipbop06")), ("bip-bop-07", opencode_i18n::key!("sound.option.bipbop07")), ("bip-bop-08", opencode_i18n::key!("sound.option.bipbop08")), ("bip-bop-09", opencode_i18n::key!("sound.option.bipbop09")), ("bip-bop-10", opencode_i18n::key!("sound.option.bipbop10")),
    ("staplebops-01", opencode_i18n::key!("sound.option.staplebops01")), ("staplebops-02", opencode_i18n::key!("sound.option.staplebops02")), ("staplebops-03", opencode_i18n::key!("sound.option.staplebops03")), ("staplebops-04", opencode_i18n::key!("sound.option.staplebops04")),
    ("staplebops-05", opencode_i18n::key!("sound.option.staplebops05")), ("staplebops-06", opencode_i18n::key!("sound.option.staplebops06")), ("staplebops-07", opencode_i18n::key!("sound.option.staplebops07")),
    ("nope-01", opencode_i18n::key!("sound.option.nope01")), ("nope-02", opencode_i18n::key!("sound.option.nope02")), ("nope-03", opencode_i18n::key!("sound.option.nope03")), ("nope-04", opencode_i18n::key!("sound.option.nope04")), ("nope-05", opencode_i18n::key!("sound.option.nope05")), ("nope-06", opencode_i18n::key!("sound.option.nope06")),
    ("nope-07", opencode_i18n::key!("sound.option.nope07")), ("nope-08", opencode_i18n::key!("sound.option.nope08")), ("nope-09", opencode_i18n::key!("sound.option.nope09")), ("nope-10", opencode_i18n::key!("sound.option.nope10")), ("nope-11", opencode_i18n::key!("sound.option.nope11")), ("nope-12", opencode_i18n::key!("sound.option.nope12")),
    ("yup-01", opencode_i18n::key!("sound.option.yup01")), ("yup-02", opencode_i18n::key!("sound.option.yup02")), ("yup-03", opencode_i18n::key!("sound.option.yup03")), ("yup-04", opencode_i18n::key!("sound.option.yup04")), ("yup-05", opencode_i18n::key!("sound.option.yup05")), ("yup-06", opencode_i18n::key!("sound.option.yup06")),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sounds {
    pub agent: Option<String>,
    pub permissions: Option<String>,
    pub questions: Option<String>,
    pub errors: Option<String>,
    pub interface: bool,
}

impl Default for Sounds {
    fn default() -> Self {
        let on = |id: &str| Some(id.to_owned());
        Sounds {
            agent: on("staplebops-01"),
            permissions: on("staplebops-02"),
            questions: on("staplebops-05"),
            errors: on("nope-03"),
            interface: true,
        }
    }
}

impl Sounds {
    pub fn to_json(&self) -> serde_json::Value {
        let pair = |s: &Option<String>, d: &str| (s.is_some(), s.clone().unwrap_or_else(|| d.to_owned()));
        let d = Sounds::default();
        let (ae, a) = pair(&self.agent, d.agent.as_deref().unwrap_or_default());
        let (pe, p) = pair(&self.permissions, d.permissions.as_deref().unwrap_or_default());
        let (qe, q) = pair(&self.questions, d.questions.as_deref().unwrap_or_default());
        let (ee, e) = pair(&self.errors, d.errors.as_deref().unwrap_or_default());
        serde_json::json!({
            "agentEnabled": ae, "agent": a, "permissionsEnabled": pe, "permissions": p,
            "questionsEnabled": qe, "questions": q, "errorsEnabled": ee, "errors": e, "interfaceEnabled": self.interface,
        })
    }

    pub fn from_json(v: &serde_json::Value) -> Sounds {
        let d = Sounds::default();
        let read = |kind: &str, d: &Option<String>| {
            let on = v[format!("{kind}Enabled")].as_bool().unwrap_or(true);
            on.then(|| v[kind].as_str().filter(|id| SOUNDS.iter().any(|(s, _)| s == id)).map(str::to_owned).or_else(|| d.clone())).flatten()
        };
        Sounds {
            agent: read("agent", &d.agent),
            permissions: read("permissions", &d.permissions),
            questions: read("questions", &d.questions),
            errors: read("errors", &d.errors),
            interface: v["interfaceEnabled"].as_bool().unwrap_or(true),
        }
    }
}

choice! {
    TitlebarPosition { Top => "top", "settings.general.row.mobileTitlebarBottom.title", Bottom => "bottom", "settings.general.row.mobileTitlebarBottom.title" } default Top
}