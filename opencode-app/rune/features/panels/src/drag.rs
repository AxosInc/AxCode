
use std::cell::RefCell;

use rune::{Drag, El, Phase, Tx, el, text};
use opencode_ui::palette::{Elevate as _, Pal};

use crate::host::PanelsHost;
use crate::state::{bottom_open, move_side_tab, resolve_side_region, select_side_tab, side_open};
use crate::{SESSION_PANES, SessionPane};

pub const DRAG_THRESHOLD: f32 = 4.0;

pub type Rect = [f32; 4];

#[derive(Clone, Debug, PartialEq)]
pub struct DropTarget {
    pub pane: SessionPane,
    pub before: Option<String>,
    pub strip: bool,
    pub rect: Rect,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum PaneDragState {
    #[default]
    Idle,
    Pressed { session: String, key: String, title: String, origin: [f32; 2] },
    Dragging { session: String, key: String, title: String, at: [f32; 2], target: Option<DropTarget> },
}

#[derive(Clone, Debug)]
pub enum PaneDragEvent {
    Down { session: String, key: String, title: String, at: [f32; 2] },
    Move { at: [f32; 2], target: Option<DropTarget> },
    Up,
    Cancel,
    SessionChanged,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PaneDragEffect {
    SuppressClick,
    Drop { key: String, target: DropTarget },
}

impl PaneDragState {
    pub fn transition(&self, event: PaneDragEvent) -> (PaneDragState, Vec<PaneDragEffect>) {
        match (self, event) {
            (Self::Idle, PaneDragEvent::Down { session, key, title, at }) => {
                (Self::Pressed { session, key, title, origin: at }, vec![])
            }
            (Self::Pressed { session, key, title, origin }, PaneDragEvent::Move { at, target }) => {
                if (at[0] - origin[0]).hypot(at[1] - origin[1]) < DRAG_THRESHOLD {
                    return (self.clone(), vec![]);
                }
                (Self::Dragging { session: session.clone(), key: key.clone(), title: title.clone(), at, target }, vec![])
            }
            (Self::Pressed { .. }, PaneDragEvent::Up | PaneDragEvent::Cancel | PaneDragEvent::SessionChanged) => {
                (Self::Idle, vec![])
            }
            (Self::Dragging { session, key, title, .. }, PaneDragEvent::Move { at, target }) => {
                (Self::Dragging { session: session.clone(), key: key.clone(), title: title.clone(), at, target }, vec![])
            }
            (Self::Dragging { key, target, .. }, PaneDragEvent::Up) => {
                let mut effects = vec![PaneDragEffect::SuppressClick];
                if let Some(target) = target {
                    effects.push(PaneDragEffect::Drop { key: key.clone(), target: target.clone() });
                }
                (Self::Idle, effects)
            }
            (Self::Dragging { .. }, PaneDragEvent::Cancel | PaneDragEvent::SessionChanged) => (Self::Idle, vec![]),
            (state, _) => (state.clone(), vec![]),
        }
    }

    pub fn dragging(&self) -> Option<&str> {
        match self {
            Self::Dragging { key, .. } => Some(key),
            _ => None,
        }
    }

    fn key(&self) -> Option<&str> {
        match self {
            Self::Pressed { key, .. } | Self::Dragging { key, .. } => Some(key),
            Self::Idle => None,
        }
    }

    fn session(&self) -> Option<&str> {
        match self {
            Self::Pressed { session, .. } | Self::Dragging { session, .. } => Some(session),
            Self::Idle => None,
        }
    }
}

pub type StripZone = (SessionPane, Rect, Vec<(String, Rect)>);

#[derive(Clone, Debug, Default)]
pub struct Zones {
    pub strips: Vec<StripZone>,
    pub contents: Vec<(SessionPane, Rect)>,
    pub chat: Option<Rect>,
    pub row: Option<Rect>,
    pub shown: Vec<SessionPane>,
}

#[derive(Default)]
pub struct PaneDrag {
    pub state: PaneDragState,
    pub zones: RefCell<Zones>,
    suppress_click: bool,
}

impl PaneDrag {
    pub fn dragging(&self) -> Option<&str> {
        self.state.dragging()
    }

    pub fn active(&self) -> bool {
        !matches!(self.state, PaneDragState::Idle)
    }

    pub fn take_suppressed(&mut self) -> bool {
        std::mem::take(&mut self.suppress_click)
    }
}

fn inside(r: Rect, [x, y]: [f32; 2]) -> bool {
    r[2] > 0.0 && r[3] > 0.0 && x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3]
}

fn hit(z: &Zones, at: [f32; 2], key: &str) -> Option<DropTarget> {
    if let Some((pane, bounds, tabs)) = z.strips.iter().find(|(_, r, _)| inside(*r, at)) {
        let tabs: Vec<&(String, Rect)> = tabs.iter().filter(|(k, _)| k != key).collect();
        let next = tabs.iter().find(|(_, r)| at[0] < r[0] + r[2] / 2.0);
        let anchor = next.or(tabs.last()).map(|(_, r)| *r);
        let rect = match anchor {
            Some(a) => {
                let edge = if next.is_some() { a[0] } else { a[0] + a[2] };
                [(edge - 1.0).max(bounds[0]).min(bounds[0] + bounds[2] - 2.0), a[1] + 2.0, 2.0, a[3] - 4.0]
            }
            None => [bounds[0] + 12.0, bounds[1] + 12.0, 2.0, bounds[3] - 24.0],
        };
        return Some(DropTarget { pane: *pane, before: next.map(|(k, _)| k.clone()), strip: true, rect });
    }
    if let Some((pane, r)) = z.contents.iter().find(|(_, r)| inside(*r, at)) {
        if *pane == SessionPane::Side && !z.shown.contains(&SessionPane::Split) && at[1] > r[1] + r[3] / 2.0 {
            return Some(DropTarget {
                pane: SessionPane::Split,
                before: None,
                strip: false,
                rect: [r[0], r[1] + r[3] / 2.0, r[2], r[3] / 2.0],
            });
        }
        return Some(DropTarget { pane: *pane, before: None, strip: false, rect: *r });
    }
    let (chat, row) = (z.chat?, z.row?);
    if z.shown.contains(&SessionPane::Bottom) || !inside(chat, at) || at[1] < chat[1] + chat[3] - chat[3] / 4.0 {
        return None;
    }
    let h = 280.0f32.min(row[3] / 3.0);
    Some(DropTarget { pane: SessionPane::Bottom, before: None, strip: false, rect: [row[0], row[1] + row[3] - h, row[2], h] })
}

fn dispatch_pane_drag(host: &mut dyn PanelsHost, event: PaneDragEvent, tx: &mut Tx) -> bool {
    let (drawn, effects) = {
        let drag = &mut host.side_mut().pane_drag;
        let was = drag.state.dragging().is_some();
        let (next, effects) = drag.state.transition(event);
        drag.state = next;
        let drawn = was || drag.state.dragging().is_some() || !effects.is_empty();
        (drawn, effects)
    };
    for effect in effects {
        match effect {
            PaneDragEffect::SuppressClick => host.side_mut().pane_drag.suppress_click = true,
            PaneDragEffect::Drop { key, target } => {
                move_side_tab(host, &key, target.pane, target.before.as_deref(), tx);
                host.side_mut().active_pane_focus = target.pane;
            }
        }
    }
    if drawn {
        tx.instant();
    }
    drawn
}

pub fn choose_side_new_tab(host: &mut dyn PanelsHost, pane: SessionPane, id: &str, tx: &mut Tx) {
    tx.instant();
    let side = host.side_mut();
    side.chosen_new_tab.insert(pane, id.to_owned());
    side.focus.press();
    side.active_pane_focus = pane;
}

pub fn side_new_tab_gesture(host: &mut dyn PanelsHost, pane: SessionPane, id: &str, shown: bool, d: &Drag, tx: &mut Tx) {
    match d.phase {
        Phase::Down => {
            let selects = !opencode_ui::style::touch_controls();
            host.side_mut().pane_drag.suppress_click = selects;
            if selects && !shown {
                return choose_side_new_tab(host, pane, id, tx);
            }
        }
        Phase::Up if d.cancelled() || !((0.0..=d.w).contains(&d.x) && (0.0..=d.h).contains(&d.y)) => {
            host.side_mut().pane_drag.suppress_click = false;
        }
        _ => {}
    }
    tx.live_only();
}

pub fn side_tab_gesture(
    host: &mut dyn PanelsHost,
    key: &str,
    title: &str,
    draggable: bool,
    shown: bool,
    d: &Drag,
    tx: &mut Tx,
) {
    let at = d.window_point();
    let session = host.active_session_id().unwrap_or_default().to_owned();
    let drawn = match d.phase {
        Phase::Down => {
            let selects = !opencode_ui::style::touch_controls();
            host.side_mut().pane_drag.suppress_click = selects;
            let drawn = draggable
                && dispatch_pane_drag(
                    host,
                    PaneDragEvent::Down { session, key: key.to_owned(), title: title.to_owned(), at },
                    tx,
                );
            if selects && !shown {
                select_side_tab(host, key, tx);
            }
            drawn || (selects && !shown)
        }
        Phase::Move if !draggable => false,
        Phase::Move if host.side().pane_drag.state.session().is_some_and(|s| s != session) => {
            dispatch_pane_drag(host, PaneDragEvent::SessionChanged, tx)
        }
        Phase::Move => {
            let target = {
                let drag = &host.side().pane_drag;
                drag.state.key().and_then(|k| hit(&drag.zones.borrow(), at, k))
            };
            dispatch_pane_drag(host, PaneDragEvent::Move { at, target }, tx)
        }
        Phase::Up => {
            if d.cancelled() || !((0.0..=d.w).contains(&d.x) && (0.0..=d.h).contains(&d.y)) {
                host.side_mut().pane_drag.suppress_click = false;
            }
            let event = if d.cancelled() { PaneDragEvent::Cancel } else { PaneDragEvent::Up };
            draggable && dispatch_pane_drag(host, event, tx)
        }
    };
    if !drawn {
        tx.live_only();
    }
}

pub fn note_zones(host: &dyn PanelsHost) {
    if !host.side().pane_drag.active() {
        return;
    }
    let rect = |key: &str| rune::memo::layout(key);
    let reg = resolve_side_region(host);
    let chat = rect("panel");
    let row = chat.zip(rect("window")).map(|(c, w)| [c[0], c[1], w[0] + w[2] - 8.0 - c[0], c[3]]);
    let mut z = Zones { chat, row, ..Zones::default() };
    for pane in SESSION_PANES {
        let slug = pane.name();
        let entries = reg.as_ref().map(|r| r.pane_entries(pane)).unwrap_or_default();
        if !entries.is_empty() {
            z.shown.push(pane);
        }
        let visible = match pane {
            SessionPane::Bottom => bottom_open(host),
            _ => side_open(host),
        };
        if !visible {
            continue;
        }
        if let Some(strip) = rect(&format!("side-tabs-{slug}")) {
            let tabs = entries
                .iter()
                .filter_map(|e| Some((e.key.clone(), rect(&format!("side-tab-{}", crate::view::safe_id(&e.key)))?)))
                .collect();
            z.strips.push((pane, strip, tabs));
        }
        if let Some(content) = rect(&format!("pane-{slug}")) {
            z.contents.push((pane, content));
        }
    }
    *host.side().pane_drag.zones.borrow_mut() = z;
}

pub fn layer(host: &dyn PanelsHost, p: &Pal) -> Option<El> {
    let PaneDragState::Dragging { title, at, target, .. } = &host.side().pane_drag.state else { return None };
    let accent = p.v2.icon_accent;
    let mut layer = el().key("pane-drag-layer").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert();
    if let Some(t) = target {
        let [x, y, w, h] = t.rect;
        let mark = el().key(if t.strip { "pane-drop-indicator" } else { "pane-drop-zone" }).absolute(x, y).unmirrored().size(w, h);
        let mark = if t.strip {
            mark.radius(w.min(h) / 2.0).fill(accent)
        } else {
            mark.radius(10.0).border(1.0, accent).fill(accent.alpha(0.12))
        };
        layer = layer.child(mark);
    }
    let chip = el()
        .key("pane-drag-title")
        .absolute(at[0] + 12.0, at[1] + 12.0)
        .unmirrored()
        .paint_contained_self()
        .max_w(240.0)
        .h(28.0)
        .px(10.0)
        .center_y()
        .radius(6.0)
        .fill(p.bg_base)
        .elevate(p.raised)
        .opacity(0.9)
        .child(text(title.clone()).font(rune::TextStyle::new(13.0, 400.0).lh(16.0)).color(p.text).truncate());
    Some(layer.child(chip))
}