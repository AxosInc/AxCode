
use rune::TextStyle;

pub(super) fn text_w(text: &str, style: TextStyle) -> f32 {
    rune::text::measure(text, &[], style, None).0
}

pub(super) fn steps(room: Option<f32>, last: usize, need: impl Fn(usize) -> f32) -> usize {
    let Some(room) = room else { return 0 };
    (0..=last).find(|&k| need(k) <= room + 0.5).unwrap_or(last)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Toolbar {
    pub chevrons: bool,
    pub compact: bool,
    pub effort: bool,
    pub agent: Agent,
    pub model_whole: bool,
    pub mic: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Agent {
    Name,
    Icon,
    Gone,
}

impl Toolbar {
    pub(crate) const FOLDS: usize = 7;

    pub(crate) fn after(k: usize) -> Self {
        Toolbar {
            chevrons: k < 1,
            compact: k < 2,
            effort: k < 3,
            agent: match k { 0..=3 => Agent::Name, 4..=6 => Agent::Icon, _ => Agent::Gone },
            model_whole: k < 5,
            mic: k < 6,
        }
    }
}

pub(super) const MODEL_FLOOR: f32 = 72.0;
