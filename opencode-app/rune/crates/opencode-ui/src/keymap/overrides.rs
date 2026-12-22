
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};

use rune::Keybind;

use super::sequence::{self, Bound};
use super::{Bind, all};

const RENAMES: [(&str, &str); 10] = [
    ("session.stop", "prompt.stop"),
    ("new", "session.new"),
    ("reload", "config.reload"),
    ("compact", "session.compact"),
    ("copy-project", "project.copyID"),
    ("copy-session", "session.copyID"),
    ("export", "session.export"),
    ("undo", "session.undo"),
    ("redo", "session.redo"),
    ("fork", "session.fork"),
];

static TABLE: RwLock<Vec<Option<&'static Keybind>>> = RwLock::new(Vec::new());
static COMMANDS: RwLock<Vec<(String, &'static Keybind)>> = RwLock::new(Vec::new());
static CHORDS: RwLock<Vec<Bound>> = RwLock::new(Vec::new());
static PARSED: Mutex<Option<HashMap<String, &'static Keybind>>> = Mutex::new(None);
static ON_CHANGED: RwLock<Option<fn()>> = RwLock::new(None);
static VERSION: AtomicU64 = AtomicU64::new(0);

pub fn version() -> u64 {
    VERSION.load(Ordering::Acquire)
}

fn parse(spec: &str) -> Option<&'static Keybind> {
    let mut cache = PARSED.lock().unwrap_or_else(|e| e.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    if let Some(k) = cache.get(spec) {
        return Some(k);
    }
    let k: &'static Keybind = Box::leak(Box::new(sequence::parse(spec)?.keybind));
    cache.insert(spec.to_owned(), k);
    Some(k)
}

pub(super) fn view_bind(b: Bind) -> Option<super::base::Bind> {
    use super::base::Bind as V;
    Some(match b {
        Bind::OpenProject => V::OpenProject,
        Bind::ZoomIn => V::ZoomIn,
        Bind::ZoomOut => V::ZoomOut,
        Bind::ZoomReset => V::ZoomReset,
        Bind::Model => V::Model,
        Bind::Agent => V::Agent,
        Bind::AgentBack => V::AgentBack,
        Bind::Variant => V::Variant,
        Bind::Attach => V::Attach,
        Bind::SubmitAnswer => V::QuestionAdvance,
        Bind::QuestionBack => V::QuestionBack,
        Bind::Stop => V::Stop,
        _ => return None,
    })
}

pub fn set_on_changed(hook: fn()) {
    *ON_CHANGED.write().unwrap_or_else(|e| e.into_inner()) = Some(hook);
}

pub fn clear_on_changed() {
    *ON_CHANGED.write().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn apply(map: &BTreeMap<String, String>) {
    let rows = all();
    let saved = |id: &str| map.get(id).or_else(|| RENAMES.iter().find(|(_, now)| *now == id).and_then(|(old, _)| map.get(*old)));
    let table: Vec<Option<&'static Keybind>> = rows.iter().map(|b| saved(b.id).and_then(|spec| parse(spec))).collect();
    for b in rows {
        if let Some(v) = view_bind(b.bind) {
            super::base::set_override(v, table[b.bind as usize]);
        }
    }
    let renamed = map
        .iter()
        .filter(|(id, _)| !rows.iter().any(|b| b.id == id.as_str()))
        .filter_map(|(id, spec)| match RENAMES.iter().find(|(old, _)| old == id).map(|(_, now)| *now) {
            Some(now) if map.contains_key(now) || rows.iter().any(|b| b.id == now) => None,
            Some(now) => Some((now.to_owned(), spec)),
            None => Some((id.clone(), spec)),
        });
    let commands: Vec<(String, &String)> = renamed.collect();
    let chords = rows
        .iter()
        .filter_map(|b| Some((b.id.to_owned(), saved(b.id)?)))
        .chain(commands.iter().cloned())
        .flat_map(|(id, spec)| {
            let chords = sequence::parse(spec).map(|p| p.chords).unwrap_or_default();
            chords.into_iter().map(move |(strokes, first)| Bound { id: id.clone(), strokes, first })
        })
        .collect();
    let commands = commands.into_iter().filter_map(|(id, spec)| Some((id, parse(spec)?))).collect();
    *TABLE.write().unwrap_or_else(|e| e.into_inner()) = table;
    *COMMANDS.write().unwrap_or_else(|e| e.into_inner()) = commands;
    *CHORDS.write().unwrap_or_else(|e| e.into_inner()) = chords;
    VERSION.fetch_add(1, Ordering::Release);
    let hook = *ON_CHANGED.read().unwrap_or_else(|e| e.into_inner());
    if let Some(on_changed) = hook {
        on_changed();
    }
}

pub fn get(b: Bind) -> Option<&'static Keybind> {
    TABLE.read().unwrap_or_else(|e| e.into_inner()).get(b as usize).copied().flatten()
}

pub fn command(id: &str) -> Option<&'static Keybind> {
    COMMANDS.read().unwrap_or_else(|e| e.into_inner()).iter().find(|(c, _)| c == id).map(|(_, k)| *k)
}

pub fn commands() -> Vec<(String, &'static Keybind)> {
    COMMANDS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn chords() -> Vec<Bound> {
    CHORDS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn has_chords() -> bool {
    !CHORDS.read().unwrap_or_else(|e| e.into_inner()).is_empty()
}

pub fn first_chord(id: &str) -> Option<Vec<rune::Chord>> {
    CHORDS.read().unwrap_or_else(|e| e.into_inner()).iter().find(|b| b.first && b.id == id).map(|b| b.strokes.clone())
}

pub fn spec(chord: rune::Chord) -> String {
    chord.to_string()
}