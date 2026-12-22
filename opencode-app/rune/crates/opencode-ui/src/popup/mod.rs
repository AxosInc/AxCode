
use std::cell::RefCell;
use std::rc::Rc;

use rune::{El, TextEdit, TextStyle, Tx};
use rune_knobs::Knobs;
use crate::palette::Pal;
use crate::popover::{self, MENU};

pub mod focus;
mod keys;
mod menu;
pub mod native;
mod rows;
mod search;
mod standard;
mod state;
mod submenu;
pub mod trigger;
mod view;

pub use keys::key;
pub use menu::{Indicator, Item, Menu};
pub use rune::{Align, PopupAnchor, PopupItem, PopupMenu, Side};
pub use state::{dismiss, open, open_drawn, open_searchable, open_with_field, poll, set_highlight};
pub use trigger::{MenuButton, menu_button};
pub use view::{surface, view};

pub const NATIVE: bool = cfg!(target_os = "macos");

pub const PRESS_ON_DOWN: bool = true;

pub(super) const MAX_H: f32 = 2.0 * MENU.inset + 11.5 * MENU.row_h;

pub(super) const MIN_W: f32 = 96.0;

pub(super) const CARD: popover::Look = popover::Look { row_gap: 2.0, pad_l: 8.0, pad_r: 8.0, ..MENU };

pub(super) const SELECT: popover::Look = popover::Look { inset: 4.0, row_gap: 2.0, ..MENU };
pub(super) const SELECT_MAX_H: f32 = 192.0;
pub(super) const SELECT_MIN_W: f32 = 160.0;

pub(super) const CONTEXT_MIN_W: f32 = 160.0;

pub(super) const GAP: f32 = 2.0;

pub(super) const GROUP_H: f32 = 28.0;
pub(super) const GROUP: TextStyle = TextStyle::new(11.0, 530.0).lh(14.0).tracking(0.05);

pub(super) const SURFACE: &str = "popup-menu";

pub trait PopupHost: Sized {
    fn popup(&self) -> &Popup<Self>;

    fn popup_mut(&mut self) -> &mut Popup<Self>;

    fn knobs(&self) -> &Knobs;

    fn clock(&self) -> f64;

    fn on_focus_taken(&mut self) {}

    fn max_width(&self) -> Option<f32> {
        None
    }

    fn project_badge(&self, _p: &Pal, _dir: &str) -> Option<El> {
        None
    }

    fn status_indicator(&self, p: &Pal, indicator: Indicator) -> El {
        rows::status_mark(p, indicator)
    }

    fn hairline(&self) -> f32 {
        let scale = crate::scroller::device_scale();
        scale.floor().max(1.0) / scale
    }

    fn over_modal(&self) -> bool {
        false
    }

    fn menu_footer(&self, _p: &Pal, _menu: &Menu) -> Vec<El> {
        Vec::new()
    }
}

pub(super) type Pick<S> = Box<dyn FnOnce(&mut S, Option<&str>, &mut Tx)>;
pub(super) type SearchRows<S> = Rc<dyn Fn(&S, &str) -> Menu>;

pub(super) struct Search<S> {
    pub(super) placeholder: String,
    pub(super) rows: SearchRows<S>,
    pub(super) field: Option<Field<S>>,
}

impl<S> Clone for Search<S> {
    fn clone(&self) -> Self {
        Self { placeholder: self.placeholder.clone(), rows: Rc::clone(&self.rows), field: self.field.clone() }
    }
}

pub(super) struct Field<S> {
    pub(super) lead: Rc<dyn Fn(&S, &Pal) -> El>,
    pub(super) changed: Rc<dyn Fn(&mut S, &str, &mut Tx)>,
    pub(super) radio: Rc<dyn Fn(&mut S, &str, &mut Tx)>,
}

impl<S> Clone for Field<S> {
    fn clone(&self) -> Self {
        Self { lead: Rc::clone(&self.lead), changed: Rc::clone(&self.changed), radio: Rc::clone(&self.radio) }
    }
}

pub(super) struct Shown<S> {
    pub(super) menu: Menu,
    pub(super) anchor: PopupAnchor,
    pub(super) active: Option<usize>,
    pub(super) subs: Vec<SubOpen>,
    pub(super) opened: focus::Opened,
    pub(super) search: Option<Search<S>>,
    pub(super) highlight: Option<Rc<dyn Fn(&mut S, &str)>>,
    pub(super) pick: Pick<S>,
}

impl<S> Shown<S> {
    pub(super) fn holds_focus(&self) -> bool {
        self.search.as_ref().is_none_or(|x| x.field.is_some())
    }

    pub(super) fn menu_at(&self, level: usize) -> Option<&Menu> {
        self.subs.get(..level)?.iter().try_fold(&self.menu, |m, o| m.sub_at(o.at))
    }

    pub(super) fn active_at(&self, level: usize) -> Option<usize> {
        if level == 0 { self.active } else { self.subs.get(level - 1)?.active }
    }

    pub(super) fn set_active(&mut self, level: usize, n: usize) {
        if level == 0 {
            self.active = Some(n);
        } else if let Some(o) = self.subs.get_mut(level - 1) {
            o.active = Some(n);
        }
    }

    pub(super) fn key_level(&self) -> usize {
        self.subs.iter().take_while(|o| o.active.is_some()).count()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SubOpen {
    pub(super) at: usize,
    pub(super) active: Option<usize>,
}

pub struct Popup<S> {
    pub(super) shown: Option<Shown<S>>,
    pub(super) query: TextEdit,
    pub(super) remembered: Option<String>,
    pub(super) press: trigger::Press,
    pub(super) native: native::State,
    pub(super) rows: RefCell<Vec<(String, [f32; 4])>>,
    pub(super) targets: RefCell<Vec<submenu::Target>>,
    pub(super) pointer: std::cell::Cell<[[f32; 2]; 2]>,
    pub(super) submenu: submenu::State,
}

impl<S> Default for Popup<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S> Popup<S> {
    pub fn new() -> Self {
        Self {
            shown: None,
            query: TextEdit::default(),
            remembered: None,
            press: trigger::Press::Idle,
            native: native::State::Closed,
            rows: RefCell::new(Vec::new()),
            targets: RefCell::new(Vec::new()),
            pointer: std::cell::Cell::new([[0.0; 2]; 2]),
            submenu: submenu::State::Steady,
        }
    }

    pub fn is_open(&self) -> bool {
        self.shown.is_some()
    }

    pub fn tag_str(&self) -> Option<&str> {
        self.shown.as_ref().and_then(|s| s.menu.tag_str())
    }

    pub fn holds_focus(&self) -> bool {
        self.shown.as_ref().is_some_and(Shown::holds_focus)
    }

    pub(super) fn edits(&self) -> bool {
        self.shown.as_ref().is_some_and(|m| m.search.as_ref().is_some_and(|x| x.field.is_some()))
    }

    pub fn remembered(&self) -> Option<&str> {
        self.remembered.as_deref()
    }

    pub fn open_at(&self, key: &str) -> bool {
        self.shown.as_ref().is_some_and(|m| matches!(&m.anchor, PopupAnchor::Key(k) if k == key))
    }
}