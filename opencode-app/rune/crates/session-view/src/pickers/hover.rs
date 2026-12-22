
pub mod machine;

use std::hash::{Hash, Hasher};

use rune::machine::Attempt;
use rune::{El, PointerEvent, Tx};

use super::{Kind, PickerHost};
use machine::{Effect, Event, Onto, Point, Rect, State, Timer};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Wait {
    #[default]
    Idle,
    Due { kind: Timer, attempt: Attempt, at: f64 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Pointer {
    #[default]
    Unknown,
    Moved(Point),
    Still(Point),
}

impl Pointer {
    fn point(self) -> Option<Point> {
        match self {
            Pointer::Unknown => None,
            Pointer::Moved(p) | Pointer::Still(p) => Some(p),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Hover {
    state: State,
    wait: Wait,
    pointer: Pointer,
    row_at: Option<Point>,
    pub navigated: bool,
    revealed: Option<(String, u64)>,
    list: Option<Rect>,
    flyout: Option<Rect>,
    lit: Option<(String, String)>,
}

impl Hover {
    pub(super) fn option(&self) -> Option<usize> {
        match self.state { State::Keyed { option, .. } => option, _ => None }
    }
    pub fn fresh() -> Hover {
        Hover::default()
    }

    pub fn flyout_model(&self) -> Option<&str> {
        machine::flyout_id(&self.state)
    }

    pub fn lit(&self) -> Option<&str> {
        self.lit.as_ref().filter(|(model, _)| self.flyout_model() == Some(model)).map(|(_, option)| option.as_str())
    }

    fn timer_due(&mut self, now: f64, tx: &mut Tx) -> Option<(Timer, Attempt)> {
        let Wait::Due { kind, attempt, at } = self.wait else { return None };
        if now + 1e-6 < at {
            tx.wake_at(at);
            return None;
        }
        self.wait = Wait::Idle;
        Some((kind, attempt))
    }
}

pub fn in_triangle(apex: Point, flyout: Rect, p: Point) -> bool {
    machine::inside(p, apex, Some(flyout))
}

fn onto<S: PickerHost>(s: &S, at: Point, tx: &mut Tx, then: impl FnOnce(&mut S, Onto, &mut Tx) + 'static) {
    if s.pickers().hover.flyout.is_some_and(|f| at[0] >= f[0] && at[0] <= f[0] + f[2] && at[1] >= f[1] && at[1] <= f[1] + f[3]) {
        return tx.element_at_in("effort-flyout", at[0], at[1], move |s: &mut S, _, tx: &mut Tx| then(s, Onto::Flyout, tx));
    }
    tx.element_at_in("picker-scroll", at[0], at[1], move |s: &mut S, picked, tx: &mut Tx| {
        let row = picked.is_some_and(|p| p.path().split('/').any(|seg| seg.starts_with("option-")));
        then(s, if row { Onto::Row } else { Onto::Outside }, tx)
    });
}

pub trait ModelHover: PickerHost + Sized + 'static {
    fn flyout_event(&mut self, event: Event<'_>, tx: &mut Tx) {
        let before = self.pickers().hover.flyout_model().map(str::to_owned);
        let effects = machine::step(&mut self.pickers_mut().hover.state, event);
        for effect in effects {
            match effect {
                Effect::Activate(id) => {
                    tx.instant();
                    crate::popover::jump_highlight();
                    self.pickers_mut().point(id);
                }
                Effect::Schedule { kind, attempt, delay } => {
                    let at = tx.clock() + delay;
                    self.pickers_mut().hover.wait = Wait::Due { kind, attempt, at };
                    tx.wake_at(at);
                }
                Effect::Cancel => self.pickers_mut().hover.wait = Wait::Idle,
            }
        }
        if self.pickers().hover.flyout_model() != before.as_deref() {
            tx.instant();
        }
    }

    fn model_row_moved(&mut self, key: &str, at: Point, tx: &mut Tx) {
        let h = &mut self.pickers_mut().hover;
        if h.row_at == Some(at) {
            return;
        }
        h.row_at = Some(at);
        let flyout = h.flyout;
        let active = self.picker_active();
        self.flyout_event(Event::RowMoved { id: key, active: active.as_deref(), point: at, flyout }, tx);
    }

    fn model_row_hovered(&mut self, key: &str, inside: bool, tx: &mut Tx) {
        let pointer = self.pickers().hover.pointer;
        if inside {
            tx.instant();
            crate::popover::jump_highlight();
            if let Pointer::Still(point) = pointer
                && machine::follows_pointer(&self.pickers().hover.state)
            {
                self.flyout_event(Event::Scrolled { target: Some((key, point)) }, tx);
            }
            return;
        }
        let Some(point) = pointer.point() else { return };
        match &self.pickers().hover.state {
            State::Opening { id, .. } if id == key => {
                let flyout = self.pickers().hover.flyout;
                self.flyout_event(Event::RowLeft { onto: Onto::Outside, point, flyout }, tx);
            }
            State::Open { .. } | State::Aiming { .. } => onto(self, point, tx, move |s: &mut Self, onto, tx: &mut Tx| {
                let flyout = s.pickers().hover.flyout;
                s.flyout_event(Event::RowLeft { onto, point, flyout }, tx);
            }),
            _ => {}
        }
    }

    fn model_list_wheeled(&mut self, tx: &mut Tx) {
        self.flyout_event(Event::Wheel, tx);
    }

    fn model_list_keyed(&mut self) {
        self.model_keyed(&mut Tx::default());
    }

    fn model_keyed(&mut self, tx: &mut Tx) {
        let id = self.picker_active();
        self.flyout_event(Event::Keyboard { id: id.as_deref() }, tx);
    }

    fn model_flyout_dismissed(&mut self, tx: &mut Tx) {
        self.flyout_event(Event::Dismissed, tx);
    }

    fn model_pointer_moved(&mut self, at: Point, tx: &mut Tx) {
        let h = &mut self.pickers_mut().hover;
        if h.pointer.point() != Some(at) {
            h.pointer = Pointer::Moved(at);
        }
        if h.flyout_model().is_none() {
            return;
        }
        onto(self, at, tx, move |s: &mut Self, onto, tx: &mut Tx| {
            if onto == Onto::Outside {
                let flyout = s.pickers().hover.flyout;
                s.flyout_event(Event::PointerOutside { point: at, flyout }, tx);
            }
        });
    }

    fn pin_effort_flyout(&mut self, key: &str, tx: &mut Tx) {
        if self.pickers().hover.flyout_model() == Some(key) {
            return self.flyout_event(Event::Dismissed, tx);
        }
        let point = self.pickers().hover.pointer.point().unwrap_or_default();
        self.flyout_event(Event::Scrolled { target: Some((key, point)) }, tx);
    }
}

impl<S: PickerHost + 'static> ModelHover for S {}

pub fn poll<S: PickerHost + 'static>(s: &mut S, now: f64, tx: &mut Tx) -> bool {
    if s.pickers().open() != Some(Kind::Model) {
        return false;
    }
    let h = &mut s.pickers_mut().hover;
    if let Pointer::Moved(p) = h.pointer {
        h.pointer = Pointer::Still(p);
    }
    let query = s.pickers().search.text.clone();
    let items = s.picker_items();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    items.iter().for_each(|i| i.key.hash(&mut hasher));
    let rows = hasher.finish();
    let revealed = s.pickers().hover.revealed.clone();
    let fresh = revealed.as_ref().is_none_or(|(q, _)| *q != query);
    let changed = revealed.as_ref().is_some_and(|(q, r)| *q == query && *r != rows);
    if fresh {
        s.model_keyed(tx);
        s.pickers_mut().hover.navigated = false;
        tx.scroll_to_y("picker-scroll", 0.0);
    } else if changed {
        let active = s.picker_active();
        let pointed = active.as_deref().is_some_and(|a| s.pickers().active.pointed(a));
        match active.filter(|a| items.first().is_some_and(|i| i.key != *a)) {
            _ if pointed => {}
            Some(key) => tx.scroll_into_view_in("picker-scroll", format!("option-{key}")),
            None => tx.scroll_to_y("picker-scroll", 0.0),
        }
        if machine::keyboard_driven(&s.pickers().hover.state) {
            s.model_keyed(tx);
        }
    }
    s.pickers_mut().hover.revealed = Some((query, rows));
    if let Some(model) = s.pickers().hover.flyout_model()
        && !items.iter().any(|i| i.key == model)
    {
        s.model_flyout_dismissed(tx);
    }
    let Some((kind, attempt)) = s.pickers_mut().hover.timer_due(now, tx) else { return fresh || changed };
    let point = s.pickers().hover.pointer.point();
    let event = match kind {
        Timer::Open => Event::OpenDue { attempt },
        Timer::Aim => Event::AimDue { attempt, point },
        Timer::Warm => Event::WarmExpired { attempt },
    };
    s.flyout_event(event, tx);
    true
}

pub fn row<S: PickerHost + 'static>(e: El, key: &str) -> El {
    let (moved, hovered) = (key.to_owned(), key.to_owned());
    e.on_pointer_move_local(move |s: &mut S, p: PointerEvent, tx: &mut Tx| s.model_row_moved(&moved, [p.window_x, p.window_y], tx))
        .on_hover_change(move |s: &mut S, inside, tx: &mut Tx| s.model_row_hovered(&hovered, inside, tx))
}

pub fn scroll<S: PickerHost + 'static>(e: El) -> El {
    e.on_drawn_layout_tx(|s: &mut S, r, tx: &mut Tx| {
        let was = s.pickers_mut().hover.list.replace(r);
        if was.is_some_and(|w| w != r) {
            s.model_flyout_dismissed(tx);
        }
    })
    .on_wheel(|s: &mut S, _, tx: &mut Tx| {
        s.model_list_wheeled(tx);
        false
    })
}

pub fn flyout<S: PickerHost + 'static>(e: El) -> El {
    e.on_drawn_layout_tx(|s: &mut S, r, tx: &mut Tx| {
        s.pickers_mut().hover.flyout = Some(r);
        tx.live_only();
    })
    .on_hover_change(|s: &mut S, inside, tx: &mut Tx| {
        if inside {
            s.flyout_event(Event::FlyoutEntered, tx);
        }
    })
}

pub fn option_hovered<S: PickerHost>(s: &mut S, option: &str, inside: bool) {
    let h = &mut s.pickers_mut().hover;
    let Some(model) = h.flyout_model().map(str::to_owned) else { return };
    if inside {
        h.lit = Some((model, option.to_owned()));
    } else if h.lit() == Some(option) {
        h.lit = None;
    }
}

pub fn watch<S: PickerHost + 'static>(e: El) -> El {
    e.on_pointer_move_local(|s: &mut S, p: PointerEvent, tx: &mut Tx| s.model_pointer_moved([p.window_x, p.window_y], tx))
}