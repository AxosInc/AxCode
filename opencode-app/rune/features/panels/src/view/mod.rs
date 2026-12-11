
mod pane;
mod strip;

use opencode_ui::keymap::Bind;
use rune::{Anim, Curve, Cursor, Cx, Drag, Easing, El, Icon, Phase, Spring, Tx, col, el, icon};
use opencode_ui::palette::{Elevate as _, Pal};

use crate::SessionPane;
use crate::drag::note_zones;
use crate::host::PanelsHost;
use crate::keys::closing_side_entry;
use crate::resize::{ResizeEffect, ResizeEvent};
use crate::state::{
    CloseTabGuardEvent, ResolvedRegion, SPLIT_MIN_H, resolve_side_region, session_side_mut, side_mounted, side_open,
    toggle_side_region,
};
use crate::width::{SESSION_MIN_W, chat_width, chat_width_max, side_width, split_ratio};

pub use crate::dock::{bottom_dock, bottom_reserve_height};
pub use crate::menus::context_menus;
pub use strip::TAB_UI;

pub(crate) use pane::pane_box;
pub(crate) use strip::safe_id;

pub const SIDE_SPRING: Spring = Spring::new(0.3, 0.0);
pub const SIDE_FLIGHT: f64 = 0.6;
pub const SIDE_REST: f64 = 1.0;

const INSTANT: Anim = Anim::INSTANT;
const CLOSE_FADE: Anim = Anim::new(Curve::tween(
    0.4,
    Easing::Piecewise(&[
        [0.0, 0.0],
        [0.4035, 0.0],
        [0.45, 0.267],
        [0.5, 0.475],
        [0.55, 0.627],
        [0.6, 0.736],
        [0.65, 0.814],
        [0.7, 0.87],
        [0.75, 0.909],
        [0.8, 0.937],
        [0.9, 0.97],
        [1.0, 1.0],
    ]),
));
const OPEN_FADE: Anim = Anim::new(Curve::tween(
    0.0325,
    Easing::Piecewise(&[
        [0.0, 0.0],
        [0.23, 0.074],
        [0.46, 0.267],
        [0.69, 0.545],
        [0.92, 0.875],
        [1.0, 1.0],
    ]),
));
const SIDE_BLEED: f32 = 4.0;

static LAYOUT_RIGHT: Icon = Icon {
    name: "layout-right",
    view: 20.0,
    body: r#"<g transform="matrix(-1 0 0 1 20 0)"><path d="M2.917 2.916H17.084V17.083H2.917ZM7.917 2.916V17.083" stroke="currentColor" stroke-linecap="square"/></g>"#,
};

static LAYOUT_RIGHT_FULL: Icon = Icon {
    name: "layout-right-full",
    view: 20.0,
    body: r#"<g transform="matrix(-1 0 0 1 20 0)"><path d="M2.917 2.916H7.917V17.083H2.917Z" fill="currentColor"/><path d="M2.917 2.916H17.084V17.083H2.917ZM7.917 2.916V17.083" stroke="currentColor" stroke-linecap="square"/></g>"#,
};

pub fn side_region<H: PanelsHost + 'static>(
    host: &H,
    p: &Pal,
    zoomed_w: f32,
    bottom_reserve: f32,
    main: [f32; 2],
    cx: &mut Cx<H>,
) -> El {
    note_zones(host);
    if zoomed_w > 0.0 {
        host.side().laid_w.set(zoomed_w);
    }
    let laid_w = host.side().laid_w.get();
    let scale = cx.env().scale;
    let chrome = host.panel_chrome();
    let inputs = (
        (p.theme, p.generation, p.dark),
        opencode_i18n::locale().id(),
        (chrome.top.to_bits(), chrome.foot.to_bits(), chrome.stamp),
        laid_w.to_bits(),
        bottom_reserve.to_bits(),
        host.plugin_surfaces_version(),
        host.plugin_tooltip_version(),
        host.composer_focused(),
        main.map(f32::to_bits),
        scale.to_bits(),
    );
    rune::region_with("side-region", inputs, || {
        side_region_in(host, p, laid_w, bottom_reserve, main, scale, cx).paint_contained(main)
    })
}

fn side_region_in<H: PanelsHost + 'static>(
    host: &H,
    p: &Pal,
    laid_w: f32,
    bottom_reserve: f32,
    main: [f32; 2],
    scale: f32,
    cx: &mut Cx<H>,
) -> El {
    let on_session = host.active_session_id().is_some() && !host.settings_open();
    let w = side_width(host, laid_w);

    let col_open = on_session && side_open(host);
    let slot_w = if col_open { w + 8.0 } else { 0.0 };

    let outer = el()
        .key("side-region")
        .role("complementary")
        .w(slot_w)
        .h_full()
        .motion(SIDE_SPRING)
        .motion_snaps();
    let shown = col_open || cx.layout_size("side-region").is_some_and(|[w, _]| w > 0.5);
    let bleed = if shown { SIDE_BLEED } else { 0.0 };
    let mut clip = el().key("side-region-clip").pin(Some(-bleed), Some(0.0), Some(0.0), Some(0.0)).clip_soft(0.0);

    let chrome = host.panel_chrome();
    let col_bottom = (if col_open { 8.0 + bottom_reserve } else { 8.0 }) + chrome.foot;
    let top = chrome.top;
    let layer_top = if scale > 0.0 {
        ((main[1] * scale + 0.5).floor() + ((top - main[1]) * scale + 0.5).floor()) / scale
    } else {
        top
    };
    let mut column = col()
        .key("side-column")
        .pin(Some(bleed), Some(layer_top), None, Some(col_bottom - (layer_top - top)))
        .w(w)
        .paint_contained_self()
        .opacity(if col_open { 1.0 } else { 0.0 })
        .opacity_motion(if col_open { OPEN_FADE } else { CLOSE_FADE });
    if on_session {
        let mut card = card_frame(p, w)
            .key("side-panel")
            .role("region")
            .label_static(opencode_i18n::t!("session.panel.reviewAndFiles"))
            .focusable(col_open)
            .tab_index(-1)
            .no_focus_ring()
            .grow(1.0)
            .min_h(0.0);
        if shown && side_mounted(host) && let Some(reg) = resolve_side_region(host) {
            let env_scale = cx.env().scale;
            let col_h = cx.layout_with("side-column", |r| r[3]).unwrap_or(720.0 / host.zoom());
            card = card.child(region_body(host, p, &reg, w, col_h, env_scale));
        }
        if !col_open {
            card = card.inert();
        }
        column = column.child(card);
    }
    clip = clip.child(if col_open { column } else { column.inert() });
    outer.child(clip)
}

pub fn story_card<H: PanelsHost + 'static>(host: &H, p: &Pal, width: f32, height: f32) -> El {
    let Some(reg) = resolve_side_region(host) else {
        return el().key("side-panel").size(width, height);
    };
    card_frame(p, width)
        .child(region_body(host, p, &reg, width, height, 2.0))
        .key("side-panel")
        .size(width, height)
}

fn card_frame(p: &Pal, width: f32) -> El {
    col().w(width).radius(10.0).fill(p.bg_base).elevate(p.raised)
}

fn region_body<H: PanelsHost + 'static>(
    host: &H,
    p: &Pal,
    reg: &ResolvedRegion,
    width: f32,
    col_h: f32,
    env_scale: f32,
) -> El {
    let flying = host.side().edge_flight.is_flying();
    let panes = visible_side_panes(host, reg);
    let split_h = (col_h * (1.0 - split_ratio(host))).round();

    let mut body = col()
        .key("side-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .clip_rounded(10.0)
        .on_background_press(|s: &mut H| focus_side_body(s));

    for (idx, &pane) in panes.iter().enumerate() {
        let ph = if panes.len() == 1 {
            col_h
        } else if idx == 0 {
            (col_h - split_h).max(0.0)
        } else {
            split_h
        };
        let pane_el = pane_box(host, p, reg, pane, (width, ph), env_scale, idx == 0);
        let sized = if idx == 0 {
            pane_el.grow(1.0).min_h(0.0)
        } else {
            col()
                .w_full()
                .h(split_h)
                .paint_contained_self()
                .child(el().w_full().h(1.0).fill(p.border))
                .child(pane_el.grow(1.0).min_h(0.0))
        };
        body = body.child(sized);
    }
    if panes.len() > 1 {
        body = body.child(split_handle::<H>(col_h, split_h));
    }

    if flying { body } else { body.instant_changes() }
}

fn visible_side_panes(host: &dyn PanelsHost, reg: &ResolvedRegion) -> &'static [SessionPane] {
    let has_split = !reg.pane_entries(SessionPane::Split).is_empty()
        || closing_side_entry(host, reg, SessionPane::Split).is_some()
        || host
            .side()
            .adding
            .iter()
            .any(|n| n.session_id == reg.session_id && n.pane == SessionPane::Split);
    let has_side = !reg.pane_entries(SessionPane::Side).is_empty()
        || host
            .side()
            .adding
            .iter()
            .any(|n| n.session_id == reg.session_id && n.pane == SessionPane::Side);

    match (has_side, has_split) {
        (_, false) => &[SessionPane::Side],
        (false, true) => &[SessionPane::Split],
        (true, true) => &[SessionPane::Side, SessionPane::Split],
    }
}

fn split_handle<H: PanelsHost + 'static>(col_h: f32, split_h: f32) -> El {
    el().key("side-split-resize")
        .absolute(0.0, col_h - split_h - 4.0)
        .w_full()
        .h(8.0)
        .cursor(Cursor::ResizeRow)
        .on_drag(move |s: &mut H, d: &mut Drag, tx: &mut Tx| on_split_resize_drag(s, col_h, split_h, d, tx))
}

pub fn side_toggle<H: PanelsHost + 'static>(host: &H, p: &Pal) -> Option<El> {
    if toggle_in_strip(host) {
        return None;
    }
    Some(
        side_toggle_shell(host, p, true)?
            .on_press_tx(|s: &mut H, tx: &mut Tx| toggle_side_region(s, tx)),
    )
}

pub(crate) fn strip_toggle<H: PanelsHost + 'static>(host: &H, p: &Pal) -> Option<El> {
    Some(side_toggle_shell(host, p, false)?.on_press_tx(|s: &mut H, tx: &mut Tx| toggle_side_region(s, tx)))
}

pub(crate) fn toggle_in_strip(host: &dyn PanelsHost) -> bool {
    side_open(host) && !host.stage_active()
}

fn side_toggle_shell(host: &dyn PanelsHost, p: &Pal, pinned: bool) -> Option<El> {
    let sid = host.active_session_id()?;
    if host.settings_open() || host.narrow() || !host.session_has_header(sid) {
        return None;
    }
    let open = side_open(host);
    let toggle = el().key("side-toggle");
    let toggle = if pinned { toggle.pin(None, Some(host.panel_chrome().top + 10.0), Some(20.0), None) } else { toggle };
    Some(
        toggle
            .role("button")
            .label_static(opencode_i18n::t!("command.review.toggle"))
            .expanded(open)
            .help(opencode_i18n::t!("command.review.toggle"))
            .help_keys(Bind::SideToggle.keycaps())
            .size(28.0, 28.0)
            .radius(6.0)
            .center()
            .hover(p.hover)
            .press(p.pressed)
            .hover_motion(INSTANT, INSTANT)
            .child(
                icon(&LAYOUT_RIGHT_FULL, 16.0)
                    .color(p.icon_muted)
                    .mirror_in_rtl()
                    .absolute(6.0, 6.0)
                    .opacity(if open { 1.0 } else { 0.0 })
                    .opacity_motion(SIDE_SPRING),
            )
            .child(
                icon(&LAYOUT_RIGHT, 16.0)
                    .color(p.icon_muted)
                    .mirror_in_rtl()
                    .absolute(6.0, 6.0)
                    .opacity(if open { 0.0 } else { 1.0 })
                    .opacity_motion(SIDE_SPRING),
            ),
    )
}

pub fn resize_handle<H: PanelsHost + 'static>(host: &H, _p: &Pal, zoomed_w: f32) -> Option<El> {
    if host.active_session_id().is_none() || host.settings_open() || !side_open(host) || zoomed_w <= 0.0 {
        return None;
    }
    let x = (zoomed_w - side_width(host, zoomed_w) - 16.0).max(0.0);
    let chat = chat_width(host, zoomed_w);
    let max = chat_width_max(host, zoomed_w);
    Some(
        el().key("side-resize")
            .pin(Some(x), Some(host.panel_chrome().top), None, Some(8.0))
            .w(8.0)
            .cursor(Cursor::ResizeColumn)
            .on_drag(move |s: &mut H, d: &mut Drag, tx: &mut Tx| on_chat_resize_drag(s, chat, max, d, tx)),
    )
}

fn focus_side_body(host: &mut dyn PanelsHost) {
    {
        let side = host.side_mut();
        side.focus.press();
        side.menu.close();
        side.close_guard.step(CloseTabGuardEvent::RegionOpened);
    }
    host.set_composer_focused(false);
}

fn on_split_resize_drag(host: &mut dyn PanelsHost, col_h: f32, split_h: f32, d: &Drag, tx: &mut Tx) {
    tx.instant();
    let Some(sid) = host.panel_session_id().map(str::to_owned) else { return };
    let stored = host.side().sessions.get(&sid).and_then(|st| st.split_ratio);
    let event = match d.phase {
        Phase::Down => ResizeEvent::Down { size: split_h, stored, clicks: d.clicks },
        Phase::Move => ResizeEvent::Move { by: -d.dy },
        Phase::Up => ResizeEvent::Up { cancelled: d.cancelled() },
    };
    match host.side_mut().split_resize.step(event) {
        ResizeEffect::Size(h) if col_h > 1.0 => {
            let h = h.clamp(SPLIT_MIN_H, SPLIT_MIN_H.max(col_h - SPLIT_MIN_H));
            session_side_mut(host, &sid).split_ratio = Some(1.0 - h / col_h);
        }
        ResizeEffect::Restore(stored) => session_side_mut(host, &sid).split_ratio = stored,
        ResizeEffect::Size(_) | ResizeEffect::None => {}
    }
}

fn on_chat_resize_drag(host: &mut dyn PanelsHost, chat: f32, max: f32, d: &Drag, tx: &mut Tx) {
    tx.instant();
    let Some(sid) = host.panel_session_id().map(str::to_owned) else { return };
    let stored = host.side().sessions.get(&sid).and_then(|st| st.session_width);
    let event = match d.phase {
        Phase::Down => ResizeEvent::Down { size: chat, stored, clicks: d.clicks },
        Phase::Move => ResizeEvent::Move {
            by: if opencode_i18n::direction() == opencode_i18n::Direction::Rtl { -d.dx } else { d.dx },
        },
        Phase::Up => ResizeEvent::Up { cancelled: d.cancelled() },
    };
    match host.side_mut().chat_resize.step(event) {
        ResizeEffect::Size(w) => {
            session_side_mut(host, &sid).session_width = Some(w.clamp(SESSION_MIN_W, max.max(SESSION_MIN_W)));
        }
        ResizeEffect::Restore(stored) => session_side_mut(host, &sid).session_width = stored,
        ResizeEffect::None => {}
    }
}