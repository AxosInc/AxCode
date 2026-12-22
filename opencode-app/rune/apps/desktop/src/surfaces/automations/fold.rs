
use std::collections::BTreeSet;

use rune::TextStyle;

pub const OVER: usize = 12;
pub const SHOW: usize = 8;
pub const FADE: f32 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fold {
    Folded,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Toggle,
}

#[derive(Clone, Debug, Default)]
pub struct Folds(BTreeSet<String>);

impl Folds {
    pub fn get(&self, key: &str) -> Fold {
        if self.0.contains(key) { Fold::Open } else { Fold::Folded }
    }

    pub fn step(&mut self, key: &str, event: Event) {
        match (self.get(key), event) {
            (Fold::Folded, Event::Toggle) => {
                self.0.insert(key.to_owned());
            }
            (Fold::Open, Event::Toggle) => {
                self.0.remove(key);
            }
        }
    }
}

pub fn lines(body: &str, style: TextStyle, width: f32) -> usize {
    let hard = body.trim_end().split('\n').count();
    if hard > OVER || body.len() <= 30 * OVER {
        return hard;
    }
    let (_, h) = rune::text::measure_with(body, &[], style, Some(width.max(1.0)), rune::text::RichLayoutOptions::new().wrap_anywhere());
    hard.max((h / style.line_px()).round() as usize)
}