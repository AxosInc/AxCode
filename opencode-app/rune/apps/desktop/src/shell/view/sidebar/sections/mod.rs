
mod bar;
mod header;
mod menu;
mod row;
mod story;

use super::*;
use crate::tabs::sections::{self as sec, Entry, LIVE};
use opencode_i18n::t;

const BAR_ROOM: f32 = bar::H + 8.0;
const FADE: f32 = 16.0;
const GUTTER: f32 = 8.0;
pub(super) const REACH: f32 = 1.5;
const HEAD_ABOVE: f32 = 12.0;
const LINE_AROUND: f32 = 6.0;

pub(super) const GLIDE: Spring = Spring::new(0.26, 0.0);

pub(super) fn fold() -> rune::Transition {
    let mut t = rune::Transition::reveal(rune::Edge::Top).springs(rune::SpringPair::new(GLIDE, Spring::new(0.22, 0.0)));
    let wipe = Some(rune::Reveal { edge: rune::Edge::Top, feather: 10.0 });
    (t.insertion.reveal, t.removal.reveal) = (wipe, wipe);
    t.combined(rune::Transition::opacity())
}

pub(super) fn list(s: &App, p: &Pal, lead: Option<El>) -> El {
    let laid = sec::laid(s);
    let st = sec::state(s);
    let nav_order = s.nav_order();
    let show_hints = crate::tab_hints::shown(s);
    let mut items = col().key("sidebar-sections-items").w_full().mt(-REACH).on_layout_tx(|s: &mut App, r: [f32; 4], tx: &mut Tx| {
        tx.live_only();
        s.kernel.slots.untracked(&LIVE).rects.borrow_mut().insert("content".into(), r);
    });
    let mut below: Option<f32> = None;
    for (n, entry) in laid.entries.iter().enumerate() {
        match entry {
            Entry::Tab(i) => {
                if let Some(t) = s.tabs.get(*i) {
                    items = items.child(row::tab_row(s, p, t, *i, &nav_order, show_hints, false));
                }
                below = Some(REACH);
            }
            Entry::Section(section, tabs) => {
                let above = below.map_or(REACH, |b| HEAD_ABOVE - b);
                let carried_sec = st.drag.carried_section(&section.id);
                let landing_sec = !st.drag.is_gesture() && section.members.first().is_some_and(|u| st.drag.landing(u));
                let raised_sec = carried_sec.is_some() || landing_sec;
                let created = st.naming.is_created(&section.id);
                let mut block = col()
                    .key(format!("sec-block-{}", section.id))
                    .w_full()
                    .mt(above)
                    .radius(6.0)
                    .fill(p.bg_deep)
                    .motion(GLIDE)
                    .child(header::header(s, p, section, tabs));
                below = Some(0.0);
                if !section.collapsed {
                    let rows = tabs.iter().filter_map(|&i| s.tabs.get(i).map(|t| row::tab_row(s, p, t, i, &nav_order, show_hints, created)));
                    let group = col()
                        .key(format!("sec-rows-{}", section.id))
                        .w_full()
                        .pt(REACH)
                        .children(rows)
                        .motion(GLIDE)
                        .transition(if created { rune::Transition::none() } else { fold() });
                    block = block.child(group);
                    below = Some(REACH);
                }
                block = match carried_sec {
                    Some(dy) => block.radius(6.0).elevate(p.floating).raise().offset(0.0, dy).offset_motion(rune::Anim::INSTANT),
                    None => {
                        let b = block.offset(0.0, st.drag.block_shift(&section.id));
                        if raised_sec { b.raise() } else { b }
                    }
                };
                items = items.child(block);
                if matches!(laid.entries.get(n + 1), Some(Entry::Tab(_))) {
                    let hidden = st.drag.line_hidden(&section.id);
                    let line = el()
                        .key(format!("sec-line-{}", section.id))
                        .mx(8.0)
                        .h(1.0)
                        .fill(p.border_muted)
                        .mt(LINE_AROUND - below.unwrap_or(0.0))
                        .mb(LINE_AROUND - REACH)
                        .motion(GLIDE)
                        .offset(0.0, st.drag.line_shift(&section.id))
                        .opacity(if hidden { 0.0 } else { 1.0 })
                        .transition(rune::Transition::opacity())
                        .a11y_hidden();
                    items = items.child(line);
                    below = None;
                }
            }
        }
    }
    if let Some(shifts) = st.drag.shifts() {
        for (id, ly) in &shifts.preview_lines {
            items = items.child(
                el().key(format!("sec-preview-line-{id}"))
                    .pin(Some(8.0), Some(*ly), Some(8.0), None)
                    .h(1.0)
                    .fill(p.border_muted)
                    .transition(rune::Transition::opacity())
                    .a11y_hidden(),
            );
        }
        if let Some(ey) = shifts.end_line {
            items = items.child(
                el().key("sections-end-drop")
                    .pin(Some(8.0), Some(ey - 1.0), Some(8.0), None)
                    .h(2.0)
                    .radius(1.0)
                    .fill(p.accent.alpha(0.8))
                    .raise()
                    .a11y_hidden(),
            );
        }
    }
    let picked = !st.selection.is_empty();
    let content = col()
        .key("sidebar-sections")
        .role("tablist")
        .label_static(t!("settings.general.row.interfaceMode.side"))
        .focus_group()
        .w_full()
        .pb(if picked { BAR_ROOM } else { FADE })
        .motion(GLIDE)
        .children(lead)
        .child(items)
        .on_layout_tx(|s: &mut App, r: [f32; 4], tx: &mut Tx| {
            tx.live_only();
            s.strip_laid_out(r);
        });
    let live = s.kernel.slots.untracked(&LIVE);
    let scroll_pos = live.scroll_pos.clone();
    let viewport = col()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .ml(-GUTTER)
        .focus_inset(p)
        .scroll_fade(rune::ScrollFade::feather(FADE))
        .scroll_margin(FADE)
        .drawn_rect_into(&live.scroll_rect)
        .on_scroll_offset(move |at| scroll_pos.set(at));
    let scroll = session_view::scroller::scroller(sec::SCROLL_KEY)
        .bar(session_view::scroller::Bar::Hidden)
        .build::<App>(p, viewport, col().key("gutter").w_full().pl(GUTTER).child(content));
    col().key("sidebar-sections-list").w_full().grow(1.0).shrink().min_h(0.0).child(scroll).children(picked.then(|| bar::bar(s, p)))
}