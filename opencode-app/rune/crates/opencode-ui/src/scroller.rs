
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use rune::{Color, El, ScrollSpec, Tx, col};
use rune_kit::{ScrollBar, ScrollBarStyle};

use crate::palette::{Pal, kit};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Bar {
    #[default]
    Native,
    ScrollView,
    MenuScroll,
    Styled(ScrollBarStyle),
    Tree { fg: Color, bg: Color },
    Hidden,
}

pub const GUTTER: f32 = 8.0;

pub const TREE_GUTTER: f32 = 6.0;

thread_local! {
    static FITS: RefCell<HashMap<Rc<str>, [f32; 2]>> = RefCell::default();
    static SCALE: Cell<f32> = const { Cell::new(0.0) };
}

static LAST_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn set_device_scale(scale: f32) {
    SCALE.set(scale);
    if scale.is_finite() && scale > 0.0 {
        LAST_SCALE.store(scale.to_bits(), std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn device_scale() -> f32 {
    let s = SCALE.get();
    if s > 0.0 {
        return s;
    }
    let last = f32::from_bits(LAST_SCALE.load(std::sync::atomic::Ordering::Relaxed));
    if last > 0.0 { last } else { 1.0 }
}

pub fn border_width(w: f32) -> f32 {
    let s = SCALE.get();
    if s <= 0.0 {
        return w;
    }
    (w * s + 1.0 / 64.0).floor().max(1.0) / s
}

pub fn native_bar(p: &Pal) -> ScrollBarStyle {
    ScrollBarStyle::native(p.border_muted, p.q.border_strong).inside().device_pixels(SCALE.get())
}

pub fn gutter(key: &str) -> f32 {
    if FITS.with_borrow(|f| f.get(key).is_some_and(|fit| overflowing(*fit))) { GUTTER } else { 0.0 }
}

pub fn overflowing_keys() -> Vec<String> {
    let mut keys: Vec<String> = FITS.with_borrow(|f| f.iter().filter(|(_, fit)| overflowing(**fit)).map(|(key, _)| key.to_string()).collect());
    keys.sort();
    keys
}

pub fn expect_overflow(keys: impl IntoIterator<Item = String>) {
    FITS.with_borrow_mut(|f| {
        for key in keys {
            f.entry(Rc::from(key)).or_insert([1.0, f32::INFINITY]);
        }
    });
}

pub struct Scroller {
    key: Rc<str>,
    spec: ScrollSpec,
    bar: Bar,
    stable: bool,
}

pub fn scroller(key: impl Into<String>) -> Scroller {
    Scroller { key: Rc::from(key.into()), spec: ScrollSpec { stick_bottom: false }, bar: Bar::Native, stable: false }
}

impl Scroller {
    pub fn stick_bottom(mut self) -> Self {
        self.spec.stick_bottom = true;
        self
    }

    pub fn stable_gutter(mut self) -> Self {
        self.stable = true;
        self
    }

    pub fn bar(mut self, bar: Bar) -> Self {
        self.bar = bar;
        self
    }

    pub fn hidden(self, viewport: El, content: El) -> El {
        viewport.key(self.key.to_string()).scroll(self.spec).child(content)
    }

    pub fn build<S: 'static>(self, p: &Pal, viewport: El, content: El) -> El {
        let viewport = viewport.key(self.key.to_string()).scroll(self.spec);
        match self.bar {
            Bar::Native => native::<S>(p, self.key, self.stable, viewport, content),
            Bar::ScrollView => viewport.child(content).scroll_bar_styled(ScrollBarStyle::scroll_view(kit(p))),
            Bar::MenuScroll => viewport.child(content).scroll_bar_styled(ScrollBarStyle::menu_scroll(p.border_muted, p.q.border_strong)),
            Bar::Styled(style) => viewport.child(content).scroll_bar_styled(style),
            Bar::Tree { fg, bg } => viewport.child(col().w_full().pr(TREE_GUTTER).child(content)).scroll_bar_styled(tree_bar(fg, bg)),
            Bar::Hidden => viewport.child(content),
        }
    }
}

fn tree_bar(fg: Color, bg: Color) -> ScrollBarStyle {
    let thumb = crate::palette::mix_lab(bg, fg, 0.25);
    ScrollBarStyle::native(thumb, thumb).inside().webkit_parts(TREE_GUTTER, 1.0, 0.0).min_thumb(17.0).device_pixels(SCALE.get())
}

fn native<S: 'static>(p: &Pal, key: Rc<str>, stable: bool, viewport: El, content: El) -> El {
    let bar = native_bar(p);
    if stable {
        return viewport.child(col().w_full().pr(GUTTER).child(content)).scroll_bar_styled(bar);
    }
    let overflows = FITS.with_borrow(|f| f.get(&key).is_some_and(|fit| overflowing(*fit)));
    viewport
        .on_layout_tx(measure::<S>(key.clone(), 0))
        .child(col().w_full().pr(if overflows { GUTTER } else { 0.0 }).on_layout_tx(measure::<S>(key, 1)).child(content))
        .scroll_bar_styled(bar)
}

fn measure<S: 'static>(key: Rc<str>, slot: usize) -> impl Fn(&mut S, [f32; 4], &mut Tx) + 'static {
    move |_, r, tx| {
        let flipped = FITS.with_borrow_mut(|f| {
            let fit = f.entry(key.clone()).or_insert([0.0; 2]);
            let was = overflowing(*fit);
            fit[slot] = r[3];
            was != overflowing(*fit)
        });
        if !flipped {
            tx.live_only();
        }
    }
}

fn overflowing([view, content]: [f32; 2]) -> bool {
    view > 0.0 && content - view > 0.5
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub session: String,
    pub row: String,
    pub at: f32,
    pub far: bool,
}