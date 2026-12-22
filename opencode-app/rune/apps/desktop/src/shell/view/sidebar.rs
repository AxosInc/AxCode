use rune::Shadow;
use rune_kit::shell::TabOrientation;
use rune_knobs::{Group, Knob};

use super::*;
use crate::layout_state::{PeekEvent, SidebarPeekState};
use opencode_i18n::t;

mod auto_sections;
pub(crate) mod customized;
mod menu;
pub(crate) mod grouping;
pub(crate) mod pinned_area;
pub(crate) mod recent;
pub(crate) mod recent_view;
pub(crate) mod pins;
pub(super) mod rows;
mod sections;
mod tab_groups;
pub(crate) mod state;


pub const SIDEBAR_W: f32 = 240.0;
pub const SIDEBAR_MIN: f32 = 136.0;
pub const SIDEBAR_MAX: f32 = 640.0;
pub(super) const INSET_START: f32 = 11.0;
pub(super) const INSET_END: f32 = 3.0;
pub(super) const SIDEBAR_SPRING: Spring = Spring::new(0.3, 0.0);
const PEEK_FADE: Spring = Spring::new(0.15, 0.0);
pub(super) const FADE_FLOOR: f32 = 0.5;
const EDGE_TOP: f32 = 56.0;
const CORRIDOR: f32 = 15.0;

pub const PEEK_EDGE: Knob = Knob::new("Peek edge", 2.0, 24.0, 6.0).step(1.0).about("How close to the edge it opens");
pub const PEEK_DELAY: Knob = Knob::new("Peek delay", 0.0, 0.4, 0.08).step(0.01).about("Rest at the edge before it opens");
pub const PEEK_IN: Knob = Knob::new("Peek in", 0.08, 0.4, 0.18).step(0.01).about("Slide-in spring duration");
pub const PEEK_OUT: Knob = Knob::new("Peek out", 0.06, 0.4, 0.13).step(0.01).about("Slide-out spring duration");
pub const PEEK_SHADOW: Knob = Knob::new("Peek shadow", 0.0, 3.0, 1.8).step(0.05).about("Strength of the edge shadow");
pub const PEEK_SHADOW_BLUR: Knob = Knob::new("Peek shadow blur", 0.0, 64.0, 28.0).step(1.0).about("How far the soft shadow spreads");
pub const PEEK_KNOBS: Group = Group::new("Sidebar peek", "window", &[PEEK_EDGE, PEEK_DELAY, PEEK_IN, PEEK_OUT, PEEK_SHADOW, PEEK_SHADOW_BLUR]);

rune_register::register!(crate::knobs::GROUP_LIST: Group = [PEEK_KNOBS]);

pub(super) fn action_row(p: &Pal, key: &str, glyph: &'static Icon, label: &str, keys: Vec<String>, pressed: bool) -> El {
    let ink = if pressed { p.text } else { p.faint };
    let name = || text(label).font(TextStyle::new(13.0, 440.0).lh(16.0)).color(ink).group_color(p.text).truncate();
    let r = row()
        .key(key)
        .role("button")
        .label(label)
        .h(28.0)
        .w_full()
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .focus_inset(p)
        .hover_group_focus()
        .hover(if pressed { Color::TRANSPARENT } else { p.hover })
        .press(if pressed { Color::TRANSPARENT } else { p.pressed })
        .hover_motion(INSTANT, INSTANT)
        .child(icon(glyph, 16.0).color(ink).group_color(p.text));
    let r = if pressed { r.fill(p.pressed) } else { r };
    if keys.is_empty() {
        return r.child(name());
    }
    let whole = Some(0.0);
    r.child(
        el().key("name")
            .grow(1.0)
            .min_w(0.0)
            .h(28.0)
            .child(row().key("rest").pin(whole, whole, whole, whole).center_y().child(name()).group_opacity(1.0, 0.0))
            .child(
                row().key("keyed")
                    .pin(whole, whole, whole, whole)
                    .flex_wrap()
                    .gap(8.0)
                    .clip_soft(0.0)
                    .a11y_hidden()
                    .group_opacity(0.0, 1.0)
                    .child(row().grow(1.0).min_w(0.0).h(28.0).center_y().child(name()))
                    .child(row().key("hint").h(28.0).center_y().child(crate::keymap::chips(p, keys))),
            ),
    )
}

pub(crate) fn sidebar(s: &App, p: &Pal) -> El {
    let switching = s.switching_layout();
    let aside = el().key("sidebar").role("navigation").h_full().mr(-GAP_ROOM).motion(if switching { GLIDE } else { SIDEBAR_SPRING });
    if !s.shows_sidebar() {
        return aside.w(GAP_ROOM).clip_soft(0.0);
    }
    let (w, open, peek, k) = (*s.sidebar_w, *s.sidebar_open, s.peek_state(), &s.diag.knobs);
    let peek_shown = peek.shown();
    let reduced = *s.appearance_state.reduced_motion;
    let away = !open && !peek.open();
    let rtl = opencode_i18n::direction() == opencode_i18n::Direction::Rtl;
    let surface = w + if peek_shown { GAP_ROOM } else { 0.0 };
    let x = if away && !(reduced && peek_shown) { if rtl { surface } else { -surface } } else { 0.0 };
    let slide = match peek {
        SidebarPeekState::Leaving { .. } => Spring::new(k.get(&PEEK_OUT), 0.0),
        _ if peek_shown => Spring::new(k.get(&PEEK_IN), 0.0),
        _ => SIDEBAR_SPRING,
    };
    let (inner_opacity, inner_fade): (f32, rune::Anim) = match () {
        _ if peek_shown && reduced => (if away { 0.0 } else { 1.0 }, PEEK_FADE.into()),
        _ if !peek_shown && reduced && !open => (0.0, SIDEBAR_SPRING.into()),
        _ => (1.0, INSTANT),
    };
    let (dim_opacity, dim_fade): (f32, rune::Anim) = match () {
        _ if peek_shown || reduced => (0.0, INSTANT),
        _ if open => (0.0, SIDEBAR_SPRING.into()),
        _ => (1.0 - FADE_FLOOR, SIDEBAR_SPRING.into()),
    };
    let row_h = chrome().row_h;
    let body = contents_region(s, p, chrome().top() - row_h, surface, peek_shown);
    let dim = el()
        .key("sidebar-dim")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(p.bg_deep)
        .opacity(dim_opacity)
        .opacity_motion(dim_fade)
        .a11y_hidden();
    let mut inner = col()
        .key("sidebar-inner")
        .w(surface)
        .pin(Some(0.0), Some(row_h), None, Some(0.0))
        .fill(p.bg_deep)
        .offset(x, 0.0)
        .offset_motion(slide)
        .opacity(inner_opacity)
        .opacity_motion(inner_fade)
        .child(body)
        .child(dim);
    let lift = if peek.open() { k.get(&PEEK_SHADOW) } else { 0.0 };
    let tint = |c: Color| c.alpha((c.a * lift).min(1.0));
    let blur = k.get(&PEEK_SHADOW_BLUR);
    inner = inner
        .box_shadow(Shadow { x: if rtl { -blur / 3.0 } else { blur / 3.0 }, blur, color: tint(p.shadow), ..Shadow::default() })
        .box_shadow(Shadow { x: if rtl { -1.0 } else { 1.0 }, blur: 4.0, color: tint(p.shadow), ..Shadow::default() })
        .box_shadow(Shadow { color: tint(p.floating[2].color), ..p.floating[2] });
    if away && !peek_shown {
        inner = inner.inert().a11y_hidden();
    }
    let aside = aside.w(if open { w } else { 0.0 } + GAP_ROOM);
    if peek_shown {
        aside.child(inner.raise())
    } else {
        aside.clip_soft(0.0).child(inner)
    }
}

const GAP_ROOM: f32 = 8.0;

fn surface_width(s: &App) -> f32 {
    *s.sidebar_w + if s.peek_state().shown() { GAP_ROOM } else { 0.0 }
}

fn contents_region(s: &App, p: &Pal, top: f32, surface: f32, peek_shown: bool) -> El {
    let inputs = (
        (p.theme, p.generation, p.dark),
        format!("{:?}", chrome()),
        opencode_i18n::locale().id(),
        crate::plugin_host::surfaces_version(s),
        crate::plugin_host::ui::tooltip::slot_version_any(s, &["slot:sidebar.header:", "slot:sidebar.section:", "titlebar:"]),
        crate::keymap::overrides::version(),
        surface.to_bits(),
        peek_shown,
    );
    rune::region_with("sidebar-contents", inputs, || contents(s, p, top, peek_shown))
}

fn contents(s: &App, p: &Pal, top: f32, peek_shown: bool) -> El {
    let chrome = chrome();
    let home = s.route == Route::Home && !s.settings_open();
    let new = || action_row(p, "new", &ic::EDIT, t!("command.session.new"), crate::keymap::Bind::TabNew.keycaps(), false)
        .matched(super::titlebar::NAV_NEW).matched_crop().motion(GLIDE)
        .on_press_tx(|s: &mut App, tx: &mut Tx| s.new_session(tx))
        .on_secondary_press(|s: &mut App, press, tx| crate::recently_closed::open(s, press, tx));
    let header_slots = crate::plugin_host::sidebar_header_slots(s, p);
    let has_native_header = chrome.sidebar_header();
    let header_in_row = has_native_header && !header_slots.is_empty();
    let header_standalone = !has_native_header && !header_slots.is_empty();
    let mut header_slots_iter = Some(header_slots);
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .pt(top)
        .pl(INSET_START)
        .pr(if peek_shown { INSET_END + GAP_ROOM } else { INSET_END })
        .pb(10.0)
        .children(has_native_header.then(|| {
            row()
                .key("sidebar-header")
                .w_full()
                .h(48.0)
                .mb(2.0)
                .gap(8.0)
                .center_y()
                .window_drag()
                .child(el().key("lights").w((chrome.lights_end - INSET_START).max(0.0)).h(28.0))
                .children(cfg!(target_os = "linux").then(|| crate::app_menu::button(s, p).ml(-2.0)))
                .child(spacer())
                .children(header_in_row.then(|| {
                    row()
                        .key("plugin-sidebar-header")
                        .gap(4.0)
                        .center_y()
                        .no_window_drag()
                        .children(header_slots_iter.take().unwrap_or_default())
                }))
                .child(el().key("toggle-slot").size(28.0, 28.0))
        }))
        .children(header_standalone.then(|| {
            row()
                .key("plugin-sidebar-header")
                .w_full()
                .min_h(28.0)
                .mb(4.0)
                .gap(4.0)
                .center_y()
                .children(header_slots_iter.take().unwrap_or_default())
        }))
        .children((s.nav_surface() != crate::tabs::actions::NavSurface::NewNavSessions).then(|| {
            col().key("actions").w_full().gap(3.0).children(actions(s, p, home, new))
        }))
        .children({
            let sections = crate::plugin_host::sidebar_section_slots(s, p);
            (!sections.is_empty()).then(|| col().key("plugin-sidebar-sections").w_full().mt(10.0).gap(8.0).children(sections))
        })
        .children((s.nav_surface() != crate::tabs::actions::NavSurface::NewNavSessions).then(|| {
            if crate::tabs::groups::on(s) { tab_groups::controls(s, p) } else { el().key("tabs-gap").w_full().h(16.0) }
        }))
        .child(list(s, p))
        .children(crate::plugin_host::sidebar_items(s, p))
}

fn actions(s: &App, p: &Pal, home: bool, new: impl Fn() -> El) -> Vec<El> {
    let home_row = || {
        let (label, glyph) = pinned_area::home_label(s);
        action_row(p, "home", glyph, label, crate::keymap::Bind::Home.keycaps(), home)
            .matched(super::titlebar::NAV_HOME).matched_crop().motion(GLIDE)
            .on_press_tx(|s: &mut App, tx: &mut Tx| {
                s.toggle_home(tx);
            })
    };
    let search = || {
        action_row(p, "search", &ic::MAGNIFYING_GLASS, t!("command.session.search"), crate::keymap::Bind::SessionSearch.keycaps(), false)
            .matched(super::titlebar::NAV_SEARCH).matched_crop().motion(GLIDE)
            .on_press_tx(|s: &mut App, tx: &mut Tx| {
                s.close_settings();
                s.open_session_search(tx)
            })
    };
    let settings = || {
        action_row(p, "sidebar-settings", &ic::SETTINGS_GEAR, t!("sidebar.settings"), crate::keymap::Bind::Settings.keycaps(), s.settings_open())
            .on_press_tx(|s: &mut App, tx| s.toggle_settings(tx))
    };
    let automations_open = *s.route == Route::Automations && !s.settings_open();
    let automations = || {
        action_row(p, "vertical-tabs-automations", &crate::automations::CLOCK, t!("automations.title"), vec![], automations_open)
            .matched(super::titlebar::NAV_AUTOMATIONS).matched_crop().motion(GLIDE)
            .on_press_tx(|s: &mut App, tx: &mut Tx| crate::automations::toggle(s, tx))
    };
    let mut out = Vec::with_capacity(4);
    if s.settings.navigation_prototype() {
        out.push(new());
        out.push(home_row());
        out.push(automations());
        out.push(settings());
    } else if s.project_navigation() {
        out.push(new());
        out.push(search());
        out.push(automations());
        out.push(settings());
    } else {
        out.push(home_row());
        out.push(search());
        out.push(automations());
        out.push(new());
    }
    out
}

fn list(s: &App, p: &Pal) -> El {
    use crate::tabs::actions::NavSurface;
    match s.nav_surface() {
        NavSurface::Inbox => super::inbox::inbox(s, p, (INSET_START, INSET_END)),
        NavSurface::Customize => customized::customized(s, p),
        NavSurface::Recent => recent::recent(s, p),
        NavSurface::ConsolidatedList => recent::recent_consolidated(s, p),
        NavSurface::ConsolidatedSections => sections::list(s, p, pinned_area::vertical(s, p, true)),
        NavSurface::ConsolidatedTabs => pinned_area::side_tabs(s, p),
        NavSurface::TabGroups => tab_groups::list(s, p),
        NavSurface::Sections => sections::list(s, p, None),
        NavSurface::NewNavSessions => crate::shell::navigation::list::view(s, p),
        NavSurface::NewNavTabs => crate::shell::navigation::tabs::vertical(s, p),
        NavSurface::Narrow | NavSurface::PlainTabs => tab_strip(s, p, "tabs", TabOrientation::Vertical, None, None),
    }
}

pub(crate) fn peek(s: &App) -> Vec<El> {
    if !s.shows_sidebar() {
        return vec![];
    }
    let chrome = chrome();
    let edge = el()
        .key("peek-edge")
        .pin(Some(0.0), Some(chrome.top() + EDGE_TOP), None, Some(0.0))
        .w(s.diag.knobs.get(&PEEK_EDGE))
        .on_hover_change(|s: &mut App, inside, tx: &mut Tx| {
            tx.live_only();
            let can_peek = !*s.sidebar_open && can_peek(s);
            s.queue_peek(PeekEvent::Edge { inside, can_peek, held: held(s) }, tx);
        });
    let corridor = el()
        .key("peek-corridor")
        .pin(Some(0.0), Some(chrome.row_h), None, Some(0.0))
        .w(surface_width(s) + CORRIDOR)
        .on_hover_change(|s: &mut App, inside, tx: &mut Tx| {
            tx.live_only();
            s.queue_peek(PeekEvent::Corridor { inside, held: held(s) }, tx);
        });
    vec![edge, corridor]
}

fn held(s: &App) -> bool {
    s.popup.is_open()
        || s.kernel.slots.get(&crate::session_menu::MENUS).renaming().is_some()
        || crate::tabs::sections::state(s).naming.editing().is_some()
}

fn can_peek(s: &App) -> bool {
    !s.popup.is_open()
        && s.gestures.tab_drag.dragging().is_none()
        && !crate::tabs::sections::state(s).drag.is_gesture()
        && matches!(*s.gestures.sidebar_drag, Resize::Idle)
        && s.kernel.slots.get(&crate::session_menu::MENUS).confirming().is_none()
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Resize { #[default] Idle, Pressed(f32), Dragging(f32) }

enum ResizeEvent { Press(f32), Move(f32), Release, Cancel }

fn resize_step(state: &mut Resize, event: ResizeEvent) -> Option<f32> {
    match (*state, event) {
        (Resize::Idle, ResizeEvent::Press(w)) => *state = Resize::Pressed(w),
        (Resize::Pressed(from) | Resize::Dragging(from), ResizeEvent::Move(dx)) if dx != 0.0 || matches!(*state, Resize::Dragging(_)) => {
            *state = Resize::Dragging(from);
            return Some((from + dx).clamp(SIDEBAR_MIN, SIDEBAR_MAX));
        }
        (Resize::Dragging(from), ResizeEvent::Cancel) => { *state = Resize::Idle; return Some(from); }
        (_, ResizeEvent::Cancel | ResizeEvent::Release) => *state = Resize::Idle,
        _ => {}
    }
    None
}

pub(super) fn resize_handle(w: f32) -> El {
    el().key("sidebar-resize")
        .absolute(w, chrome().row_h)
        .w(8.0)
        .h_full()
        .cursor(Cursor::ResizeColumn)
        .on_drag(|s: &mut App, d: &mut Drag, tx: &mut Tx| {
            tx.instant();
            let event = match d.phase {
                Phase::Down => ResizeEvent::Press(*s.sidebar_w),
                Phase::Move => {
                    let dx = if opencode_i18n::direction() == opencode_i18n::Direction::Rtl { -d.dx } else { d.dx };
                    ResizeEvent::Move(dx)
                }
                Phase::Up if d.cancelled() => ResizeEvent::Cancel,
                Phase::Up => ResizeEvent::Release,
            };
            if let Some(width) = resize_step(&mut s.gestures.sidebar_drag, event) { *s.sidebar_w = width; }
        })
}

pub(super) fn toggle_button(s: &App, p: &Pal, open: bool) -> El {
    let current = s.current_tab();
    let unread = !open && s.tabs.iter().any(|t| s.tab_visible(t) && Some(t.uid()) != current && matches!(s.tab_status_of(t), Some(TabStatus::Unread | TabStatus::Failed)));
    let mut b = el()
        .key("sidebar-toggle")
        .role("button")
        .label(if unread { t!("command.sidebar.toggle.unread") } else { t!("command.sidebar.toggle") })
        .help(t!("command.sidebar.toggle")).help_keys(crate::keymap::Bind::Sidebar.keycaps())
        .size(28.0, 28.0)
        .radius(6.0)
        .focus_inset(p)
        .center()
        .hover(p.hover)
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .on_press_tx(|s: &mut App, tx: &mut Tx| {
            s.toggle_sidebar(tx);
        })
        .child(icon(&ic::LAYOUT_LEFT_FULL, 16.0).color(p.icon_muted).mirror_in_rtl().absolute(6.0, 6.0).opacity(if open { 1.0 } else { 0.0 }).opacity_motion(SIDEBAR_SPRING))
        .child(icon(&ic::LAYOUT_LEFT, 16.0).color(p.icon_muted).mirror_in_rtl().absolute(6.0, 6.0).opacity(if open { 0.0 } else { 1.0 }).opacity_motion(SIDEBAR_SPRING));
    if unread {
        let ring = 7.0 + 3.0;
        b = b.child(el().key("unread").absolute(6.0 + 16.0 - ring / 2.0 - 1.0, 6.0 - ring / 2.0 + 1.0).size(ring, ring).radius(ring / 2.0).fill(p.bg_deep).center().child(el().size(7.0, 7.0).radius(3.5).fill(p.bg_accent)));
    }
    b
}

pub(super) fn sidebar_toggle(s: &App, p: &Pal, open: bool, w: f32) -> El {
    let (x, y) = chrome().toggle_at(open, w);
    let toggle = toggle_button(s, p, open).absolute(x, y).motion(SIDEBAR_SPRING);
    if s.peek_state().shown() { toggle.raise() } else { toggle }
}

pub(crate) fn collapsed_slot(s: &App) -> El {
    let w = if chrome().collapsed_slot() == 0.0 {
        0.0
    } else {
        let open = *s.sidebar_open || !s.shows_sidebar();
        chrome().toggle_space(open)
    };
    el().key("toggle-space").w(w).h(28.0).motion(SIDEBAR_SPRING)
}

pub(crate) use session_view::style::{activity_ring, activity_ring_sized};