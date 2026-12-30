//! Session execution mode shared by settings and the desktop shell.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SessionMode {
    #[default]
    Build,
    Plan,
    Auto,
}

impl SessionMode {
    pub const ALL: [SessionMode; 3] = [SessionMode::Build, SessionMode::Plan, SessionMode::Auto];

    pub fn name(self) -> &'static str {
        match self {
            SessionMode::Build => "build",
            SessionMode::Plan => "plan",
            SessionMode::Auto => "auto",
        }
    }

    pub fn parse(name: Option<&str>) -> Self {
        Self::ALL.into_iter().find(|m| Some(m.name()) == name).unwrap_or_default()
    }

    pub fn index(self) -> f32 {
        match self {
            SessionMode::Build => 0.0,
            SessionMode::Plan => 1.0,
            SessionMode::Auto => 2.0,
        }
    }
}
