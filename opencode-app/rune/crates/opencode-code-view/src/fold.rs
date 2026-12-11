
use rune_kit::diff::{EXPAND_STEP, Expand};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reveal {
    Step(Expand),
    Around,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fold {
    Folded { top: u32, bottom: u32 },
    Expanding { top: u32, bottom: u32, how: Reveal },
    Expanded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FoldEvent {
    Reveal(Reveal),
    TextArrived,
    TextFailed,
    Fold,
    Unfold,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FoldEffect {
    FetchText,
}

#[derive(Clone, Copy, Debug)]
pub struct GapFacts {
    pub len: Option<u32>,
    pub has_text: bool,
    pub first: bool,
    pub last: bool,
}

impl Fold {
    pub fn initial(g: GapFacts) -> Fold {
        if g.has_text && g.len == Some(1) { Fold::Expanded } else { Fold::Folded { top: 0, bottom: 0 } }
    }

    pub fn shown(self, len: Option<u32>) -> (u32, u32) {
        match self {
            Fold::Folded { top, bottom } | Fold::Expanding { top, bottom, .. } => (top, bottom),
            Fold::Expanded => (len.unwrap_or(0), 0),
        }
    }

    pub fn hidden(self, len: Option<u32>) -> Option<u32> {
        let (top, bottom) = self.shown(len);
        len.map(|n| n.saturating_sub(top + bottom))
    }

    pub fn step(self, event: FoldEvent, g: GapFacts) -> (Fold, Option<FoldEffect>) {
        match (self, event) {
            (Fold::Folded { top, bottom }, FoldEvent::Reveal(how)) if !g.has_text => {
                (Fold::Expanding { top, bottom, how }, Some(FoldEffect::FetchText))
            }
            (Fold::Folded { top, bottom }, FoldEvent::Reveal(how)) => (open(top, bottom, how, g), None),
            (Fold::Expanding { top, bottom, how }, FoldEvent::TextArrived) if g.has_text => (open(top, bottom, how, g), None),
            (Fold::Expanding { top, bottom, .. }, FoldEvent::TextFailed) => (Fold::Folded { top, bottom }, None),
            (Fold::Folded { top: 0, bottom: 0 }, FoldEvent::TextArrived) => (Fold::initial(g), None),
            (_, FoldEvent::Fold) => (Fold::initial(g), None),
            (Fold::Folded { .. }, FoldEvent::Unfold) if g.has_text && g.len.is_some() => (Fold::Expanded, None),
            (state, _) => (state, None),
        }
    }
}

fn open(mut top: u32, mut bottom: u32, how: Reveal, g: GapFacts) -> Fold {
    let Some(len) = g.len else { return Fold::Folded { top, bottom } };
    let hidden = len.saturating_sub(top + bottom);
    let step = hidden.min(EXPAND_STEP);
    match how {
        Reveal::Step(Expand::All) => return Fold::Expanded,
        Reveal::Step(Expand::Up) if g.last => top += step,
        Reveal::Step(Expand::Up) => bottom += step,
        Reveal::Step(Expand::Down) => top += step,
        Reveal::Around if hidden <= 2 * EXPAND_STEP => return Fold::Expanded,
        Reveal::Around => {
            top += EXPAND_STEP;
            bottom += EXPAND_STEP;
        }
    }
    if top + bottom >= len { Fold::Expanded } else { Fold::Folded { top, bottom } }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExpandMode {
    #[default]
    Collapse,
    Expand,
}

impl ExpandMode {
    pub fn step(self, to: ExpandMode) -> (ExpandMode, Option<FoldEvent>) {
        match (self, to) {
            (from, to) if from == to => (from, None),
            (_, ExpandMode::Expand) => (to, Some(FoldEvent::Unfold)),
            (_, ExpandMode::Collapse) => (to, Some(FoldEvent::Fold)),
        }
    }
}