
use rune::{Key, KeyEvent, Tx};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Highlight {
    #[default]
    First,
    Chosen { key: String, by: Lit },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lit {
    Keys,
    Pointer,
}

pub enum HighlightEvent<'a> {
    QueryChanged,
    Keys(String),
    Pointer(String),
    Rows(&'a [&'a str]),
    Reset,
}

impl Highlight {
    pub fn step(&mut self, event: HighlightEvent<'_>) {
        *self = match (std::mem::take(self), event) {
            (_, HighlightEvent::QueryChanged | HighlightEvent::Reset) => Highlight::First,
            (_, HighlightEvent::Keys(key)) => Highlight::Chosen { key, by: Lit::Keys },
            (_, HighlightEvent::Pointer(key)) => Highlight::Chosen { key, by: Lit::Pointer },
            (Highlight::Chosen { key, by }, HighlightEvent::Rows(keys)) if keys.contains(&key.as_str()) => Highlight::Chosen { key, by },
            (_, HighlightEvent::Rows(_)) => Highlight::First,
        };
    }

    pub fn resolve<'a>(&self, keys: impl Iterator<Item = &'a str> + Clone) -> Option<String> {
        let chosen = match self {
            Highlight::Chosen { key, .. } => keys.clone().find(|k| k == key),
            Highlight::First => None,
        };
        chosen.or_else(|| keys.clone().next()).map(str::to_owned)
    }

    pub fn pointed(&self, key: &str) -> bool {
        matches!(self, Highlight::Chosen { key: k, by: Lit::Pointer } if k == key)
    }

    pub fn set(&mut self, key: String) {
        self.step(HighlightEvent::Keys(key));
    }

    pub fn clear(&mut self) {
        self.step(HighlightEvent::Reset);
    }
}

pub fn nav_step(ev: &KeyEvent, ctrl_alt: bool) -> Option<i64> {
    nav_step_with(ev, ctrl_alt, |b| b.matches(ev))
}

pub fn nav_step_tx(ev: &KeyEvent, ctrl_alt: bool, tx: &Tx) -> Option<i64> {
    nav_step_with(ev, ctrl_alt, |b| b.matches_tx(ev, tx))
}

fn nav_step_with(ev: &KeyEvent, ctrl_alt: bool, matches: impl Fn(crate::keymap::base::Bind) -> bool) -> Option<i64> {
    use crate::keymap::base::Bind;
    let hit = |b: Bind, alt: Bind| matches(b) || (ctrl_alt && matches(alt));
    let plain = !ev.mods.alt && !ev.mods.cmd && !ev.mods.shift;
    match &ev.key {
        Key::Down if plain => Some(1),
        Key::Up if plain => Some(-1),
        _ if hit(Bind::PopoverNext, Bind::PopoverNextAlt) => Some(1),
        _ if hit(Bind::PopoverPrev, Bind::PopoverPrevAlt) => Some(-1),
        _ => None,
    }
}

pub fn cycle(len: usize, at: Option<usize>, step: i64) -> usize {
    (at.unwrap_or(0) as i64 + step).rem_euclid(len as i64) as usize
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    Step(i64),
    Choose,
    Close,
    Leave,
}

pub fn nav(ev: &KeyEvent) -> Option<Nav> {
    nav_with(ev, nav_step(ev, false))
}

pub fn nav_tx(ev: &KeyEvent, tx: &Tx) -> Option<Nav> {
    nav_with(ev, nav_step_tx(ev, false, tx))
}

fn nav_with(ev: &KeyEvent, step: Option<i64>) -> Option<Nav> {
    if let Some(step) = step {
        return Some(Nav::Step(step));
    }
    match ev.key {
        Key::Enter => Some(Nav::Choose),
        Key::Escape => Some(Nav::Close),
        Key::Tab => Some(Nav::Leave),
        _ => None,
    }
}