
use std::cell::RefCell;

use rune::{Chord, ChordKey, ChordMod, KeyPlatform, Keybind};

pub const MAX_STROKES: usize = 4;

pub fn strokes(combo: &str) -> Option<Vec<Chord>> {
    if let Ok(chord) = combo.parse::<Chord>() {
        return Some(vec![chord]);
    }
    let strokes: Vec<Chord> = combo.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
    (!strokes.is_empty()).then_some(strokes)
}

pub struct Parsed {
    pub keybind: Keybind,
    pub chords: Vec<(Vec<Chord>, bool)>,
}

pub fn parse(spec: &str) -> Option<Parsed> {
    let spec = spec.trim();
    if spec.is_empty() || spec.eq_ignore_ascii_case("none") {
        return Some(Parsed { keybind: Keybind::default(), chords: Vec::new() });
    }
    let mut singles = Vec::new();
    let mut chords = Vec::new();
    for (at, combo) in spec.split(',').enumerate() {
        let mut strokes = strokes(combo)?;
        if strokes.len() == 1 {
            singles.push(strokes.remove(0));
        } else {
            chords.push((strokes, at == 0));
        }
    }
    Some(Parsed { keybind: Keybind::from(singles.as_slice()), chords })
}

pub fn spec(strokes: &[Chord]) -> String {
    strokes.iter().map(Chord::to_string).collect::<Vec<_>>().join(" ")
}

pub fn label(strokes: &[Chord]) -> String {
    strokes.iter().map(|c| super::label(*c)).collect::<Vec<_>>().join(" ")
}

pub fn caps(strokes: &[Chord]) -> Vec<String> {
    match strokes {
        [one] => super::caps(*one),
        many => many.iter().map(|c| super::label(*c)).collect(),
    }
}

pub fn clashes(a: &[Chord], b: &[Chord]) -> bool {
    let platform = KeyPlatform::current();
    a.iter().zip(b).all(|(x, y)| x.same_keys(y, platform))
}

pub fn types_character(first: Chord) -> bool {
    let held = first.mods_on(KeyPlatform::current());
    !held.iter().any(|m| matches!(m, ChordMod::Primary | ChordMod::Ctrl | ChordMod::Alt | ChordMod::Super)) && first.key() != ChordKey::Tab
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bound {
    pub id: String,
    pub strokes: Vec<Chord>,
    pub first: bool,
}

pub fn all() -> Vec<Bound> {
    super::overrides::chords()
}

pub fn any() -> bool {
    super::overrides::has_chords()
}

pub fn first(id: &str) -> Option<Vec<Chord>> {
    super::overrides::first_chord(id)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Pending {
    #[default]
    Idle,
    Held(Vec<Chord>),
}

impl Pending {
    pub fn strokes(&self) -> &[Chord] {
        match self {
            Self::Idle => &[],
            Self::Held(strokes) => strokes,
        }
    }
}

pub enum Stroke<'a> {
    Escape,
    Backspace,
    Key { is: &'a dyn Fn(&Chord) -> bool, editing: bool },
    Blocked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Passed { ended: bool },
    Held,
    Run(String),
}

pub fn step(state: &mut Pending, bound: &[Bound], key: Stroke<'_>) -> Outcome {
    let platform = KeyPlatform::current();
    let held = state.strokes().to_vec();
    match key {
        Stroke::Blocked => Outcome::Passed { ended: std::mem::take(state) != Pending::Idle },
        Stroke::Escape | Stroke::Backspace if held.is_empty() => Outcome::Passed { ended: false },
        Stroke::Escape => {
            *state = Pending::Idle;
            Outcome::Held
        }
        Stroke::Backspace => {
            *state = if held.len() > 1 { Pending::Held(held[..held.len() - 1].to_vec()) } else { Pending::Idle };
            Outcome::Held
        }
        Stroke::Key { is, editing } => {
            let next: Vec<&Bound> = bound
                .iter()
                .filter(|b| b.strokes.len() > held.len() && held.iter().zip(&b.strokes).all(|(x, y)| x.same_keys(y, platform)))
                .filter(|b| !(held.is_empty() && editing && types_character(b.strokes[0])))
                .filter(|b| is(&b.strokes[held.len()]))
                .collect();
            let Some(first) = next.first() else {
                return Outcome::Passed { ended: std::mem::take(state) != Pending::Idle };
            };
            if let Some(done) = next.iter().find(|b| b.strokes.len() == held.len() + 1) {
                *state = Pending::Idle;
                return Outcome::Run(done.id.clone());
            }
            let mut strokes = held;
            strokes.push(first.strokes[strokes.len()]);
            *state = Pending::Held(strokes);
            Outcome::Held
        }
    }
}

pub fn continuations(state: &Pending, bound: &[Bound]) -> Vec<(Chord, Option<String>)> {
    let platform = KeyPlatform::current();
    let held = state.strokes();
    let mut out: Vec<(Chord, Option<String>)> = Vec::new();
    if held.is_empty() {
        return out;
    }
    for b in bound.iter().filter(|b| b.strokes.len() > held.len() && held.iter().zip(&b.strokes).all(|(x, y)| x.same_keys(y, platform))) {
        let stroke = b.strokes[held.len()];
        let ends = b.strokes.len() == held.len() + 1;
        match out.iter_mut().find(|(c, _)| c.same_keys(&stroke, platform)) {
            Some((_, command)) if !ends => *command = None,
            Some(_) => {}
            None => out.push((stroke, ends.then(|| b.id.clone()))),
        }
    }
    out
}

thread_local! {
    static FIRED: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn with_fired<R>(id: &str, f: impl FnOnce() -> R) -> R {
    let before = FIRED.with(|fired| fired.replace(Some(id.to_owned())));
    let out = f();
    FIRED.with(|fired| *fired.borrow_mut() = before);
    out
}

pub fn fired_is(id: &str) -> Option<bool> {
    FIRED.with(|fired| fired.borrow().as_deref().map(|f| f == id))
}