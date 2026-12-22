
use rune::{Align, Icon, PopupItem, PopupMenu, Side, TextStyle};
use crate::popover::{self, MENU};

use super::{GROUP, MAX_H, MIN_W, SELECT_MAX_H, SELECT_MIN_W};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Indicator {
    Healthy,
    Unreachable,
    Unknown,
    Auth,
    Connecting,
    Incompatible,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) enabled: bool,
    pub(super) checked: bool,
    pub(super) radio: bool,
    pub(super) danger: bool,
    pub(super) project: Option<String>,
    pub(super) shortcut: Option<String>,
    pub(super) keycaps: Vec<String>,
    pub(super) glyph: Option<Glyph>,
    pub(super) detail: bool,
    pub(super) diff: Option<(u32, u32)>,
    pub(super) hint: Option<String>,
    pub(super) note: Option<String>,
    pub(super) medium: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Glyph {
    Ink(&'static Icon),
    Weak(&'static Icon),
    App(&'static str),
    Slot(&'static Icon),
    Status(Indicator),
    Swatch([rune::Color; 2], [rune::Color; 2]),
}

impl Glyph {
    pub(super) fn mono(self) -> Option<&'static Icon> {
        match self {
            Glyph::Ink(g) | Glyph::Weak(g) | Glyph::Slot(g) => Some(g),
            Glyph::App(_) | Glyph::Status(_) | Glyph::Swatch(..) => None,
        }
    }
}

impl PartialEq for Glyph {
    fn eq(&self, other: &Glyph) -> bool {
        match (self, other) {
            (Glyph::Ink(a), Glyph::Ink(b)) | (Glyph::Weak(a), Glyph::Weak(b)) | (Glyph::Slot(a), Glyph::Slot(b)) => std::ptr::eq(*a, *b),
            (Glyph::App(a), Glyph::App(b)) => a == b,
            (Glyph::Status(a), Glyph::Status(b)) => a == b,
            (Glyph::Swatch(a, x), Glyph::Swatch(b, y)) => a == b && x == y,
            _ => false,
        }
    }
}

impl Item {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Item {
        Item {
            id: id.into(),
            title: title.into(),
            enabled: true,
            checked: false,
            radio: false,
            danger: false,
            project: None,
            shortcut: None,
            keycaps: Vec::new(),
            glyph: None,
            detail: false,
            diff: None,
            hint: None,
            note: None,
            medium: false,
        }
    }

    pub fn medium(mut self) -> Item {
        self.medium = true;
        self
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn slot_icon(mut self, glyph: &'static Icon) -> Item {
        self.glyph = Some(Glyph::Slot(glyph));
        self
    }

    pub fn swatch(mut self, light: [rune::Color; 2], dark: [rune::Color; 2]) -> Item {
        self.glyph = Some(Glyph::Swatch(light, dark));
        self
    }

    pub fn status(mut self, indicator: Indicator) -> Item {
        self.glyph = Some(Glyph::Status(indicator));
        self
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Item {
        self.hint = Some(hint.into());
        self
    }

    pub fn note(mut self, note: impl Into<String>) -> Item {
        self.note = Some(note.into());
        self
    }

    pub fn enabled(mut self, on: bool) -> Item {
        self.enabled = on;
        self
    }

    pub fn radio(mut self, on: bool) -> Item {
        self.radio = true;
        self.checked = on;
        self
    }

    pub fn checked(mut self, on: bool) -> Item {
        self.checked = on;
        self
    }

    pub fn danger(mut self, on: bool) -> Item {
        self.danger = on;
        self
    }

    pub fn project(mut self, dir: impl Into<String>) -> Item {
        self.project = Some(dir.into());
        self
    }

    pub fn icon(mut self, glyph: &'static Icon) -> Item {
        self.glyph = Some(Glyph::Ink(glyph));
        self
    }

    pub fn weak_icon(mut self, glyph: &'static Icon) -> Item {
        self.glyph = Some(Glyph::Weak(glyph));
        self
    }

    pub fn app_icon(mut self, id: &'static str) -> Item {
        self.glyph = Some(Glyph::App(id));
        self
    }

    pub fn detail(mut self) -> Item {
        self.detail = true;
        self.enabled = false;
        self
    }

    pub fn diff(mut self, added: u32, removed: u32) -> Item {
        self.diff = Some((added, removed));
        self
    }

    pub fn keycaps(mut self, caps: Vec<String>) -> Item {
        self.shortcut = (!caps.is_empty()).then(|| caps.join("+"));
        self.keycaps = caps;
        self
    }

    pub fn shortcut(mut self, keys: impl Into<String>) -> Item {
        let keys = keys.into();
        self.shortcut = (!keys.is_empty()).then_some(keys);
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Entry {
    Item(Item),
    Separator,
    Group(String),
    Sub(Box<Sub>),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Sub {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) menu: Menu,
    pub(super) glyph: Option<Glyph>,
    pub(super) enabled: bool,
    pub(super) split_at: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Look {
    #[default]
    Menu,
    Standard,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub(super) label: String,
    pub(super) entries: Vec<Entry>,
    pub(super) selected: Option<String>,
    pub(super) align: Align,
    pub(super) min_w: f32,
    pub(super) width: Option<f32>,
    pub(super) max_h: f32,
    pub(super) look: Look,
    pub(super) side: Side,
    pub(super) remembers_focus: bool,
    pub(super) gap: Option<f32>,
    pub(super) item_inset: Option<f32>,
    pub(super) item_end: Option<f32>,
    pub(super) card: bool,
    pub(super) select: bool,
    pub(super) pointer_trigger: bool,
    pub(super) tag: Option<String>,
}

impl Menu {
    pub fn new(label: impl Into<String>) -> Menu {
        Menu {
            label: label.into(),
            entries: Vec::new(),
            selected: None,
            align: Align::Start,
            min_w: MIN_W,
            width: None,
            max_h: MAX_H,
            look: Look::Menu,
            side: Side::Bottom,
            remembers_focus: false,
            gap: None,
            item_inset: None,
            item_end: None,
            card: false,
            select: false,
            pointer_trigger: false,
            tag: None,
        }
    }

    pub fn tag(mut self, tag: impl Into<String>) -> Menu {
        self.tag = Some(tag.into());
        self
    }

    pub fn tag_str(&self) -> Option<&str> {
        self.tag.as_deref()
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn picker<I: Into<String>, T: Into<String>>(label: impl Into<String>, options: impl IntoIterator<Item = (I, T)>, selected: &str) -> Menu {
        Menu::picker_some(label, options.into_iter().map(|(id, title)| (id, title, true)), selected)
    }

    pub fn picker_some<I: Into<String>, T: Into<String>>(label: impl Into<String>, options: impl IntoIterator<Item = (I, T, bool)>, selected: &str) -> Menu {
        let items = options.into_iter().map(|(id, title, enabled)| {
            let id = id.into();
            let on = id == selected;
            Item::new(id, title).checked(on).enabled(enabled)
        });
        Menu { selected: Some(selected.to_owned()), min_w: SELECT_MIN_W, max_h: SELECT_MAX_H, select: true, align: Align::End, ..Menu::new(label) }.items(items)
    }

    pub fn item(mut self, item: Item) -> Menu {
        self.entries.push(Entry::Item(item));
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = Item>) -> Menu {
        self.entries.extend(items.into_iter().map(Entry::Item));
        self
    }

    pub fn separator(mut self) -> Menu {
        self.entries.push(Entry::Separator);
        self
    }

    pub fn group(mut self, title: impl Into<String>) -> Menu {
        self.entries.push(Entry::Group(title.into()));
        self
    }

    pub fn width(mut self, w: f32) -> Menu {
        self.width = Some(w);
        self
    }

    pub fn rows_before_scroll(mut self, rows: f32) -> Menu {
        self.max_h = 2.0 * MENU.inset + rows * MENU.row_h;
        self
    }

    pub fn submenu(mut self, id: impl Into<String>, title: impl Into<String>, menu: Menu) -> Menu {
        self.entries.push(Entry::Sub(Box::new(Sub { id: id.into(), title: title.into(), menu, glyph: None, enabled: true, split_at: None })));
        self
    }

    pub fn submenu_enabled(mut self, id: impl Into<String>, title: impl Into<String>, enabled: bool, menu: Menu) -> Menu {
        self.entries.push(Entry::Sub(Box::new(Sub { id: id.into(), title: title.into(), menu, glyph: None, enabled, split_at: None })));
        self
    }

    pub fn submenu_icon(mut self, id: impl Into<String>, title: impl Into<String>, glyph: &'static Icon, menu: Menu) -> Menu {
        self.entries.push(Entry::Sub(Box::new(Sub { id: id.into(), title: title.into(), menu, glyph: Some(Glyph::Ink(glyph)), enabled: true, split_at: None })));
        self
    }

    pub fn submenu_path(mut self, id: impl Into<String>, path: impl Into<String>, glyph: &'static Icon, menu: Menu) -> Menu {
        let title = path.into();
        let split_at = title.rfind(['/', '\\']).filter(|&i| i > 0);
        self.entries.push(Entry::Sub(Box::new(Sub { id: id.into(), title, menu, glyph: Some(Glyph::Ink(glyph)), enabled: true, split_at })));
        self
    }

    pub fn above(mut self) -> Menu {
        self.side = Side::Top;
        self
    }

    pub fn min_width(mut self, w: f32) -> Menu {
        self.min_w = w;
        self
    }

    pub fn hug(mut self) -> Menu {
        self.width = Some(hug_width(&self).max(self.min_w));
        self
    }

    pub fn align(mut self, align: Align) -> Menu {
        self.align = align;
        self
    }

    pub fn gap(mut self, gap: f32) -> Menu {
        self.gap = Some(gap);
        self
    }

    pub fn item_inset(mut self, pad: f32) -> Menu {
        self.item_inset = Some(pad);
        self
    }

    pub fn item_end(mut self, pad: f32) -> Menu {
        self.item_end = Some(pad);
        self
    }

    pub fn card(mut self) -> Menu {
        self.card = true;
        self
    }

    pub fn pointer_trigger(mut self) -> Menu {
        self.pointer_trigger = true;
        self
    }

    pub fn standard(mut self, min_w: f32) -> Menu {
        self.look = Look::Standard;
        self.min_w = min_w;
        self
    }

    pub fn remembers_focus(mut self) -> Menu {
        self.remembers_focus = true;
        self
    }

    pub fn native(&self) -> PopupMenu {
        let menu = self.entries.iter().fold(PopupMenu::new(), |m, e| match e {
            Entry::Item(i) => m.item(PopupItem::new(i.id.clone(), i.title.clone()).enabled(i.enabled).checked(i.checked)),
            Entry::Separator => m.separator(),
            Entry::Group(title) => m.item(PopupItem::new(format!("group-{title}"), title.clone()).enabled(false)),
            Entry::Sub(sub) if sub.enabled => m.submenu(sub.title.clone(), sub.menu.native()),
            Entry::Sub(sub) => m.item(PopupItem::new(sub.id.clone(), sub.title.clone()).enabled(false)),
        });
        match &self.selected {
            Some(id) => menu.selected(id.clone()),
            None => menu,
        }
    }

    pub(super) fn item_at(&self, n: usize) -> Option<&Item> {
        match self.entries.get(n)? {
            Entry::Item(i) => Some(i),
            _ => None,
        }
    }

    pub(super) fn sub_at(&self, n: usize) -> Option<&Menu> {
        match self.entries.get(n)? {
            Entry::Sub(sub) if sub.enabled => Some(&sub.menu),
            _ => None,
        }
    }

    pub(super) fn title_at(&self, n: usize) -> Option<&str> {
        match self.entries.get(n)? {
            Entry::Item(i) => Some(&i.title),
            Entry::Sub(sub) => Some(&sub.title),
            _ => None,
        }
    }

    pub(super) fn offered(&self) -> Vec<usize> {
        (0..self.entries.len()).filter(|&n| self.item_at(n).is_some_and(|i| i.enabled) || self.sub_at(n).is_some()).collect()
    }
}

pub(super) fn row_key(id: &str) -> String {
    format!("popup-item-{id}")
}

pub(super) fn key_at(menu: &Menu, n: usize) -> Option<String> {
    match menu.entries.get(n)? {
        Entry::Item(i) => Some(row_key(&i.id)),
        Entry::Sub(sub) => Some(row_key(&sub.id)),
        _ => None,
    }
}

pub(super) fn hug_width(menu: &Menu) -> f32 {
    let label = TextStyle::new(13.0, 440.0).lh(16.0).tracking(-0.04);
    let w = |s: &str, st| rune::text::measure(s, &[], st, None).0;
    let rows = menu.entries.iter().map(|e| match e {
        Entry::Item(i) => {
            let words = |s: &Option<String>, prefix: &str, gap: f32| s.as_deref().map_or(0.0, |t| gap + w(&format!("{prefix}{t}"), label));
            let check = if i.checked || matches!(i.glyph, Some(Glyph::Status(_))) { MENU.gap + 16.0 } else { 0.0 };
            i.glyph.map_or(0.0, |_| 16.0 + MENU.gap)
                + w(&i.title, label)
                + i.shortcut.as_deref().map_or(0.0, |k| MENU.gap + w(k, popover::HINT))
                + words(&i.hint, "· ", 4.0)
                + words(&i.note, "", MENU.gap)
                + check
        }
        Entry::Group(t) => w(t, GROUP),
        Entry::Sub(sub) => sub.glyph.map_or(0.0, |_| 16.0 + MENU.gap) + w(&sub.title, label) + MENU.gap + 16.0,
        Entry::Separator => 0.0,
    });
    rows.fold(0.0, f32::max) + menu.item_inset.unwrap_or(MENU.pad_l) + menu.item_end.unwrap_or(MENU.pad_r) + 2.0 * MENU.inset
}