
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OverlayKind {
    Dialog,
    Popover,
    Sheet,
    Menu,
    Toast,
    Inline,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlayEntry {
    pub id: &'static str,
    pub kind: OverlayKind,
    pub return_focus: Option<String>,
    pub dismiss_on_escape: bool,
}

impl OverlayEntry {
    pub const fn new(id: &'static str, kind: OverlayKind) -> Self {
        Self { id, kind, return_focus: None, dismiss_on_escape: true }
    }

    pub fn with_return_focus(mut self, focus: impl Into<String>) -> Self {
        self.return_focus = Some(focus.into());
        self
    }

    pub const fn with_dismiss_on_escape(mut self, dismiss: bool) -> Self {
        self.dismiss_on_escape = dismiss;
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum OverlayState {
    #[default]
    Empty,
    Active(Vec<OverlayEntry>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OverlayEvent {
    Push(OverlayEntry),
    Close(&'static str),
    Escape,
    ClearKind(OverlayKind),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OverlayEffect {
    Dismissed {
        id: &'static str,
        restore_focus: Option<String>,
    },
    None,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OverlayStack {
    state: OverlayState,
}

impl OverlayStack {
    pub const fn new() -> Self {
        Self { state: OverlayState::Empty }
    }

    pub fn state(&self) -> &OverlayState {
        &self.state
    }

    pub fn entries(&self) -> &[OverlayEntry] {
        match &self.state {
            OverlayState::Empty => &[],
            OverlayState::Active(entries) => entries.as_slice(),
        }
    }

    pub fn top(&self) -> Option<&OverlayEntry> {
        self.entries().last()
    }

    pub fn contains(&self, id: &str) -> bool {
        self.entries().iter().any(|entry| entry.id == id)
    }

    pub fn has_kind(&self, kind: OverlayKind) -> bool {
        self.entries().iter().any(|entry| entry.kind == kind)
    }

    pub fn len(&self) -> usize {
        self.entries().len()
    }

    pub fn is_empty(&self) -> bool {
        matches!(self.state, OverlayState::Empty)
    }

    pub fn step(&mut self, event: OverlayEvent) -> Vec<OverlayEffect> {
        step(self, event)
    }
}

pub fn step(stack: &mut OverlayStack, event: OverlayEvent) -> Vec<OverlayEffect> {
    match event {
        OverlayEvent::Push(entry) => {
            match &mut stack.state {
                OverlayState::Empty => {
                    stack.state = OverlayState::Active(vec![entry]);
                }
                OverlayState::Active(entries) => {
                    entries.retain(|existing| existing.id != entry.id);
                    entries.push(entry);
                }
            }
            Vec::new()
        }
        OverlayEvent::Close(id) => {
            let OverlayState::Active(entries) = &mut stack.state else {
                return Vec::new();
            };
            let Some(index) = entries.iter().rposition(|entry| entry.id == id) else {
                return Vec::new();
            };
            let removed = entries.remove(index);
            if entries.is_empty() {
                stack.state = OverlayState::Empty;
            }
            vec![OverlayEffect::Dismissed { id: removed.id, restore_focus: removed.return_focus }]
        }
        OverlayEvent::Escape => {
            let OverlayState::Active(entries) = &mut stack.state else {
                return Vec::new();
            };
            if !entries.last().is_some_and(|top| top.dismiss_on_escape) {
                return Vec::new();
            }
            let Some(removed) = entries.pop() else {
                stack.state = OverlayState::Empty;
                return Vec::new();
            };
            if entries.is_empty() {
                stack.state = OverlayState::Empty;
            }
            vec![OverlayEffect::Dismissed { id: removed.id, restore_focus: removed.return_focus }]
        }
        OverlayEvent::ClearKind(kind) => {
            let OverlayState::Active(entries) = &mut stack.state else {
                return Vec::new();
            };
            let mut effects = Vec::new();
            let mut kept = Vec::with_capacity(entries.len());
            for entry in entries.drain(..) {
                if entry.kind == kind {
                    effects.push(OverlayEffect::Dismissed {
                        id: entry.id,
                        restore_focus: entry.return_focus,
                    });
                } else {
                    kept.push(entry);
                }
            }
            effects.reverse();
            if kept.is_empty() {
                stack.state = OverlayState::Empty;
            } else {
                *entries = kept;
            }
            effects
        }
    }
}