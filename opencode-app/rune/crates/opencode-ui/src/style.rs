
use std::ops::Range;

use rune::{Anim, Color, Curve, Easing, El, Icon, LocalTime, TextHighlight, TextStyle, col, el, icon};
use rune_kit::MarkdownStyle;
use rune_theme_opencode::icons as ic;

use crate::palette::Pal;

pub const INSTANT: Anim = Anim::INSTANT;
pub const HOVER_FADE: Anim = Anim::new(Curve::tween(0.15, Easing::EASE));

pub const UI: TextStyle = TextStyle::new(13.0, 440.0).lh(16.0).tracking(-0.04);
pub const UI_MED: TextStyle = TextStyle::new(13.0, 530.0).lh(16.0).tracking(-0.04);
pub const UI_SMALL: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);
pub const MD: TextStyle = TextStyle::new(14.0, 440.0).lh(22.4);
pub const BUBBLE: TextStyle = TextStyle::new(14.0, 440.0).lh(21.0);
pub const H1: TextStyle = TextStyle::new(17.0, 600.0).lh(24.0);
pub const H2: TextStyle = TextStyle::new(15.0, 600.0).lh(24.0);
pub const H3: TextStyle = TextStyle::new(13.0, 600.0).lh(20.0);
pub const MD_H: [TextStyle; 4] = [
    TextStyle::new(17.0, 600.0).lh(25.5),
    TextStyle::new(15.0, 600.0).lh(22.5),
    TextStyle::new(14.0, 670.0).lh(21.0),
    TextStyle::new(14.0, 530.0).lh(21.0),
];

pub fn md_font(dark: bool) -> TextStyle {
    if !crate::readability::active() {
        return MD;
    }
    let weight = match (dark, crate::readability::dilated()) {
        (true, true) => 410.0,
        (true, false) => 430.0,
        (false, _) => 440.0,
    };
    TextStyle::new(14.5, weight)
        .lh(23.5)
        .tracking(0.07)
        .features("'cv05' 1")
}

pub fn md_headings() -> [TextStyle; 4] {
    if !crate::readability::active() {
        return MD_H;
    }
    [
        TextStyle::new(18.0, 630.0).lh(25.2).features("'cv05' 1"),
        TextStyle::new(16.0, 610.0).lh(23.2).features("'cv05' 1"),
        TextStyle::new(14.5, 600.0).lh(21.8).features("'cv05' 1"),
        TextStyle::new(14.5, 550.0).lh(21.8).features("'cv05' 1"),
    ]
}

pub fn bubble_font(dark: bool) -> TextStyle {
    if !crate::readability::active() {
        return BUBBLE;
    }
    let weight = match (dark, crate::readability::dilated()) {
        (true, true) => 410.0,
        (true, false) => 430.0,
        (false, _) => 440.0,
    };
    TextStyle::new(14.5, weight).lh(22.5).tracking(0.05).features("'cv05' 1")
}

pub fn bubble_max() -> f32 {
    if crate::readability::active() { 520.0 } else { BUBBLE_MAX }
}
pub const CODE: TextStyle = TextStyle::new(13.0, 440.0).mono().lh(20.0);
pub const TOOL_CODE: TextStyle = TextStyle::new(13.0, 440.0).mono().lh(20.0).tracking(-0.04);

fn cached_extents(s: TextStyle) -> (f32, f32) {
    type Key = (rune::Family, u32, bool);
    thread_local! {
        static CACHE: std::cell::RefCell<(u64, std::collections::HashMap<Key, (f32, f32)>)> =
            std::cell::RefCell::new((0, std::collections::HashMap::new()));
    }
    let epoch = rune::text::font_epoch();
    let key = (s.family, s.weight.to_bits(), s.italic);
    CACHE.with(|cell| {
        let mut guard = cell.borrow_mut();
        if guard.0 != epoch {
            guard.0 = epoch;
            guard.1.clear();
        }
        *guard.1.entry(key).or_insert_with(|| rune::text::primary_extents(s).unwrap_or((0.8, 0.2)))
    })
}

pub fn baseline_shift(reference: TextStyle, font: TextStyle) -> f32 {
    let scale = crate::scroller::device_scale().max(1e-3);
    let from_center = |s: TextStyle| {
        let (a, d) = cached_extents(s);
        let asc = (a * s.size * scale).round();
        let desc = (d.abs() * s.size * scale).round();
        let line = s.line_px() * scale;
        let over = asc + ((line - asc - desc) * 0.5).floor();
        over - line * 0.5
    };
    (from_center(reference) - from_center(font)) / scale
}

pub fn align_baseline(el: El, reference: TextStyle, font: TextStyle) -> El {
    let dy = baseline_shift(reference, font);
    if dy.abs() < 0.01 { el } else { el.mt(dy).mb(-dy) }
}

pub const CONTENT_W: f32 = 696.0;

pub const DOCK_SIDE: f32 = 12.0;
pub const DOCK_W: f32 = CONTENT_W + 2.0 * DOCK_SIDE;

pub const COMPOSER_RADIUS: f32 = 10.0;

pub fn composer_fill(p: &Pal) -> Color {
    if p.dark { p.layer1 } else { p.bg_base }
}

pub static OUTLINE_QUOTE: Icon = Icon {
    name: "outline-quote",
    view: 16.0,
    body: r#"<path d="M9.5 8.49927C10.8333 8.49927 12.1667 8.49927 13.5 8.49927C13.5 9.74927 13.5 11.2493 13.5 12.4993C12.1667 12.4993 10.8333 12.4993 9.5 12.4993V7C9.5 5 10.5 3.5 13 3.5001" stroke="currentColor"/><path d="M2.5 8.49927C3.83333 8.49927 5.16667 8.49927 6.5 8.49927C6.5 9.74927 6.5 11.2493 6.5 12.4993C5.16667 12.4993 3.83333 12.4993 2.5 12.4993V7C2.5 5 3.5 3.5 6 3.5001" stroke="currentColor"/>"#,
};

pub static SESSION: Icon = Icon {
    name: "comment",
    view: 16.0,
    body: r#"<path d="M1.5 2.5V10.5H5.5L8 13.5L10.5 10.5H14.5V2.5H1.5Z" stroke-linecap="round" stroke-linejoin="round" stroke="currentColor"/>"#,
};

thread_local! {
    static SESSION_W: std::cell::Cell<f32> = const { std::cell::Cell::new(CONTENT_W) };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Width {
    Focused,
    #[default]
    Comfortable,
    Wide,
}

impl Width {
    pub fn content(self) -> f32 {
        match self {
            Width::Focused => 488.0 - 48.0,
            Width::Comfortable => CONTENT_W,
            Width::Wide => 1000.0 - 48.0,
        }
    }
}

pub fn content_w() -> f32 {
    SESSION_W.get()
}

pub fn dock_w() -> f32 {
    content_w() + 2.0 * DOCK_SIDE
}

pub fn set_content_w(w: f32) {
    SESSION_W.set(w);
}

thread_local! {
    static NARROW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static POINTER: std::cell::Cell<Pointer> = const { std::cell::Cell::new(Pointer::Hover) };
}

pub fn set_narrow(narrow: bool) {
    NARROW.set(narrow);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pointer { Hover, NoHover, Touch }

pub fn set_pointer(hover_none: bool, touch: bool) {
    POINTER.set(if touch { Pointer::Touch } else if hover_none { Pointer::NoHover } else { Pointer::Hover });
}

pub fn hover_none() -> bool {
    POINTER.get() != Pointer::Hover
}

pub fn touch_controls() -> bool { POINTER.get() == Pointer::Touch }

thread_local! {
    static SAFE_AREA: std::cell::Cell<[f32; 4]> = const { std::cell::Cell::new([0.0; 4]) };
}

pub fn set_safe_area(insets: [f32; 4]) { SAFE_AREA.set(insets); }

thread_local! {
    static PERMANENT_CPU_CANVAS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn set_permanent_cpu_canvas(on: bool) { PERMANENT_CPU_CANVAS.set(on); }

pub fn permanent_cpu_canvas() -> bool { PERMANENT_CPU_CANVAS.get() }

pub fn safe_area() -> [f32; 4] { SAFE_AREA.get() }

pub fn field(edit: &rune::TextEdit, style: TextStyle) -> El {
    if !touch_controls() {
        return rune::text_input(edit, style);
    }
    rune::text_input(edit, TextStyle { size: 16.0, ..style }).placeholder_font(style)
}

pub fn hover_reveal(e: El) -> El { if hover_none() { e } else { e.group_opacity(0.0, 1.0) } }

pub fn narrow() -> bool {
    NARROW.get()
}

pub const HEADER_H: f32 = 48.0;

thread_local! {
    static STICKY_TOP: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

pub fn set_sticky_top(top: f32) {
    STICKY_TOP.set(top);
}

pub fn sticky_top() -> f32 {
    STICKY_TOP.get()
}

pub fn sides() -> f32 {
    if NARROW.get() { 32.0 } else { 48.0 }
}

pub fn timeline_top() -> f32 {
    8.0
}

pub const BUBBLE_MAX: f32 = 570.5;

pub const ACTIVE_KEY: &str = "find-active";

pub const CODE_LINK: &str = "opencode-code-path:";

pub fn arrow(p: &Pal, open: bool) -> El {
    icon(if open { &ic::FILL_TRIANGLE_DOWN } else { &TRIANGLE_RIGHT }, 16.0).key("chevron").color(p.v1_text_base)
}

static TRIANGLE_RIGHT: Icon = Icon {
    name: "oc-fill-triangle-right",
    view: 16.0,
    body: r#"<path d="M6.75194 10.62376C6.41861 10.81816 6 10.57776 6 10.19186V5.8079C6 5.422 6.41861 5.1816 6.75194 5.376L10.5096 7.56797C10.8404 7.76091 10.8404 8.23881 10.5096 8.43175L6.75194 10.62376Z" fill="currentColor"/>"#,
};

pub fn readable(p: &Pal, t: El) -> El {
    t.selectable(true).selection_color(p.timeline_selection)
}

pub const NESTED_GAP: f32 = 8.0;
pub const ROW_GAP: f32 = 4.0;

pub fn nested(p: &Pal, gap: f32, content: El) -> El {
    let line = p.border.alpha(p.border.a * 0.5);
    let ink = if gap < NESTED_GAP { 6.0 } else { 2.0 };
    let rail = el().key("rail").pin(Some(2.0), Some(gap + ink), None, Some(ink)).w(1.0).fill(line);
    col().key("nested").w_full().pt(gap).pl(14.0).child(rail).child(content)
}

pub fn nested_rail<S: 'static>(
    p: &Pal,
    top: f32,
    bottom: f32,
    collapse: impl Fn(&mut S, &mut rune::Tx) + 'static,
) -> El {
    let line = el()
        .key("rail-line")
        .pin(Some(2.0), Some(0.0), None, Some(0.0))
        .w(1.0)
        .fill(p.border)
        .group_opacity(0.5, 1.0);
    el().key("rail")
        .pin(Some(0.0), Some(top), None, Some(bottom))
        .w(14.0)
        .hover_group()
        .hover_motion(INSTANT, INSTANT)
        .focusable(false)
        .on_press_tx(collapse)
        .child(line)
}

pub fn nested_collapsible<S: 'static>(
    p: &Pal,
    gap: f32,
    content: El,
    collapse: impl Fn(&mut S, &mut rune::Tx) + 'static,
) -> El {
    let ink = if gap < NESTED_GAP { 6.0 } else { 2.0 };
    let rail = nested_rail(p, gap + ink, ink, collapse);
    col().key("nested").w_full().pt(gap).pl(14.0).child(rail).child(content)
}

pub fn text_mark(p: &Pal, r: Range<usize>, i: usize, active: bool) -> TextHighlight {
    if active {
        TextHighlight::new(r, p.accent).color(p.bg_deep).pad(0.0).radius(0.0).vpad(0.5).key(ACTIVE_KEY)
    } else {
        TextHighlight::new(r, hit_bg(p)).pad(0.0).radius(0.0).vpad(0.5).key(format!("find-hit-{i}"))
    }
}

pub fn markdown_mark(p: &Pal, i: usize, active: bool) -> rune_kit::Highlight {
    if active {
        rune_kit::Highlight::new().bg(p.accent).fg(p.bg_deep).pad(0.0).radius(0.0).vpad(0.5).key(ACTIVE_KEY)
    } else {
        rune_kit::Highlight::new().bg(hit_bg(p)).pad(0.0).radius(0.0).vpad(0.5).key(format!("find-hit-{i}"))
    }
}

fn hit_bg(p: &Pal) -> Color {
    p.accent.alpha(0.28)
}

pub fn markdown_style(p: &Pal, color: Color, width: f32) -> MarkdownStyle {
    let k = crate::palette::kit(p);
    let readable = p.readable;
    let [h1, h2, h3, h4] = md_headings();
    let mut md = MarkdownStyle::from_kit(k)
        .text(color)
        .muted(p.muted)
        .link(p.accent)
        .link_underline(Color::TRANSPARENT)
        .link_hover(p.accent_hover)
        .inline_code_bg(p.inline_code_bg)
        .inline_code_font(if readable { 0.92 } else { 1.0 }, if readable { 400.0 } else { 530.0 })
        .inline_code_pad(if readable { 3.5 } else { 4.0 })
        .code_block(p.code_bg, p.border)
        .code_block_text(p.syntax.parameter)
        .plain_code_text(p.muted)
        .shell_code(p.code_bg, p.border_muted, p.text)
        .quote(p.border, 0.5, 8.0, p.muted)
        .rule(Color::TRANSPARENT)
        .body_font(md_font(p.dark))
        .heading_font(1, h1)
        .heading_font(2, h2)
        .heading_font(3, h3)
        .heading_font(4, h4);
    let md = md
        .list(32.0, 8.0)
        .list_markers_outside(true)
        .list_nested_indent(16.0, 28.0)
        .task_checkbox(13.0, 2.0, 12.0, Some(4.0), checkbox(p, true), checkbox_mark(p), checkbox(p, false), checkbox_border(p))
        .table_card(k)
        .table_header_text(p.muted)
        .table_header_weight(530.0)
        .table_column_align(false)
        .text_width(width)
        .wide_fade(0.0)
        .table_scroll_bar(p.border_muted, p.q.border_strong)
        .link_icons(14.0, 4.0)
        .code_block_font(CODE)
        .selection(p.timeline_selection)
        .diagram_max_width(width)
        .diagram_min_scale(DIAGRAM_MIN_SCALE)
        .syntax_theme(p.syntax.syntax(rune_kit::syntax::SyntaxTheme::from_kit(k), p.diff_add, p.diff_del));
    if readable {
        let table_w = match (p.dark, crate::readability::dilated()) {
            (true, true) => 410.0,
            (true, false) => 430.0,
            (false, _) => 440.0,
        };
        md.strong_weight(600.0)
            .prose_width(width.min(560.0))
            .table_font(TextStyle::new(13.5, table_w).lh(20.5).tracking(0.03).features("'cv05' 1"))
            .table_cell_padding(12.0, 9.0)
    } else {
        md
    }
}

pub const DIAGRAM_MIN_SCALE: f32 = 0.78;

fn checkbox(p: &Pal, checked: bool) -> Color {
    let hex = |s: &str| rune::color::hex(s).unwrap_or(p.layer2);
    match (p.dark, checked) {
        (false, true) => hex("#d2d2d2"),
        (false, false) => hex("#f9f9f9"),
        (true, true) => hex("#757575"),
        (true, false) => hex("#3b3b3b"),
    }
}

fn checkbox_mark(p: &Pal) -> Color {
    rune::color::hex(if p.dark { "#3b3b3b" } else { "#ffffff" }).unwrap_or(p.text)
}

fn checkbox_border(p: &Pal) -> Color {
    rune::color::hex(if p.dark { "#626262" } else { "#d1d1d1" }).unwrap_or(p.border)
}

pub fn activity_ring(p: &Pal) -> El {
    activity_ring_sized(p, 14.0)
}

pub fn activity_ring_sized(p: &Pal, size: f32) -> El {
    busy_glyph(crate::palette::kit(p), size)
}

pub fn busy_glyph(k: &rune_kit::Kit, size: f32) -> El {
    rune_kit::Spinner::new().size(size).color(busy_ink(k)).build(k).key("ring")
}

pub fn tab_busy_glyph(k: &rune_kit::Kit, size: f32) -> El {
    rune_kit::Spinner::new().size(size).color(if k.dark { k.c.icon_base } else { busy_ink(k) }).build(k).key("ring")
}

pub fn busy_ink(k: &rune_kit::Kit) -> Color {
    k.c.icon_muted
}

pub fn eased_fade(bg: Color) -> [(f32, Color); 16] {
    [
        (0.0, 1.0), (0.0793, 0.920456), (0.1414, 0.849947), (0.19, 0.786813), (0.2285, 0.729394), (0.2605, 0.676028),
        (0.2895, 0.625055), (0.3191, 0.574815), (0.3527, 0.523647), (0.394, 0.46989), (0.4465, 0.411884), (0.5136, 0.347969),
        (0.599, 0.276484), (0.7062, 0.195767), (0.8387, 0.10416), (1.0, 0.0),
    ]
    .map(|(at, a)| (at, bg.alpha(bg.a * a)))
}

pub fn moment(t: LocalTime) -> opencode_i18n::date::Moment {
    opencode_i18n::date::Moment { year: t.year, month: t.month, day: t.day, hour: t.hour, minute: t.minute, offset: t.offset }
}