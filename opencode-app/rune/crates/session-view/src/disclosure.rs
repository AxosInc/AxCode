
use std::collections::HashMap;

use rune::machine::Effects;
use rune::{El, Spring, Transition, Tx, el};
use rune_knobs::{Group, Knob, Knobs};

use crate::TimelineHost;

pub const FOLD_SPEED: Knob = Knob::new("Fold speed", 0.08, 0.5, 0.20).step(0.01).about("Seconds a tool group takes to fold");

pub const FOLD_FEATHER: Knob = Knob::new("Fold edge", 0.0, 64.0, 24.0).step(1.0).about("Points the moving edge fades over");

pub const FOLD_MOTION: Knob = Knob::choice("Timeline disclosures", &["0.20 s spring", "Instant"], 0)
    .about("Spring for opening and closing timeline blocks")
    .hints(&["Smooth 0.20 s height spring", "Instant snap (no fold)"]);

pub const FOLD_TRAVEL_CAP: Knob = Knob::new("End sweep cap", 160.0, 900.0, 320.0).step(20.0)
    .about("Max pinned-end travel before anchoring header");

pub const GROUP: Group = Group::new("Tool groups", "tool-groups", &[FOLD_SPEED, FOLD_FEATHER, FOLD_MOTION, FOLD_TRAVEL_CAP]).under("Timeline");

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Disclosure {
    Open,
    Shut,
    Shutting { until: f64, default_open: bool },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Open,
    Shut { default_open: bool },
    Fold { until: f64, default_open: bool },
    Forget,
    Tick { now: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    WakeAt(f64),
}

#[derive(Clone, Debug, Default)]
pub struct Disclosures(HashMap<String, Disclosure>);

impl Disclosures {
    pub fn step(&mut self, key: &str, event: Event) -> Effects<Effect> {
        match event {
            Event::Open => {
                self.0.insert(key.to_owned(), Disclosure::Open);
                Effects::none()
            }
            Event::Shut { default_open: true } => {
                self.0.insert(key.to_owned(), Disclosure::Shut);
                Effects::none()
            }
            Event::Shut { default_open: false } | Event::Forget => {
                self.0.remove(key);
                Effects::none()
            }
            Event::Fold { until, default_open } => {
                self.0.insert(key.to_owned(), Disclosure::Shutting { until, default_open });
                Effects::one(Effect::WakeAt(until))
            }
            Event::Tick { now } => {
                let landed: Vec<(String, bool)> = self
                    .0
                    .iter()
                    .filter_map(|(k, d)| match d {
                        Disclosure::Shutting { until, default_open } if *until <= now + 1e-9 => Some((k.clone(), *default_open)),
                        _ => None,
                    })
                    .collect();
                for (k, default_open) in landed {
                    if default_open {
                        self.0.insert(k, Disclosure::Shut);
                    } else {
                        self.0.remove(&k);
                    }
                }
                self.next_due().map_or(Effects::none(), |due| Effects::one(Effect::WakeAt(due)))
            }
        }
    }

    pub fn get(&self, key: &str) -> Option<Disclosure> {
        self.0.get(key).copied()
    }

    pub fn contains(&self, key: &str) -> bool {
        self.get(key) == Some(Disclosure::Open)
    }

    pub fn stamp(&self, prefix: &str) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        self.0.iter().filter(|(key, _)| key.starts_with(prefix)).fold(0, |sum, (key, state)| {
            let mut h = DefaultHasher::new();
            (key, std::mem::discriminant(state)).hash(&mut h);
            sum.wrapping_add(h.finish())
        })
    }

    pub fn insert(&mut self, key: String) -> bool {
        let was = self.contains(&key);
        self.step(&key, Event::Open);
        !was
    }

    pub fn remove(&mut self, key: &str) -> bool {
        let was = self.contains(key);
        self.step(key, Event::Forget);
        was
    }

    pub fn iter(&self) -> impl Iterator<Item = &String> {
        self.0.iter().filter(|(_, d)| **d == Disclosure::Open).map(|(k, _)| k)
    }

    pub fn len(&self) -> usize {
        self.iter().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn touched(&self) -> impl Iterator<Item = (&String, bool)> {
        self.0.iter().map(|(k, d)| (k, *d == Disclosure::Open))
    }

    pub fn restore(&mut self, touched: impl IntoIterator<Item = (String, bool)>) {
        for (k, open) in touched {
            self.0.entry(k).or_insert(if open { Disclosure::Open } else { Disclosure::Shut });
        }
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&String) -> bool) {
        self.0.retain(|k, _| keep(k));
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    fn next_due(&self) -> Option<f64> {
        self.0.values().filter_map(|d| if let Disclosure::Shutting { until, .. } = d { Some(*until) } else { None }).reduce(f64::min)
    }
}

impl Extend<String> for Disclosures {
    fn extend<I: IntoIterator<Item = String>>(&mut self, keys: I) {
        for k in keys {
            self.insert(k);
        }
    }
}

pub fn fold(k: &Knobs) -> Spring {
    Spring::new(k.get(&FOLD_SPEED), 0.0)
}

pub fn reveal(_k: &Knobs, content: El) -> El {
    content.transition(Transition::none())
}

pub fn shut_secs(k: &Knobs) -> f64 {
    2.0 * crate::knobs::secs(k, &FOLD_SPEED)
}

pub fn toggle_expanded<S: TimelineHost>(s: &mut S, key: &str) -> bool {
    let opening = !s.expanded().contains(key);
    s.expanded_mut().step(key, if opening { Event::Open } else { Event::Forget });
    opening
}

pub fn is_open<S: TimelineHost>(s: &S, key: &str, default: bool) -> bool {
    match s.expanded().get(key) {
        Some(d) => d == Disclosure::Open,
        None => default,
    }
}

pub fn set_open<S: TimelineHost>(s: &mut S, key: &str, open: bool) {
    shut_or_open(s, key, open, true);
}

fn shut_or_open<S: TimelineHost>(s: &mut S, key: &str, open: bool, default_open: bool) {
    s.expanded_mut().step(key, if open { Event::Open } else { Event::Shut { default_open } });
}

pub fn springing<S: TimelineHost>(s: &S) -> bool {
    !s.reduced_motion() && s.knobs().get(&FOLD_MOTION) < 0.5
}

fn travel<S: TimelineHost>(s: &S, row: &str, open: bool, hint: f32) -> f32 {
    if !open {
        return hint;
    }
    let drawn = s.active_session_id().and_then(|id| s.ends().recall.marks(id).height(row));
    match drawn {
        Some(h) => (h - 28.0).max(hint),
        None => hint,
    }
}

pub fn sweeps_end<S: TimelineHost>(s: &S, row: &str, open: bool, hint: f32) -> bool {
    if !s.active_session_id().is_some_and(|id| s.ends().at_end(id)) {
        return false;
    }
    travel(s, row, open, hint) > s.knobs().get(&FOLD_TRAVEL_CAP)
}

pub fn set<S: TimelineHost>(key: String, default_open: bool, hold: String) -> impl Fn(&mut S, &mut Tx) + 'static {
    set_with(key, default_open, hold, 0.0)
}

pub fn set_with<S: TimelineHost>(key: String, default_open: bool, hold: String, hint: f32) -> impl Fn(&mut S, &mut Tx) + 'static {
    let measured = row_key(&key).unwrap_or_else(|| hold.clone());
    move |s: &mut S, tx: &mut Tx| {
        let open = is_open(s, &key, default_open);
        let opening = !open;
        if springing(s) && !(open && sweeps_end(s, &measured, true, hint)) {
            fold_to(s, &key, opening, default_open);
            anchor_tall(s, tx, opening, &measured, &hold, hint);
        } else {
            tx.instant();
            shut_or_open(s, &key, opening, default_open);
            anchor(s, tx, opening, &hold, &hold);
        }
    }
}

pub fn collapse<S: TimelineHost>(key: String, default_open: bool, hold: String) -> impl Fn(&mut S, &mut Tx) + 'static {
    let measured = row_key(&key).unwrap_or_else(|| hold.clone());
    move |s: &mut S, tx: &mut Tx| {
        if !is_open(s, &key, default_open) || is_shutting(s, &key) {
            return;
        }
        if springing(s) && !sweeps_end(s, &measured, true, 0.0) {
            fold_to(s, &key, false, default_open);
            anchor(s, tx, false, &hold, &hold);
        } else {
            tx.instant();
            shut_or_open(s, &key, false, default_open);
            anchor(s, tx, false, &hold, &hold);
        }
    }
}

pub fn row_key(key: &str) -> Option<String> {
    let fit = |head: &str, next: &str| key.strip_prefix(head).map(|rest| format!("{next}{rest}"));
    fit("r-", "th-")
        .or_else(|| fit("question-", "q-"))
        .or_else(|| fit("tool:", "p-"))
        .or_else(|| fit("ev-", "n-"))
}

pub fn closing_holder(body: El) -> El {
    el().key("closing-hold").w_full().h(0.0).child(body)
}

pub fn body_slot(body: El, closing: bool) -> El {
    let wrap = el().key("body-wrap").w_full();
    let wrap = if closing { wrap.h(0.0) } else { wrap };
    wrap.child(body)
}

pub fn set_instant<S: TimelineHost>(key: String, default_open: bool, hold: String) -> impl Fn(&mut S, &mut Tx) + 'static {
    move |s: &mut S, tx: &mut Tx| {
        let opening = !is_open(s, &key, default_open);
        tx.instant();
        shut_or_open(s, &key, opening, default_open);
        anchor(s, tx, opening, &hold, &hold);
    }
}

pub fn anchor<S: TimelineHost>(s: &mut S, tx: &mut Tx, opening: bool, row: &str, header: &str) {
    if s.active_session_id().is_some_and(|id| s.ends().at_end(id)) { return; }
    let id = s.active_session_id().map(str::to_owned);
    if let Some(crate::follow::Effect::Keep(key)) = s.ends_mut().step(id.as_deref(), crate::follow::Event::Disclosure { opening, row, header }) {
        tx.keep_on_screen(key);
    }
}

pub fn anchor_grow<S: TimelineHost>(s: &mut S, tx: &mut Tx, opening: bool, row: &str, header: &str) {
    let id = s.active_session_id().map(str::to_owned);
    let at_end = id.as_deref().is_some_and(|id| s.ends().at_end(id));
    if at_end && !opening {
        return;
    }
    if at_end {
        let _ = s.ends_mut().step(id.as_deref(), crate::follow::Event::AtEnd(false));
    }
    if let Some(crate::follow::Effect::Keep(key)) = s.ends_mut().step(id.as_deref(), crate::follow::Event::Disclosure { opening, row, header }) {
        tx.keep_on_screen(key);
    }
}

pub fn anchor_tall<S: TimelineHost>(s: &mut S, tx: &mut Tx, opening: bool, row: &str, header: &str, hint: f32) -> bool {
    if !sweeps_end(s, row, !opening, hint) {
        anchor(s, tx, opening, row, header);
        return false;
    }
    if !opening {
        return true;
    }
    let id = s.active_session_id().map(str::to_owned);
    if id.is_some() {
        let _ = s.ends_mut().step(id.as_deref(), crate::follow::Event::AtEnd(false));
    }
    if let Some(crate::follow::Effect::Keep(key)) = s.ends_mut().step(id.as_deref(), crate::follow::Event::Disclosure { opening, row, header }) {
        tx.keep_on_screen(key);
    }
    false
}

pub fn is_shutting<S: TimelineHost>(s: &S, key: &str) -> bool {
    matches!(s.expanded().get(key), Some(Disclosure::Shutting { until, .. }) if s.clock() < until)
}

pub fn toggle<S: TimelineHost>(key: String, hold: String) -> impl Fn(&mut S, &mut Tx) + 'static {
    move |s: &mut S, tx: &mut Tx| {
        press_fold(s, tx, &key, &hold, &hold, 0.0);
    }
}

fn fold_to<S: TimelineHost>(s: &mut S, key: &str, opening: bool, default_open: bool) -> bool {
    let event = if opening { Event::Open } else { Event::Fold { until: s.clock() + shut_secs(s.knobs()), default_open } };
    let _ = s.expanded_mut().step(key, event);
    opening
}

pub fn flip_fold<S: TimelineHost>(s: &mut S, key: &str) -> bool {
    let opening = !s.expanded().contains(key);
    fold_to(s, key, opening, false)
}

pub fn press_fold<S: TimelineHost>(s: &mut S, tx: &mut Tx, key: &str, row: &str, header: &str, hint: f32) -> bool {
    let open = s.expanded().contains(key);
    if springing(s) && !(open && sweeps_end(s, row, true, hint)) {
        let opening = flip_fold(s, key);
        anchor_tall(s, tx, opening, row, header, hint);
        opening
    } else {
        tx.instant();
        let opening = toggle_expanded(s, key);
        anchor(s, tx, opening, row, header);
        opening
    }
}

pub fn toggle_group<S: TimelineHost>(key: String) -> impl Fn(&mut S, &mut Tx) + 'static {
    toggle_group_with(key, 0.0)
}

pub fn toggle_group_with<S: TimelineHost>(key: String, hint: f32) -> impl Fn(&mut S, &mut Tx) + 'static {
    move |s: &mut S, tx: &mut Tx| {
        press_fold(s, tx, &key, &key, &format!("{key}/trigger"), hint);
    }
}

pub fn collapse_group<S: TimelineHost>(key: String) -> impl Fn(&mut S, &mut Tx) + 'static {
    move |s: &mut S, tx: &mut Tx| {
        if !s.expanded().contains(&key) || is_shutting(s, &key) {
            return;
        }
        press_fold(s, tx, &key, &key, &format!("{key}/trigger"), 0.0);
    }
}

pub fn poll<S: TimelineHost>(s: &mut S, now: f64, tx: &mut Tx) -> bool {
    let landed = s.expanded().0.values().any(|d| matches!(d, Disclosure::Shutting { until, .. } if *until <= now + 1e-9));
    if !landed {
        if let Some(due) = s.expanded().next_due() {
            tx.wake_at(due);
        }
        return false;
    }
    for effect in s.expanded_mut().step("", Event::Tick { now }) {
        let Effect::WakeAt(due) = effect;
        tx.wake_at(due);
    }
    true
}