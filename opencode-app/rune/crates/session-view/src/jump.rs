use std::collections::HashMap;

use rune::{Anim, El, Icon, Live, Tx, col, el, icon, row, spacer};
use rune_kit::ScrollBar;

use crate::TimelineHost;
use crate::focus::FocusExt;
use crate::follow::{self, Effect, Event, Follow};
use crate::returning::{self, Returning};
use crate::palette::Pal;
use crate::style::{DOCK_SIDE, activity_ring};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

const THRESHOLD: f32 = 400.0;
const LIFT: f32 = 32.0;
pub const GAP: f32 = 10.0;
pub const CHIP_H: f32 = 32.0;
pub fn chip_height() -> f32 { if crate::style::hover_none() { 44.0 } else { CHIP_H } }

pub fn lane(pills: bool) -> f32 {
    if pills { chip_height() + GAP } else { 0.0 }
}

pub fn fade<S: TimelineHost>(s: &S, lane: f32) -> f32 {
    lane + s.knobs().get(&crate::knobs::COMPOSER_FADE)
}

static ARROW_DOWN: Icon = Icon {
    name: "arrow-down",
    view: 16.0,
    body: r#"<path d="M12.3333 8.66665L8 13L3.66667 8.66665M8 12.6667V2.83332" stroke="currentColor" stroke-linecap="square"/>"#,
};

#[derive(Default)]
pub struct Ends {
    follow: HashMap<String, Follow>,
    pub recall: crate::recall::Recall,
    returning: Returning,
    saved: HashMap<String, (String, f32)>,
    held: std::cell::RefCell<HashMap<String, (String, f32)>>,
    looks: std::cell::RefCell<HashMap<String, Look>>,
}

#[derive(Clone)]
struct Look {
    fade: Live<f32>,
    rise_in: Live<[f32; 2]>,
    rise_out: Live<[f32; 2]>,
    moved: std::rc::Rc<std::cell::Cell<Moved>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Moved {
    shown: bool,
    rise: f32,
    at: f64,
    by_in: bool,
}

impl Look {
    fn new(shown: bool, rise: f32) -> Self {
        Self {
            fade: Live::new(if shown { 1.0 } else { 0.0 }),
            rise_in: Live::new([0.0; 2]),
            rise_out: Live::new([0.0, if shown { 0.0 } else { rise }]),
            moved: std::rc::Rc::new(std::cell::Cell::new(Moved { shown, rise, at: f64::NEG_INFINITY, by_in: false })),
        }
    }

    fn show(&self, shown: bool, rise: f32, reduced: bool, now: f64, settle: f64) {
        let was = self.moved.get();
        if reduced {
            self.fade.snap(if shown { 1.0 } else { 0.0 });
            self.rise_in.snap([0.0; 2]);
            self.rise_out.snap([0.0; 2]);
            self.moved.set(Moved { shown, rise: 0.0, at: f64::NEG_INFINITY, by_in: false });
            return;
        }
        let settled = now - was.at >= settle;
        if shown == was.shown && (rise == was.rise || !settled) {
            return;
        }
        if settled {
            let rest = |live: &Live<[f32; 2]>, at: [f32; 2]| {
                if live.get() != at { live.snap(at); }
            };
            rest(&self.rise_in, [0.0; 2]);
            rest(&self.rise_out, [0.0, if was.shown { 0.0 } else { rise }]);
        }
        if shown == was.shown {
            self.moved.set(Moved { rise, ..was });
            return;
        }
        self.fade.set(if shown { 1.0 } else { 0.0 });
        let by_in = if settled { shown } else { was.by_in };
        let (layer, other) = if by_in { (&self.rise_in, &self.rise_out) } else { (&self.rise_out, &self.rise_in) };
        layer.set([0.0, if shown { 0.0 } else { rise } - other.get()[1]]);
        self.moved.set(Moved { shown, rise, at: now, by_in });
    }
}

pub use opencode_ui::scroller::Place;

impl Ends {
    pub fn far(&self, id: &str) -> bool {
        self.follow.get(id).is_some_and(Follow::far)
    }

    pub fn at_end(&self, id: &str) -> bool {
        self.follow.get(id).is_none_or(Follow::following)
    }

    pub fn forget(&mut self, id: &str) {
        self.follow.remove(id);
        self.saved.remove(id);
        self.held.borrow_mut().remove(id);
        self.looks.borrow_mut().remove(id);
        self.recall.forget(id);
    }

    pub fn retain_bounded(&mut self, keep: &dyn Fn(&str) -> bool, max_closed: usize) {
        let mut closed: Vec<String> = self.follow.keys().chain(self.saved.keys()).filter(|id| !keep(id)).cloned().collect();
        closed.extend(self.looks.borrow().keys().chain(self.held.borrow().keys()).filter(|id| !keep(id)).cloned());
        closed.extend(self.recall.sessions().into_iter().filter(|id| !keep(id)));
        closed.sort();
        closed.dedup();
        if closed.len() <= max_closed {
            return;
        }
        let keep_closed: std::collections::HashSet<&str> = closed[closed.len() - max_closed..].iter().map(String::as_str).collect();
        let kept = |id: &str| keep(id) || keep_closed.contains(id);
        self.follow.retain(|id, _| kept(id));
        self.saved.retain(|id, _| kept(id));
        self.held.borrow_mut().retain(|id, _| kept(id));
        self.looks.borrow_mut().retain(|id, _| kept(id));
        self.recall.retain(&kept);
    }

    pub fn place(&self, id: &str) -> Option<(String, f32)> {
        if self.at_end(id) { return None; }
        self.recall.place(id).or_else(|| self.saved.get(id).cloned())
    }

    pub fn restore(&mut self, places: Vec<Place>) {
        for p in places {
            self.follow.insert(p.session.clone(), Follow::Detached { far: p.far });
            self.saved.insert(p.session, (p.row, p.at));
        }
    }

    pub fn places<'a>(&self, sessions: impl Iterator<Item = &'a str>) -> Vec<Place> {
        sessions.filter_map(|id| self.place(id).map(|(row, at)| Place { session: id.to_owned(), row, at, far: self.far(id) })).collect()
    }

    pub fn due(&self, id: &str) -> bool {
        self.due_row(id).is_some()
    }

    pub fn due_row(&self, id: &str) -> Option<&str> {
        self.returning.due().filter(|(due, _)| *due == id).map(|(_, row)| row)
    }

    pub fn wait(&mut self, id: &str, now: f64) -> bool {
        match returning::step(&mut self.returning, returning::Event::Missing { session: id, now }) {
            Some(returning::Effect::ReadOn) => true,
            Some(returning::Effect::GiveUp) => {
                self.forget(id);
                false
            }
            _ => false,
        }
    }

    pub fn progress(&mut self, id: &str) {
        returning::step(&mut self.returning, returning::Event::Page { session: id });
    }

    pub fn reopen(&mut self, id: &str) {
        let place = self.place(id);
        returning::step(&mut self.returning, returning::Event::Reopen { session: id, place: place.as_ref().map(|(row, at)| (row.as_str(), *at)) });
        if place.is_none() {
            self.forget(id);
        }
    }

    pub fn land(&mut self, id: &str, tx: &mut Tx) {
        let Some(returning::Effect::Land { row, at }) = returning::step(&mut self.returning, returning::Event::Here { session: id }) else { return };
        self.held.borrow_mut().insert(id.to_owned(), (row.clone(), at));
        tx.scroll_key_to(row, at);
    }

    pub fn step(&mut self, id: Option<&str>, event: Event) -> Option<Effect> {
        let Some(id) = id else { return follow::step(Follow::Detached { far: false }, event).1 };
        let (next, effect) = follow::step(self.follow.remove(id).unwrap_or_default(), event);
        if next != Follow::Following {
            self.follow.insert(id.to_owned(), next);
        }
        effect
    }

    pub fn moves(&self, id: &str, event: Event) -> bool {
        if self.due(id) {
            return false;
        }
        let now = self.follow.get(id).cloned().unwrap_or_default();
        follow::step(now.clone(), event).0 != now
    }

    pub fn set_far(&mut self, id: &str, far: bool) {
        self.step(Some(id), Event::Far(far));
    }

    pub fn set_at_end(&mut self, id: &str, at: bool) {
        self.step(Some(id), Event::AtEnd(at));
    }
}

pub fn settle<S: TimelineHost>(s: &S, tx: &mut Tx) {
    settle_held(tx, held(s).as_ref());
}

pub fn held<S: TimelineHost>(s: &S) -> Option<(String, String, f32)> {
    let id = s.active_session_id()?;
    let (row, at) = s.ends().place(id)?;
    let mut last = s.ends().held.borrow_mut();
    let at = match last.get(id) {
        Some((r, a)) if *r == row && (a - at).abs() < 1.0 => *a,
        _ => at,
    };
    last.insert(id.to_owned(), (row.clone(), at));
    Some((id.to_owned(), row, at))
}

pub fn settle_held(tx: &mut Tx, held: Option<&(String, String, f32)>) {
    let Some((_, row, at)) = held else {
        tx.settle();
        return;
    };
    tx.instant();
    tx.scroll_key_to(row.clone(), *at);
}

fn rise<S: TimelineHost>(s: &S) -> f32 {
    if s.reduced_motion() { 0.0 } else { s.knobs().get(&crate::knobs::JUMP_RISE) }
}

fn show_look<S: TimelineHost>(s: &S, id: &str, shown: bool) {
    let settle = s.knobs().get(&crate::knobs::JUMP_IN).max(s.knobs().get(&crate::knobs::JUMP_OUT)) as f64;
    if let Some(look) = s.ends().looks.borrow().get(id) {
        look.show(shown, rise(s), s.reduced_motion(), s.clock(), settle);
    }
}

fn far<S: TimelineHost>(id: &str) -> impl Fn(&mut S, bool) -> bool + 'static {
    let id = id.to_owned();
    move |s: &mut S, far| {
        if !s.ends().moves(&id, Event::Far(far)) {
            return false;
        }
        let (was_at_end, was_far) = (s.ends().at_end(&id), s.ends().far(&id));
        s.ends_mut().set_far(&id, far);
        let shown = s.ends().far(&id);
        show_look(s, &id, shown);
        shown != was_far || s.ends().at_end(&id) != was_at_end
    }
}

fn at_end<S: TimelineHost>(id: &str) -> impl Fn(&mut S, bool) -> bool + 'static {
    let id = id.to_owned();
    move |s: &mut S, at| {
        let moved = s.ends().moves(&id, Event::AtEnd(at));
        if moved { s.ends_mut().set_at_end(&id, at); }
        moved
    }
}

pub fn face(p: &Pal, radius: f32) -> El {
    let [far, near, ring, edge] = p.raised;
    let mut button = el()
        .key("jump-latest")
        .role("button")
        .label_static(opencode_i18n::t!("session.messages.jumpToLatest"))
        .size(32.0, 28.0)
        .radius(radius)
        .center();
    if !crate::style::permanent_cpu_canvas() {
        button = button.backdrop_blur(2.0);
    }
    button
        .fill(p.frost)
        .shadow(2.0, 8.0, p.bg_base)
        .box_shadow(edge)
        .box_shadow(ring)
        .box_shadow(near)
        .box_shadow(far)
        .focus_default(p)
        .hover(p.hover)
        .press(p.pressed)
        .hover_motion(Anim::INSTANT, Anim::INSTANT)
        .child(icon(&ARROW_DOWN, 16.0).color(p.text))
}

pub fn timeline_scroll<S: TimelineHost>(s: &S, p: &Pal, id: &str, scroll: El, has_pills: bool) -> El {
    let edge = fade(s, lane(has_pills));
    col()
        .key("timeline-fade")
        .grow(1.0)
        .shrink()
        .w_full()
        .clip_fade_linear(0.0, 0.0, 0.0, edge)
        .child(
            scroll
                .on_far_from_bottom_if(THRESHOLD, s.timeline_frame(), far::<S>(id))
                .on_at_bottom_if(at_end::<S>(id))
                .scroll_bar_styled(crate::palette::scroll_bar(p).hover_target()),
        )
}

pub fn over<S: TimelineHost>(s: &S, p: &Pal, id: &str, scroll: El, pills: Vec<El>, top: f32) -> El {
    let scroll_fade = timeline_scroll(s, p, id, scroll, !pills.is_empty());
    over_scroll(s, p, id, scroll_fade, pills, top).scroll_bar_hover(&format!("scroll-{id}"))
}

pub fn over_scroll<S: TimelineHost>(s: &S, p: &Pal, id: &str, scroll_fade: El, pills: Vec<El>, top: f32) -> El {
    let shown = s.ends().far(id);
    let (enter, leave) = (crate::knobs::jump(s.knobs(), true), crate::knobs::jump(s.knobs(), false));
    let look = s.ends().looks.borrow_mut().entry(id.to_owned()).or_insert_with(|| Look::new(shown, rise(s))).clone();
    show_look(s, id, shown);
    let target = format!("scroll-{id}");
    let session = id.to_owned();
    let mut button = face(p, s.knobs().get(&crate::knobs::CAPSULE_RADIUS))
        .live_opacity(look.fade.smooth_with(enter).rest_with(leave))
        .live_offset(look.rise_out.smooth_with(leave))
        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
            if !s.ends().far(&session) {
                return;
            }
            if s.reduced_motion() {
                s.ends_mut().set_at_end(&session, true);
                tx.scroll_to_bottom_instant(target.clone());
            } else {
                tx.scroll_to_bottom(target.clone());
            }
            if tx.by_keys() {
                s.focus_composer(tx);
            }
        });
    if !shown {
        button = button.inert();
    }
    let button = el().key("jump-rise").live_offset(look.rise_in.smooth_with(enter)).child(button);
    let mut lane = row().key("activity-lane").w_full().max_w(crate::style::dock_w()).min_h(chip_height()).center_y();
    if !s.reduced_motion() {
        lane = lane.animate_layout().animated_changes().motion(opencode_ui::roll::SLIDE);
    }
    let lane = match s.lane_align() {
        Align::Start => lane.children(pills).child(spacer()),
        Align::End => lane.child(spacer()).children(pills),
        Align::Center => lane.child(spacer()).children((!pills.is_empty()).then(|| row().key("activity-centre").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().children(pills))),
    };
    let (lane, centred) = if s.knobs().get(&crate::knobs::JUMP_PLACE) as usize == 1 || s.lane_align() == Align::End {
        (lane, Some(row().key("jump-centre").pin(Some(0.0), None, Some(0.0), Some(LIFT)).center().child(button)))
    } else {
        (lane.child(button), None)
    };
    col()
        .key("timeline-area")
        .grow(1.0)
        .shrink()
        .w_full()
        .child(scroll_fade)
        .child(row().key("jump-lane").pin(Some(0.0), None, Some(0.0), Some(GAP)).px(DOCK_SIDE).center().child(lane))
        .children(centred)
        .children(s.loading_older(id).then(|| row().key("older-loading").pin(Some(0.0), Some(top + 12.0), Some(0.0), None).center()
            .child(activity_ring(p))))
}