
use std::cell::{Cell, RefCell};

use rune::{Color, El, Live, Spring, el};
use rune_knobs::Knobs;

use super::Look;
use super::motion::SLIDE;

thread_local! {
    static AT: Live<[f32; 2]> = Live::new([0.0, 0.0]);
    static SHOWN: RefCell<(String, u64)> = const { RefCell::new((String::new(), 0)) };
    static JUMP: Cell<bool> = const { Cell::new(false) };
}

pub fn jump() {
    JUMP.set(true);
}

pub fn highlight(k: &Knobs, fill: Color, look: Look, y: f32, query: &str) -> El {
    let generation = SHOWN.with_borrow_mut(|(q, n)| {
        if q != query {
            *q = query.to_owned();
            *n += 1;
        }
        *n
    });
    AT.with(|at| at.set([0.0, y]));
    let secs = k.get(&SLIDE);
    let spring = if secs <= 0.0 || JUMP.take() { Spring::NONE } else { Spring::new(secs, 0.0) };
    AT.with(|at| {
        el().key(format!("lit-{generation}"))
            .absolute(0.0, 0.0)
            .w_full()
            .h(look.row_h)
            .px(look.inset)
            .transition(rune::Transition::none())
            .live_offset(at.smooth(spring))
            .child(el().key("lit-fill").w_full().h_full().radius(look.row_radius).fill(fill))
    })
}