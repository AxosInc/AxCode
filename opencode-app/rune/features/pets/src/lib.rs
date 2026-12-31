#![forbid(unsafe_code)]
//! The companions on the rail: the pixel critters that walk, rest and perch along the top of the prompt.
//!
//! Ported from §packages/app/src/ambience/pets/§ (§pets.tsx§, §machine.ts§, §roster.ts§, §pets.css§). The
//! behaviour is §opencode_ambience::pets§; the drawing is §draw.rs§; the lines they say are §say.rs§. This file
//! owns the clock, the live offsets and the layer.

mod draw;
mod say;

use std::time::Duration;

use opencode_ambience::contract::{PetsTuning, clamp_pets};
use opencode_ambience::pets::{Critter, Event, MAX_LIFT, Options, Phase, create, rail, step};
use opencode_ambience::roster::{pet as roster_pet, skin as roster_skin};
use opencode_i18n::t;
use rune::{Drag, El, Live, Phase as DragPhase, Tx, el};

pub use say::{Kind, SAY_SECONDS, Speech};

/// How often the layer re-reads the stored tuning, in seconds.
const REFRESH: f64 = 1.0;

/// The frame the layer asks for: 60 Hz.
const FRAME: Duration = Duration::from_millis(16);

/// Headroom above the rim: the tallest a companion can be carried, plus its own drawing.
const HEADROOM: f32 = MAX_LIFT as f32 + 48.0;

/// The roster's drawing width. The reference draws every sprite at its own width; §roster.rs§ carries them.
const SCALE: f32 = 1.0;

/// One companion's live drawing state: where it sits, how far it has bobbed, and whether its line is up.
pub struct Slot {
    pub critter: Critter,
    pub offset: Live<[f32; 2]>,
    pub alpha: Live<f32>,
}

/// The companions, their clock and their lines.
pub struct Pets {
    tuning: PetsTuning,
    enabled: bool,
    calm: bool,
    slots: Vec<Slot>,
    speech: Option<Speech>,
    width: f32,
    last: Option<f64>,
    refresh_at: f64,
    seed: u32,
    /// The roster this line-up was built from, so an edit rebuilds it.
    built: Vec<String>,
    /// Set by an event so the next frame redraws without waiting for a motion.
    redraw: bool,
}

impl Default for Pets {
    fn default() -> Self {
        Self {
            tuning: PetsTuning::default(),
            enabled: true,
            calm: false,
            slots: Vec::new(),
            speech: None,
            width: 0.0,
            last: None,
            refresh_at: f64::NEG_INFINITY,
            seed: 0x9E37_79B9,
            built: Vec::new(),
            redraw: false,
        }
    }
}

impl Pets {
    pub fn tuning(&self) -> &PetsTuning {
        &self.tuning
    }

    pub fn speech(&self) -> Option<&Speech> {
        self.speech.as_ref()
    }

    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// True when the layer has something to draw at all.
    pub fn live(&self) -> bool {
        self.enabled && !self.slots.is_empty()
    }

    fn options(&self) -> Options {
        Options {
            speed: 0.06 * self.tuning.speed,
            roaming: self.tuning.roaming,
            reactions: self.tuning.reactions,
        }
    }

    fn rebuild(&mut self) {
        let names: Vec<String> = self.tuning.chosen.iter().map(|id| id.name().to_owned()).collect();
        if names == self.built {
            return;
        }
        self.built = names;
        self.slots = create(&self.tuning.chosen)
            .into_iter()
            .map(|critter| Slot {
                critter,
                offset: Live::new([0.0, 0.0]),
                alpha: Live::new(1.0),
            })
            .collect();
    }

    fn apply(&mut self) {
        let ambience = opencode_ambience::load();
        self.tuning = clamp_pets(&opencode_ambience::load_pets());
        self.enabled = ambience.enabled && self.tuning.enabled;
        self.calm = ambience.calm;
        self.rebuild();
    }

    fn critter_mut(&mut self, id: opencode_ambience::contract::PetId) -> Option<&mut Critter> {
        self.slots.iter_mut().find(|slot| slot.critter.id == id).map(|slot| &mut slot.critter)
    }
}

/// What the layer asks the app for.
pub trait PetsHost: 'static {
    fn pets(&self) -> &Pets;
    fn pets_mut(&mut self) -> &mut Pets;
    /// The composer's width in points, which is the rail's length.
    fn rail_width(&self) -> f32;
    fn composer_busy(&self) -> bool;
    fn composer_signal(&self) -> u64;
    fn reduced_motion(&self) -> bool;
    fn snapshot(&self) -> bool {
        false
    }
}

/// One uniform sample out of the clock's own generator.
fn next(seed: &mut u32) -> f64 {
    let mut x = *seed;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *seed = x;
    f64::from(x % 10_000) / 10_000.0
}

/// How far a pose lifts its drawing, in points, at this instant. The reference drives these from CSS
/// keyframes; the layer reads the same numbers off §since§ instead.
fn bob(critter: &Critter, speed: f64) -> [f32; 2] {
    use opencode_ambience::contract::PetState as S;
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    match critter.mode {
        S::Walk => y = -2.0 * (0.5 - 0.5 * (std::f64::consts::TAU * critter.since * speed / 0.42).cos()) as f32,
        S::Working => y = -2.0 * (0.5 - 0.5 * (std::f64::consts::TAU * critter.since * speed / 0.7).cos()) as f32,
        S::Hop | S::Clicked => {
            let t = (critter.since * speed / 0.56).clamp(0.0, 1.0) as f32;
            y = -12.0 * (std::f32::consts::PI * t).sin().abs() - 4.0 * (std::f32::consts::PI * (t - 0.7).max(0.0) / 0.3).sin();
        }
        S::Celebrate => {
            let t = (critter.since * speed / 0.9).clamp(0.0, 1.0) as f32;
            y = -(18.0 * (std::f32::consts::PI * t).sin()).abs();
            x = 6.0 * (std::f32::consts::TAU * t).sin() * (critter.attempt % 4) as f32 / 3.0;
        }
        S::Error => {
            let t = (critter.since * speed / 0.32) as f32;
            x = if (t * 2.0) as i32 % 2 == 0 { -2.0 } else { 2.0 };
        }
        _ => {}
    }
    [x, y]
}

/// One frame: the clock, the machine, and the live offsets it writes. Returns whether the view must re-run.
pub fn poll(s: &mut dyn PetsHost, now: f64, tx: &mut Tx) -> bool {
    let width = s.rail_width();
    let busy = s.composer_busy();
    let reduced = s.reduced_motion();
    let snapshot = s.snapshot();
    let pets = s.pets_mut();

    if now >= pets.refresh_at {
        pets.refresh_at = now + REFRESH;
        pets.apply();
    }
    if snapshot {
        pets.enabled = false;
        pets.calm = true;
    }
    if pets.width != width {
        pets.width = width;
        pets.rebuild();
    }

    let dt = pets.last.map_or(0.0, |last| (now - last).clamp(1.0 / 240.0, 1.0 / 30.0));
    pets.last = Some(now);

    if !pets.live() || dt <= 0.0 {
        return std::mem::take(&mut pets.redraw);
    }

    let calm = pets.calm || reduced;
    let options = pets.options();
    let was_working = pets.slots.iter().any(|slot| slot.critter.mode == opencode_ambience::contract::PetState::Working);

    if busy && !was_working {
        for slot in &mut pets.slots {
            slot.critter = opencode_ambience::pets::transition(&slot.critter, Event::Work { running: true }, options);
        }
        pets.redraw = true;
    } else if !busy && was_working {
        for slot in &mut pets.slots {
            slot.critter = opencode_ambience::pets::transition(&slot.critter, Event::Work { running: false }, options);
        }
        pets.redraw = true;
    }

    if !calm {
        let rolls: Vec<f64> = pets.slots.iter().map(|_| next(&mut pets.seed)).collect();
        let critters: Vec<Critter> = pets.slots.iter().map(|slot| slot.critter.clone()).collect();
        let moved = step(&critters, dt, &rolls, options);
        for (slot, critter) in pets.slots.iter_mut().zip(moved) {
            slot.critter = critter;
        }
    }

    for slot in &mut pets.slots {
        let lift = slot.critter.lift as f32;
        let [bx, by] = if calm { [0.0, 0.0] } else { bob(&slot.critter, pets.tuning.speed) };
        slot.offset.set([bx, -lift + by]);
    }

    if let Some(speech) = &pets.speech {
        if now - speech.since > say::SAY_SECONDS {
            pets.speech = None;
            pets.redraw = true;
        }
    }

    tx.wake_after(FRAME);
    let moving = !calm && pets.slots.iter().any(|slot| {
        slot.critter.phase != Phase::Ground || !matches!(bob(&slot.critter, pets.tuning.speed), [0.0, 0.0])
    });
    pets.redraw || moving
}

/// Sends one event at one companion and, for the moments it reacts to, puts its line up.
pub fn feed(pets: &mut Pets, id: opencode_ambience::contract::PetId, event: Event) {
    let now = pets.last.unwrap_or(0.0);
    let options = pets.options();
    let Some(critter) = pets.critter_mut(id) else {
        return;
    };
    let before = critter.clone();
    let after = opencode_ambience::pets::transition(&before, event, options);
    let attempt = after.attempt;
    *critter = after.clone();
    pets.redraw = true;
    match event {
        Event::Pet => pets.speech = Some(Speech { id, key: say::line(Kind::Petted, attempt), since: now }),
        Event::Trick => pets.speech = Some(Speech { id, key: say::line(Kind::Trick, attempt), since: now }),
        Event::Throw { .. } => pets.speech = Some(Speech { id, key: say::line(Kind::Thrown, attempt), since: now }),
        _ if before.phase == Phase::Ground && after.mode == opencode_ambience::contract::PetState::Idle && before.mode != after.mode => {
            pets.speech = Some(Speech { id, key: say::line(Kind::Idle, attempt), since: now });
        }
        _ => {}
    }
}

/// A landing: the frame pass notices a throw came down and the companion says so.
pub fn landed(pets: &mut Pets, id: opencode_ambience::contract::PetId) {
    let now = pets.last.unwrap_or(0.0);
    let attempt = pets.critter_mut(id).map_or(0, |critter| critter.attempt);
    pets.speech = Some(Speech { id, key: say::line(Kind::Landed, attempt), since: now });
    pets.redraw = true;
}

/// Draws the line-up on the composer's rim, or nothing when the companions are off. The layer is the
/// whole window wide, bottom-anchored on the composer's top edge, so a companion never leaves the rail
/// as the window resizes.
pub fn view<H: PetsHost + 'static>(s: &H, composer: Option<[f32; 4]>, lane: [f32; 2], dark: bool) -> Option<El> {
    let pets = s.pets();
    if !pets.live() {
        return None;
    }
    let [_, cy, _, _] = composer?;
    let [left, span] = lane;
    let span = span.max(1.0);
    let pal = opencode_ui::palette::pal(dark);
    let mut layer = el().key("pets-layer").absolute(left, cy - HEADROOM).size(span, HEADROOM);
    for slot in pets.slots() {
        let drawing = roster_pet(slot.critter.id);
        let colors = roster_skin(slot.critter.id, pets.tuning.skins.get(slot.critter.id.name()).map(String::as_str));
        let w = drawing.width * SCALE;
        let h = draw::height(drawing, w);
        let x = (slot.critter.x as f32 * (span - w)).clamp(0.0, (span - w).max(0.0));
        let id = slot.critter.id;
        let glyph = draw::glyph(drawing, colors, slot.critter.mode);
        let mut body = el()
            .key(format!("pets-{}", id.name()))
            .absolute(x, HEADROOM - h)
            .size(w, h)
            .shape(glyph)
            .live_offset(&slot.offset)
            .live_opacity(&slot.alpha)
            .role("button")
            .label(t!("ambience.pets.pet", name = drawing.name).to_string())
            .hit()
            .cursor(rune::Cursor::Grab)
            .on_press(move |s: &mut H| {
                feed(s.pets_mut(), id, Event::Pet);
            })
            .on_double_press(move |s: &mut H| {
                feed(s.pets_mut(), id, Event::Trick);
            })
            .on_drag(move |s: &mut H, g: &mut Drag, tx: &mut Tx| {
                let width = s.rail_width().max(1.0);
                let phase = match g.phase {
                    DragPhase::Down => {
                        feed(s.pets_mut(), id, Event::Grab);
                        return;
                    }
                    DragPhase::Up => {
                        let vx = f64::from(g.dx) * 0.0016;
                        let vy = (f64::from(-g.dy) * 4.0).clamp(-320.0, 900.0);
                        feed(s.pets_mut(), id, Event::Throw { vx, vy });
                        tx.instant();
                        return;
                    }
                    _ => {}
                };
                let _ = phase;
                let x = rail(f64::from(g.start_x + g.dx) / f64::from(width));
                let lift = (-g.dy).clamp(0.0, MAX_LIFT as f32);
                feed(s.pets_mut(), id, Event::Carry { x, lift: f64::from(lift) });
                tx.instant();
            });
        if let Some(speech) = pets.speech() {
            if speech.id == id {
                let line = opencode_i18n::lookup(speech.key).unwrap_or(speech.key).to_owned();
                body = body.child(
                    el()
                        .key(format!("pets-say-{}", id.name()))
                        .absolute(w / 2.0 - 84.0, -22.0)
                        .w(168.0)
                        .h(18.0)
                        .center_y()
                        .center()
                        .radius(9.0)
                        .fill(pal.layer1)
                        .border(0.5, pal.border_muted)
                        .box_shadow(rune::Shadow { y: 6.0, blur: 16.0, color: rune::Color::BLACK.alpha(0.28), ..Default::default() })
                        .child(rune::text(line).font(rune::TextStyle::new(11.0, 440.0)).color(pal.text)),
                );
            }
        }
        layer = layer.child(body);
    }
    Some(layer)
}

