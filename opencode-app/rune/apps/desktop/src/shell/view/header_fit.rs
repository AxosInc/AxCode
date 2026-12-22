
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum HeaderFit {
    Full,
    WorktreeHidden,
    ProjectHidden,
    Compact {
        expanded: Option<f32>,
        saved: f32,
    },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Measured {
    pub location: f32,
    pub title_box: f32,
    pub title: f32,
    pub project: f32,
    pub worktree: Option<f32>,
    pub limit: f32,
    pub actions: f32,
}

impl HeaderFit {
    pub(crate) fn collapse(self) -> u8 {
        match self {
            Self::Full => 0,
            Self::WorktreeHidden => 1,
            _ => 2,
        }
    }

    pub(crate) fn compact(self) -> bool {
        matches!(self, Self::Compact { .. })
    }

    pub(crate) fn settled(self, actions: f32) -> Self {
        match self {
            Self::Compact { expanded: Some(e), .. } => Self::Compact { expanded: None, saved: (e - actions).max(0.0) },
            other => other,
        }
    }

    pub(crate) fn measured(self, m: Measured) -> Self {
        let collapse = self.collapse();
        let worktree = m.worktree.unwrap_or(0.0);
        let expanded = m.location + if collapse >= 1 { worktree } else { 0.0 } + if collapse >= 2 { m.project } else { 0.0 };
        let saved = match self {
            Self::Compact { expanded: None, saved } => saved,
            Self::Compact { expanded: Some(e), .. } => (e - m.actions).max(0.0),
            _ => 0.0,
        };
        let available = m.location + m.title_box - m.title - saved;
        if expanded.min(m.limit) <= available {
            return Self::Full;
        }
        if m.worktree.is_some() && (expanded - worktree).min(m.limit) <= available {
            return Self::WorktreeHidden;
        }
        if (expanded - worktree - m.project).min(m.limit) <= available {
            return Self::ProjectHidden;
        }
        match self {
            Self::Compact { .. } => Self::Compact { expanded: None, saved },
            _ => Self::Compact { expanded: Some(m.actions), saved: 0.0 },
        }
    }
}