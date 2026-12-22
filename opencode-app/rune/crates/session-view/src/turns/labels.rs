
use std::cell::RefCell;
use std::collections::HashSet;

use opencode_ui::inline::InlineSwap;
use opencode_ui::roll::SLIDE;
use rune::{Edge, Effect, El, Reveal, SpringPair, Transition, row, text};

use super::Label;
use crate::TimelineHost;
use crate::activity::label::{self as activity, Car, Clause};
use crate::palette::Pal;
use crate::style::UI;

const CAR_FEATHER: f32 = 14.0;
const TAIL_FEATHER: f32 = 16.0;

thread_local! {
    static SEEN_GROUPS: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

fn render_clause<S: TimelineHost>(s: &S, p: &Pal, group_key: &str, c: &Clause, comma: bool, animate_tail: bool) -> El {
    let reduced = !s.smooth_timeline();
    let (count_el, noun_text) = if let Some(count) = c.count {
        let num_end = c.text.find(char::is_whitespace).unwrap_or(c.text.len());
        let num_str = &c.text[..num_end];
        if num_str.parse::<usize>().is_ok() {
            let num = if reduced {
                text(num_str.to_owned()).key("n").font(UI.features("'tnum' 1")).color(p.text)
            } else {
                crate::odometer::odometer(format!("odo-{group_key}-{}", c.id), num_str.to_owned(), count as f64, UI, p.text)
            };
            (Some(num), &c.text[num_end..])
        } else {
            (None, c.text.as_str())
        }
    } else {
        (None, c.text.as_str())
    };

    let mut r = row()
        .key(format!("c-{}", c.id))
        .center_y()
        .motion(SLIDE)
        .animated_changes();

    if comma {
        r = r.child(text(", ").key("comma").font(UI).color(p.text));
    }
    if let Some(num) = count_el {
        r = r.child(num);
    }
    if !noun_text.is_empty() {
        let noun = InlineSwap::new(format!("noun-{group_key}-{}", c.id), noun_text, UI, p.text)
            .extend(true)
            .reduced(reduced)
            .build();
        r = r.child(noun);
    }

    if animate_tail && !reduced {
        let wipe = Effect {
            opacity: 0.0,
            opacity_window: (0.0, 0.28),
            reveal: Some(Reveal { edge: Edge::Leading, feather: TAIL_FEATHER }),
            ..Effect::IDENTITY
        };
        r = r.transition(
            Transition { insertion: wipe, removal: wipe, ..Transition::identity() }
                .springs(SpringPair::new(SLIDE, SLIDE))
                .hold_layout(),
        );
    }
    r
}

fn render_car<S: TimelineHost>(s: &S, p: &Pal, group_key: &str, car: &Car, trailing_dot: bool, seen_before: bool) -> El {
    let reduced = !s.smooth_timeline();
    let mut r = row()
        .key(format!("car-{}", car.id))
        .gap(0.0)
        .center_y()
        .animate_layout()
        .animated_changes()
        .motion(SLIDE);

    if !car.verb.is_empty() {
        r = r.child(text(car.verb.clone()).key("verb").pr(6.0).font(UI).color(p.muted));
    }
    for (i, ns) in car.chips.iter().enumerate() {
        r = r.child(
            row()
                .key(format!("chip-{ns}"))
                .pr(if i + 1 < car.chips.len() || !car.clauses.is_empty() { 6.0 } else { 0.0 })
                .center_y()
                .child(crate::tools::codemode::namespace_chip(p, ns)),
        );
    }
    for (idx, c) in car.clauses.iter().enumerate() {
        r = r.child(render_clause(s, p, group_key, c, idx > 0, seen_before && idx > 0));
    }
    if trailing_dot {
        r = r.child(text("\u{00b7}").key("dot").px(6.0).font(UI).color(p.muted));
    }

    if seen_before && !reduced {
        let wipe = Effect {
            reveal: Some(Reveal { edge: Edge::Leading, feather: CAR_FEATHER }),
            ..Effect::IDENTITY
        };
        r = r.transition(
            Transition { insertion: wipe, removal: wipe, ..Transition::identity() }
                .springs(SpringPair::new(SLIDE, SLIDE))
                .hold_layout(),
        );
    }
    r
}

pub(super) fn activity_words<S: TimelineHost>(s: &S, p: &Pal, key: &str, a: &activity::Activity) -> El {
    let seen_before = SEEN_GROUPS.with(|g| {
        let mut set = g.borrow_mut();
        if set.len() > 1024 {
            set.clear();
        }
        !set.insert(key.to_owned())
    });

    let mut r = row()
        .key("words")
        .gap(0.0)
        .center_y()
        .shrink()
        .min_w(0.0)
        .animate_layout()
        .animated_changes()
        .motion(SLIDE);

    let len = a.cars.len();
    for (idx, car) in a.cars.iter().enumerate() {
        r = r.child(render_car(s, p, key, car, idx + 1 < len, seen_before));
    }
    r
}

pub(super) fn used_words<S: TimelineHost>(s: &S, p: &Pal, key: &str, l: &Label) -> El {
    let words = |key: &'static str, words: &str| (!words.is_empty()).then(|| text(words.to_owned()).key(key).font(UI).color(p.muted));
    let count = |n: usize| {
        if !s.smooth_timeline() {
            text(n.to_string()).key("count").font(UI.features("'tnum' 1")).color(p.text)
        } else {
            crate::odometer::odometer(format!("odo-{key}-count"), n.to_string(), n as f64, UI, p.text)
        }
    };
    row().key("words").gap(4.0).center_y().shrink().min_w(0.0)
        .children(words("used", &l.before))
        .children(l.count.map(count))
        .children(words("between", &l.between))
        .children((!l.title.is_empty()).then(|| text(l.title.clone()).key("title").font(UI).color(p.text).shrink().min_w(0.0).truncate_fade()))
        .children(words("after", &l.after))
}