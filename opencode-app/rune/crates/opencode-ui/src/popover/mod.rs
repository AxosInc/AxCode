
pub mod motion;
pub mod nav;
mod slide;

use std::ops::Range;

use rune::{Align, Color, El, Side, Span, TextEdit, TextStyle, Transition, Tx, col, el, icon, rich, row, text};
use rune_kit::ScrollBar as _;
use rune_knobs::Knobs;
use rune_theme_opencode::icons as ic;

use crate::palette::{Elevate as _, Pal};
use crate::style::{UI, UI_MED};

pub use nav::{Highlight, HighlightEvent, Lit, Nav, cycle, nav, nav_step, nav_step_tx, nav_tx};
pub use slide::jump as jump_highlight;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub inset: f32,
    pub row_radius: f32,
    pub row_h: f32,
    pub row_gap: f32,
    pub pad_l: f32,
    pub pad_r: f32,
    pub gap: f32,
    pub head: f32,
}

pub const MENU: Look = Look { inset: 2.0, row_radius: 4.0, row_h: 28.0, row_gap: 0.0, pad_l: 12.0, pad_r: 6.0, gap: 8.0, head: 16.0 };

pub const LIST: Look = Look { inset: 6.0, row_radius: 6.0, row_h: 32.0, row_gap: 2.0, pad_l: 8.0, pad_r: 3.0, gap: 6.0, head: 16.0 };

pub const SEARCH_H: f32 = 28.0;

pub const SLOT: f32 = 16.0;

pub const HEADER: TextStyle = TextStyle::new(12.0, 440.0).lh(18.0);
pub const HINT: TextStyle = TextStyle::new(11.0, 530.0).lh(11.0);
const BADGE: TextStyle = TextStyle::new(11.0, 530.0).lh(11.0);

impl Look {
    pub fn label_x(&self) -> f32 {
        self.pad_l
    }

    pub fn radius(&self) -> f32 {
        self.inset + self.row_radius
    }
}

pub fn lit(p: &Pal, on: bool) -> Color {
    if on { p.row_active } else { Color::TRANSPARENT }
}

pub fn surface<S: 'static>(p: &Pal, look: Look, key: impl Into<String>, label: impl Into<String>) -> El {
    col()
        .key(key)
        .role("menu")
        .label(label)
        .radius(look.radius())
        .fill(p.layer1)
        .elevate(p.floating)
        .transition(Transition::none())
        .motion(rune::Spring::NONE)
        .instant_changes()
        .on_press(|_: &mut S| {})
}

pub fn place(k: &Knobs, surface: El, anchor: &str, side: Side, align: Align, gap: f32) -> El {
    surface.transition(motion::transition(k, side, align)).anchored_fit(anchor.to_owned(), side, align, gap).anchored_round()
}

pub fn scrim<S: 'static>(k: &Knobs, key: impl Into<String>, close: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let closes = motion::closes(k);
    el().key(key)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .focusable(false)
        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
            if closes {
                tx.color_motion(rune::Spring::NONE);
            } else {
                tx.instant();
            }
            close(s, tx);
        })
}

pub fn scrim_with<S: 'static>(
    key: impl Into<String>,
    knobs: impl Fn(&S) -> &Knobs + 'static,
    close: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    el().key(key)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .focusable(false)
        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
            motion::closing(knobs(s), tx);
            close(s, tx);
        })
}

pub fn search_field(p: &Pal, key: &str, edit: &TextEdit, placeholder: &str) -> El {
    crate::style::field(edit, UI)
        .key(key.to_owned())
        .single_line()
        .truncate_fade()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .animate_edit_layout()
        .color(p.text)
        .placeholder(placeholder.to_owned(), p.faint)
        .caret(p.text, p.selection).selection_style(p.field_selection)
}

pub fn search_row(p: &Pal, key: &str, field: El, trailing: Vec<El>) -> El {
    let value = row().key("search-value").grow(1.0).shrink().min_w(0.0).h_full().gap(6.0).center_y()
        .child(row().key("search-glass").w(24.0).pl(8.0).h_full().center_y().child(icon(&ic::MAGNIFYING_GLASS, SLOT).color(p.icon_muted)))
        .child(field);
    let field = row().key("search").h(SEARCH_H).w_full().pr(2.0).gap(8.0).center_y()
        .child(value)
        .children((!trailing.is_empty()).then(|| row().key("search-trailing").gap(4.0).center_y().children(trailing)));
    col().key(key.to_owned()).w_full().pt(LIST.inset).gap(LIST.inset)
        .child(row().w_full().px(LIST.inset).child(field))
        .child(rune::hairline(p.border).key("search-rule").w_full())
}

pub fn search_button<S: 'static>(p: &Pal, key: &str, glyph: &'static rune::Icon, label: &str, press: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    row().key(key.to_owned()).role("button").label(label.to_owned()).help(label.to_owned())
        .size(24.0, 24.0).center().radius(6.0).hover(p.hover).press(p.pressed)
        .on_press_tx(press)
        .child(icon(glyph, SLOT).color(p.icon_muted))
}

pub fn divider(p: &Pal, key: &str) -> El {
    el().key(key.to_owned()).h(0.5).w_full().fill(p.border_muted)
}

pub fn badge(p: &Pal, label: &str) -> El {
    row().key(format!("badge-{label}")).h(16.0).px(4.0).center().radius(2.0).fill(p.layer2).border(0.5, p.border)
        .child(text(label.to_owned()).font(BADGE).color(p.muted))
}

pub fn hint(p: &Pal, keys: &str) -> El {
    text(keys.to_owned()).key("hint").font(HINT).color(p.faint)
}

pub struct Opt {
    pub key: String,
    pub label: String,
    pub role: &'static str,
    pub active: bool,
    pub checked: bool,
    pub lead: Option<El>,
    pub after: Vec<El>,
    pub trailing: Vec<El>,
    pub slides: bool,
    pub danger: bool,
    pub disabled: bool,
    pub mark: Option<Range<usize>>,
    pub medium: bool,
    pub middle_split: Option<usize>,
}

impl Opt {
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Opt {
        Opt { key: key.into(), label: label.into(), role: "menuitemradio", active: false, checked: false, lead: None, after: vec![], trailing: vec![], slides: false, danger: false, disabled: false, mark: None, medium: false, middle_split: None }
    }
    pub fn mark(mut self, r: Option<Range<usize>>) -> Opt { self.mark = r; self }
    pub fn medium(mut self, on: bool) -> Opt { self.medium = on; self }
    pub fn middle_split(mut self, at: Option<usize>) -> Opt { self.middle_split = at; self }
    pub fn danger(mut self, on: bool) -> Opt { self.danger = on; self }
    pub fn disabled(mut self, on: bool) -> Opt { self.disabled = on; self }
    pub fn role(mut self, r: &'static str) -> Opt { self.role = r; self }
    pub fn active(mut self, on: bool) -> Opt { self.active = on; self }
    pub fn slides(mut self) -> Opt { self.slides = true; self }
    pub fn checked(mut self, on: bool) -> Opt { self.checked = on; self }
    pub fn lead(mut self, e: El) -> Opt { self.lead = Some(e); self }
    pub fn after(mut self, e: El) -> Opt { self.after.push(e); self }
    pub fn trailing(mut self, e: El) -> Opt { self.trailing.push(e); self }
}

pub fn option<S: 'static>(p: &Pal, look: Look, o: Opt, hover: impl Fn(&mut S) + 'static, pick: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    option_tx(p, look, o, move |s: &mut S, _: &mut Tx| hover(s), pick)
}

pub fn option_tx<S: 'static>(p: &Pal, look: Look, o: Opt, hover: impl Fn(&mut S, &mut Tx) + 'static, pick: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let slides = o.slides;
    let r = row()
        .key(o.key)
        .role(o.role)
        .transition(Transition::none())
        .label(o.label.clone())
        .h(look.row_h)
        .w_full()
        .pl(look.pad_l)
        .pr(look.pad_r)
        .gap(look.gap)
        .center_y()
        .radius(look.row_radius)
        .fill(lit(p, o.active && !o.slides && !o.disabled));
    let r = if o.disabled {
        r.disabled(true).opacity(0.5)
    } else {
        r
            .press(p.pressed)
            .on_hover_change(move |s: &mut S, inside, tx: &mut Tx| {
                if inside {
                    tx.instant();
                    if slides { slide::jump(); }
                    hover(s, tx);
                }
            })
            .on_press_tx(pick)
    };
    let ink = if o.danger { p.danger } else { p.text };
    let font = if o.medium { UI_MED } else { UI };
    let words = if let Some(at) = o.middle_split.filter(|&at| at > 0 && at < o.label.len() && o.label.is_char_boundary(at)) {
        let (head, tail) = o.label.split_at(at);
        let split = row()
            .key("label")
            .dir(rune::Direction::Ltr)
            .shrink()
            .min_w(0.0)
            .clip_soft(0.0)
            .center_y()
            .child(text(head.to_owned()).key("head").font(font).color(ink).shrink().min_w(0.0).truncate())
            .child(text(tail.to_owned()).key("tail").font(font).color(ink));
        row().key("words").grow(1.0).shrink().min_w(0.0).gap(look.gap).center_y().child(split).children(o.after)
    } else {
        let label = match o.mark.filter(|r| r.end <= o.label.len() && o.label.is_char_boundary(r.start) && o.label.is_char_boundary(r.end)) {
            Some(r) => rich(o.label, vec![Span::new(r.start, r.end).color(p.accent)]),
            None => text(o.label),
        };
        row().key("words").grow(1.0).shrink().min_w(0.0).gap(look.gap).center_y()
            .child(label.key("label").font(font).color(ink).shrink().truncate_fade())
            .children(o.after)
    };
    r.children(o.lead)
        .child(words)
        .children(o.checked.then(|| icon(&ic::CHECK_SMALL, SLOT).key("check").color(p.icon)))
        .children(o.trailing)
}

pub const HEADER_H: f32 = 20.0;

pub fn group_header(p: &Pal, look: Look, key: impl Into<String>, label: &str, top: f32) -> El {
    row().key(key).transition(Transition::none()).h(top + HEADER_H).w_full().pl(look.label_x()).pr(look.pad_r).pt(top).pb(2.0)
        .child(text(label.to_owned()).font(HEADER).color(p.faint).shrink().truncate_fade())
}

pub struct List {
    look: Look,
    key: String,
    rows: Vec<El>,
    h: f32,
    lit: Option<f32>,
    under: Option<El>,
    stuck: Option<Stuck>,
    top: f32,
}

struct Stuck {
    fill: Color,
    lit: Color,
    bar: rune_kit::ScrollBarStyle,
}

impl List {
    pub fn new(key: &str, look: Look) -> List {
        List { look, key: key.to_owned(), rows: Vec::new(), h: 2.0 * look.inset, lit: None, under: None, stuck: None, top: look.inset }
    }

    fn push(&mut self, e: El, h: f32) {
        self.h += h + if self.rows.is_empty() { 0.0 } else { self.look.row_gap };
        self.rows.push(e);
    }

    pub fn header(&mut self, p: &Pal, key: impl Into<String>, label: &str) {
        let content = text(label.to_owned()).font(HEADER).color(p.faint).shrink().truncate();
        self.custom_header(p, key, content, HEADER_H);
    }

    pub fn custom_header(&mut self, _p: &Pal, key: impl Into<String>, content: El, content_h: f32) {
        let top = if self.rows.is_empty() { (self.look.head - self.top).max(0.0) } else { self.look.head };
        let e = match &self.stuck {
            Some(stuck) => {
                let inset = self.look.inset;
                let band = rune::Shadow { inset: true, spread: 1.0e4, color: stuck.fill, ..Default::default() };
                row().key(key).transition(Transition::none()).h(top + content_h).mx(-inset).pl(inset + self.look.pad_l + SLOT + self.look.gap).pr(inset).pt(top).pb(2.0)
                    .stuck_shadow(band).sticky_top(0.0).stuck_fade(top + content_h - 2.0 - self.look.head, 16.0)
                    .child(row().key("label").grow(1.0).shrink().min_w(0.0).h_full().center_y().fill(stuck.fill)
                        .child(content))
                    .child(rune::el().key("shade").absolute(0.0, top + content_h).w_full().h(16.0)
                        .linear_gradient(std::f32::consts::PI, crate::style::eased_fade(stuck.fill)).stuck_reveal(16.0))
            }
            None => row().key(key).transition(Transition::none()).h(top + content_h).w_full().pl(self.look.label_x()).pr(self.look.pad_r).pt(top).pb(2.0).child(content),
        };
        self.push(e, top + content_h);
    }

    pub fn stuck_headers(mut self, p: &Pal) -> Self {
        self.h -= self.top;
        self.top = 0.0;
        self.stuck = Some(Stuck { fill: p.bg_base, lit: p.hover, bar: rune_kit::ScrollBarStyle::menu_scroll(p.border_muted, p.q.border_strong) });
        self
    }

    pub fn row(&mut self, e: El) {
        let h = self.look.row_h;
        self.push(e, h);
    }

    pub fn option(&mut self, e: El, lit: bool) {
        if lit {
            let gap = if self.rows.is_empty() { 0.0 } else { self.look.row_gap };
            self.lit = Some(self.h - self.look.inset + gap);
        }
        self.row(e);
    }

    pub fn slide(&mut self, k: &Knobs, p: &Pal, query: &str) {
        let fill = self.stuck.as_ref().map_or(p.row_active, |s| s.lit);
        self.under = self.lit.map(|y| slide::highlight(k, fill, self.look, y, query));
    }

    pub fn other(&mut self, e: El, h: f32) {
        self.push(e, h);
    }

    pub fn height(&self) -> f32 {
        self.h
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn build(self, key: &str, max_h: f32) -> El {
        let list = col().key(self.key).w_full().padding(self.look.inset).pt(self.top).gap(self.look.row_gap).children(self.under).children(self.rows);
        let fade = if self.stuck.is_some() {
            rune::ScrollFade::strength(24.0).linear().end_only()
        } else {
            rune::ScrollFade::strength(8.0)
        };
        let viewport = col().w_full().h(self.h.min(max_h)).shrink().min_h(0.0).scroll_fade(fade);
        match self.stuck {
            Some(stuck) => crate::scroller::scroller(key).hidden(viewport.scroll_margin(36.0), list).scroll_bar_styled(stuck.bar),
            None => crate::scroller::scroller(key).hidden(viewport, list),
        }
    }
}