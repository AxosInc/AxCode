
use crate::pickers::PickerHost as _;

use rune::{
    Color, Curve, Cursor, Cx, Drag, Easing, El, Icon, Key, Phase,
    Align, Side, Spring, TextStyle, Tx, col, el, icon, row, spacer, text,
};

use rune_theme_opencode::icons as ic;
use opencode_ui::focus::FocusExt;
use opencode_ui::tab::TabExt;
use opencode_kit::model::{self, SessionInfo, Transcript};
use crate::palette::{Elevate as _, Pal, pal};
use crate::{App, Route, TabStatus};
use crate::pickers::Kind;

mod chrome;
mod composer;
mod draft;
pub(crate) mod draft_location;
mod header;
pub(crate) mod plan_gate;
mod header_fit;
pub(crate) mod home;
pub(crate) mod location;
pub(crate) mod location_card;
pub(crate) mod move_recovery;
pub(crate) mod inbox;
mod narrow;
mod narrow_story;
mod peek_story;
mod rhythm_stories;
mod session;
mod settings_window;
mod subagents_pane;
pub(crate) mod server_unavailable;
pub(crate) mod sidebar;
pub(crate) mod tab_strip;
pub(crate) mod tab_preview;
mod titlebar;

pub(crate) use chrome::*;
pub(crate) use settings_window::window_title as settings_window_title;
pub(crate) use tab_strip::tab_strip;
pub use composer::*;
pub(crate) use draft::*;
pub(crate) use header::*;
pub(crate) use home::{home, home_modifiers};
#[cfg(feature = "stories")]
pub(crate) use home::session_row;
pub(crate) use home::list::{Hold as HomeHold, is_automation};
pub(crate) use session::*;
pub use sidebar::*;

pub(crate) use session_view::composer::PROMPT;
pub(crate) use session_view::style::{CODE, DOCK_SIDE, H2, INSTANT, UI, UI_MED, UI_SMALL};

pub(crate) const GLIDE: Spring = rune::tok::motion::GLIDE;

pub fn app(s: &App, cx: &mut Cx<App>) -> El {
    s.bump_view_runs();
    cx.zoom(*s.zoom);
    session_view::scroller::set_device_scale(cx.env().scale);
    match cx.system_contrast() {
        Some(c) => crate::themes::set_active(crate::themes::contrast(&c)),
        None => crate::themes::set_active(s.effective_theme_id()),
    }
    crate::themes::set_raised_contrast(cx.system_increased_contrast());
    let dilated = matches!(s.settings.text_renderer.mode(), Some(rune::FontSmoothing::On | rune::FontSmoothing::Windfoil));
    opencode_ui::readability::set_frame(s.settings.readability(), dilated);
    s.appearance_state.motion.note_system(cx.system_reduced_motion());
    let p = pal(s.dark(cx));
    s.workspace_panes.browser.host.set_color_scheme(s.dark(cx));
    let width = cx.layout_with("zoom", move |r| r[2].min(crate::narrow::machine::BREAKPOINT));
    let was_narrow = s.layout.narrow.is_narrow();
    let narrow = width.is_some_and(|w| s.layout.narrow.measure(w)) && s.fixture_run.stage.is_none();
    if was_narrow != narrow {
        let reading = narrow.then(|| s.active_session_id()).flatten()
            .filter(|id| !s.timeline_fx.ends.due(id) && s.displayed_session(id) == Some(*id) && !s.settings_open())
            .and_then(|id| s.timeline_fx.ends.recall.place(id).map(|(key, y)| (id.to_owned(), key, y)));
        *s.layout.narrow.reading.borrow_mut() = reading;
    }
    let layout = if narrow { crate::layout_state::TabLayout::Horizontal } else { s.tab_layout() };
    let safe = cx.safe_area().map(|inset| inset / *s.zoom);
    session_view::style::set_safe_area(safe);
    set_chrome(cx.chrome_insets(), *s.zoom, cx.env().scale, layout, narrow, s.settings.mobile_titlebar == crate::settings::TitlebarPosition::Bottom, safe[0] > 0.0);
    session_view::style::set_narrow(narrow);
    session_view::style::set_pointer(cx.hover_none(), cx.touch_controls());
    session_view::style::set_content_w(session_view::TimelineHost::content_width(s));
    if cfg!(target_os = "macos") {
        cx.set_titlebar(if s.window.is_settings() {
            settings_mac_titlebar()
        } else {
            mac_titlebar(layout, *s.zoom, chrome().bottom)
        });
    } else {
        cx.titlebar_height(titlebar_height(*s.zoom));
    }
    cx.caption_color(if p.forced { p.text } else { caption_color(p.bg_deep) });
    cx.foreground(p.text);
    cx.focus_ring(opencode_ui::focus::WIDTH, opencode_ui::focus::OFFSET, opencode_ui::focus::color(p));
    cx.web_focus();
    if s.plugins.force_focus {
        cx.force_focus_rings();
    }
    let tip = rune_kit::TooltipStyle::from_kit(crate::palette::kit(p), rune_kit::TooltipAppearance::Compact);
    let tip_font = opencode_ui::tooltip::compact_text_style(tip.text_style());
    let (tip_px, tip_py) = opencode_ui::tooltip::COMPACT_PADDING;
    cx.help_look(tip.padding(tip_px, tip_py).font(tip_font).help_look());
    cx.mark_texts(crate::quote::marks(s));
    crate::icons::prepare(s, cx);
    crate::diagram::prepare(s);
    crate::files::link_tip::prepare(s);
    let mut inner = match *s.fixture_run.stage {
        Some(st) => {
            cx.reduced_motion(*s.appearance_state.reduced_motion);
            crate::stories::page(s, p, st)
        }
        None if s.window.is_settings() => settings_window::shell(s, cx),
        None => shell(s, cx),
    };
    inner = inner.children(s.kernel.overlay_dispatcher.render_all(s, cx));
    let root = el().key("zoom");
    let [top, right, bottom, left] = safe;
    let root = if top + right + bottom + left > 0.0 { root.pt(top).pr(right).pb(bottom).pl(left).fill(p.bg_deep) } else { root };
    let root = root.dir(ui_direction());
    root.on_key_preview(|s: &mut App, ev, tx| {
            s.sidebar_inbox.focus.note_key(ev);
            tx.live_only();
            false
        })
        .on_any_press(|s: &mut App, _, _, tx| {
            s.sidebar_inbox.focus.note_pointer();
            tx.live_only();
        })
        .on_key_up(|s: &mut App, ev, tx| crate::dictation::key_up(s, ev, tx))
        .on_window_focus(|s: &mut App, focused, tx| {
            s.plugins.window_blurred.set(!focused);
            if !focused {
                #[cfg(not(target_arch = "wasm32"))]
                s.workspace_panes.browser.host.close_extension_popup();
                s.clear_app_link_reviews();
                s.clear_preview(tx);
                crate::tab_hints::window_left(s, tx);
                crate::tabs::sections::window_left(s, tx);
                crate::panels::release_strip_width_holds(s);
            }
            if focused { crate::launch::network_available(s, tx); }
            crate::tips::on_focus(s, focused);
        })
        .on_layout_tx(|s: &mut App, rect, tx: &mut Tx| {
            #[cfg(not(target_arch = "wasm32"))]
            let closed_popup = s.workspace_panes.browser.host.observe_window_size(rect[2], rect[3]);
            #[cfg(target_arch = "wasm32")]
            let closed_popup = false;
            let flipped = s.observe_app_link_window_rect(rect, tx);
            if !crate::narrow::settle(s, tx) && !flipped && !closed_popup { tx.live_only(); }
        })
        .on_magnify(|s: &mut App, ev, tx| s.pinch(ev, tx))
        .on_spellcheck(s.settings.spellcheck, |s: &mut App, on, _| s.change_settings(|x| x.spellcheck = on))
        .on_spellcheck_languages(|s: &mut App, tags, _| s.change_settings(|x| x.spellcheck_languages = tags))
        .w_full()
        .h_full()
        .center()
        .hover_motion_within(INSTANT, INSTANT)
        .child(crate::glitch::wrap(s, el().key("zoomed").w_full().h_full().child(inner)))
        .child(crate::knobs::layer(s))
        .child(crate::surfaces::ambience::effects(s, p, cx))
        .child(crate::surfaces::pets::layer(s, cx, p.dark).unwrap_or_else(|| el().key("pets-layer")))
}

fn shell(s: &App, cx: &mut Cx<App>) -> El {
    let p = crate::surfaces::infinite::window_pal(s, pal(s.dark(cx)));
    let wall = crate::surfaces::wall::translucent(s);
    cx.time_scale(crate::knobs::time_scale(s));
    cx.reduced_motion(*s.appearance_state.reduced_motion);
    cx.time_scale(crate::knobs::time_scale(s));
    let w = *s.sidebar_w;
    let side_tabs = s.shows_sidebar();
    let inset = if s.narrow() { 1.0 } else { 8.0 };
    let open = *s.sidebar_open && side_tabs;
    let win_w = if s.side_mounted() {
        cx.layout_size("zoom").map_or(0.0, |[w, _]| w)
    } else {
        0.0
    };
    let need_panel_sz = (!s.settings_open() && matches!(*s.route, Route::Draft(_) | Route::Home | Route::Automations)) || s.composer_ext.attach.drop.present();
    let panel_sz = if need_panel_sz {
        cx.layout_size("panel").map_or((0.0, 0.0), |[w, h]| (w, h))
    } else {
        (0.0, 0.0)
    };
    let settings_sz = if s.settings_open() { cx.layout_size("panel").map_or((0.0, 0.0), |[w, h]| (w, h)) } else { (0.0, 0.0) };
    let side_reg = (!s.settings_open() && s.bottom_has_candidate()).then(|| s.resolve_side_region()).flatten();
    let bottom_reserve = crate::panels::view::bottom_reserve_height(s, side_reg.as_deref());
    let dock = crate::panels::view::bottom_dock(s, side_reg.as_deref(), p, cx);
    let bleed = cfg!(target_arch = "wasm32") && s.sidebar_shown_w() == 0.0 && win_w == 0.0 && dock.is_none();
    let [_, inset_r, inset_b, inset_l] = if bleed { session_view::style::safe_area() } else { [0.0; 4] };
    let switching = s.switching_layout();
    let bar_inputs = (
        (p.theme, p.generation, p.dark),
        format!("{:?} {:?}", chrome(), cx.chrome_insets()),
        opencode_i18n::locale().id(),
        s.zoom.to_bits(),
        *s.sidebar_open,
        s.can_tear(),
        crate::tab_hints::shown(s),
        crate::plugin_host::surfaces_version(s),
        crate::plugin_host::ui::tooltip::slot_version_any(s, &["titlebar:"]),
    );
    let band = (chrome().row_h > 0.0)
        .then(|| rune::region_with("titlebar", bar_inputs, || titlebar::titlebar(s, p, cx).unwrap_or_else(el)))
        .map(|bar| {
            let band = el().key("titlebar-band").role("banner").h(chrome().row_h).pl(inset_l).pr(inset_r).transition(rune::Transition::none()).child(bar);
            if chrome().bottom { band.pin(Some(0.0), None, Some(0.0), Some(0.0)) } else { band.pin(Some(0.0), Some(0.0), Some(0.0), None) }
        });
    let (band_below, band) = if switching { (band, None) } else { (None, band) };
    let main = [s.sidebar_shown_w(), chrome().main_top()];
    let surface = |frame: El| {
        let frame = frame.grow(1.0).shrink().ml(inset).mt(chrome().top()).mr(inset).mb(8.0 + bottom_reserve + chrome().foot())
            .radius(10.0).fill(if wall { p.bg_base.alpha(0.55) } else { p.bg_base }).elevate(p.raised).clip_soft(0.0);
        if switching { frame.motion(GLIDE).raise() } else { frame.motion(crate::panels::view::SIDE_SPRING).motion_snaps() }
    };
    let page = col()
        .key("panel")
        .role("main")
        .on_background_press(|s: &mut App| {
            let side = s.kernel.slots.get_mut(&crate::panels::SIDE);
            side.focus.blur();
            side.menu.close();
        })
        .on_drop_files(crate::dropzone::drop)
        .accepts_files(|path| !session_view::images::drag::is_own(path))
        .on_drop_hover(crate::dropzone::hover)
        .child(if s.settings_open() { crate::settings::page(s, p, settings_sz) } else { match &*s.route {
            Route::Home => home(s, p, [panel_sz.0, panel_sz.1], cx.layout_size("zoom").unwrap_or([0.0, 0.0])),
            Route::Automations => crate::automations::view::page(s, p, [panel_sz.0, panel_sz.1]),
            Route::Session { id, .. } => session_page(s, p, id),
            Route::Draft(_) => draft_page(s, p, panel_sz.0),
        } })
        .child(crate::dropzone::overlay(s, p, panel_sz));
    let panel = if inset_l + inset_r > 0.0 {
        surface(col().key("panel-frame").pl(inset_l).pr(inset_r)).child(page.grow(1.0).w_full().min_h(0.0))
    } else {
        surface(page)
    };
    let mut root = row()
        .key("window")
        .role("window")
        .fill(if wall { rune::Color::TRANSPARENT } else { p.bg_deep })
        .w_full()
        .h_full();
    #[cfg(not(target_arch = "wasm32"))]
    {
        root = root
            .pointer_buttons([rune::PointerButton::Back, rune::PointerButton::Forward])
            .on_background_press_tx(|s: &mut App, tx: &mut Tx| match tx.button() {
                rune::PointerButton::Back => { s.navigate(false, tx); }
                rune::PointerButton::Forward => { s.navigate(true, tx); }
                _ => {}
            });
    }
    root = root
        .children(sidebar::peek(s))
        .child(sidebar_region(s, p))
        .children(band_below)
        .child(el().key("drag-inset").pin(Some(0.0), Some(0.0), Some(chrome().caption_w), None).h(chrome().top()).window_drag().unmirrored())
        .children(band)
        .children(crate::panels::view::side_toggle(s, p).map(|toggle| {
            let toggle = match s.active_session_id() {
                Some(id) => rune_kit::ScrollBar::scroll_bar_hover(toggle, &format!("scroll-{id}")),
                None => toggle,
            };
            toggle.paint_order(1).paint_contained(main)
        }))
        .child(row().key("main-content").grow(1.0).min_w(0.0).h_full().paint_contained(main).child(panel))
        .child(crate::panels::view::side_region(s, p, win_w, bottom_reserve, main, cx));
    if let Some(dock) = dock {
        root = root.child(
            dock.pin(Some(s.sidebar_shown_w()), None, Some(0.0), Some(0.0))
                .motion(crate::panels::view::SIDE_SPRING)
                .paint_contained(main),
        );
    }
    if let Some(cover) = (!s.settings_open()).then(|| crate::plugin_host::server_cover(s, p)).flatten() {
        root = root.child(cover.pin(Some(s.sidebar_shown_w()), Some(chrome().main_top()), Some(0.0), Some(chrome().foot())).paint_contained(main));
    }
    if open {
        root = root.child(resize_handle(w));
    }
    if let Some(handle) = crate::panels::view::resize_handle(s, p, win_w) {
        root = root.child(handle);
    }
    if side_tabs && chrome().sidebar_header() {
        root = root.child(sidebar_toggle(s, p, *s.sidebar_open, w));
    }
    let sid = match &*s.route {
        Route::Session { id, .. } => id.as_str(),
        _ => "",
    };
    let bottom = crate::plugin_host::slot(s, p, "window.bottom", sid);
    let touch_bar = composer::touch::bar(s, p).map(|bar| bar.pl(8.0 + inset_l).pr(8.0 + inset_r).min_h(57.0 + inset_b).h(57.0 + inset_b).pb(inset_b));
    let foot_clear = if touch_bar.is_none() { inset_b } else { 0.0 };
    let wall = crate::surfaces::wall::translucent(s);
    let window = col()
        .key("window-column")
        .w_full()
        .h_full()
        .fill(if wall { rune::Color::TRANSPARENT } else { p.bg_deep })
        .child(el().key("window-main").w_full().grow(1.0).min_h(0.0).child(root))
        .children(s.fixture_run.stage.is_none().then(|| crate::surfaces::infinite::bottom_bar(s, p)))
        .children((!bottom.is_empty()).then(|| col().key("plugin-window-bottom").w_full().children(bottom)))
        .children(touch_bar)
        .pb(foot_clear);
    let scene_size = cx.window_layout("window-main").map(|r| [r[2], r[3]]).unwrap_or([win_w, 0.0]);
    // The scene stacks above the wall and the picture: props and HUD readouts do not replace
    // the background, and a scene with no painted layers leaves the wall or picture showing.
    let scene = crate::surfaces::scene::layer(p, scene_size);
    let base = crate::surfaces::wall::layer(s).or_else(|| crate::surfaces::infinite::background_layer(s));
    let window = if !crate::headless() && s.fixture_run.stage.is_none() && (base.is_some() || scene.is_some()) {
        let mut host = el()
            .key("window-bg-host")
            .w_full()
            .h_full()
            .fill(if wall { rune::Color::TRANSPARENT } else { p.bg_deep });
        if let Some(bg) = base {
            host = host.child(bg);
        }
        if let Some(scene) = scene {
            host = host.child(scene);
        }
        host.child(window)
    } else {
        window
    };
    let window = window.on_pointer_move_any(move |event, _tx| {
        crate::surfaces::scene::track_pointer(event, scene_size[0], scene_size[1]);
    });
    if !cfg!(target_arch = "wasm32") {
        return window;
    }
    let web_shell = el().key("web-shell").clip_soft(0.0).child(window);
    let web_shell = if inset_l + inset_r + inset_b > 0.0 { web_shell.pin(Some(1.0 - inset_l), Some(1.0), Some(1.0 - inset_r), Some(1.0 - inset_b)) } else { web_shell.w_full().h_full() };
    el().key("web-root").w_full().h_full().padding(1.0).fill(p.bg_deep).child(web_shell)
}


pub(crate) fn text_left() -> Align {
    match opencode_i18n::direction() {
        opencode_i18n::Direction::Ltr => Align::Start,
        opencode_i18n::Direction::Rtl => Align::End,
    }
}

pub(crate) fn ui_direction() -> rune::Direction {
    match opencode_i18n::direction() {
        opencode_i18n::Direction::Ltr => rune::Direction::Ltr,
        opencode_i18n::Direction::Rtl => rune::Direction::Rtl,
    }
}

pub(crate) fn title_of(s: &SessionInfo) -> String {
    if s.title.is_empty() { opencode_i18n::t!("rune.session.untitled").into() } else { s.title.clone() }
}

pub(crate) fn project_or_dir(project: Option<&model::Project>, dir: &str) -> String {
    project.map(|p| p.name.clone()).unwrap_or_else(|| opencode_kit::path::basename(dir).to_owned())
}

fn sidebar_region(s: &App, p: &Pal) -> El {
    let inputs = (
        (p.theme, p.generation, p.dark),
        format!("{:?}", chrome()),
        opencode_i18n::locale().id(),
        crate::plugin_host::surfaces_version(s),
        crate::plugin_host::ui::tooltip::slot_version_any(s, &["slot:sidebar.header:", "slot:sidebar.section:", "titlebar:"]),
        crate::keymap::overrides::version(),
    );
    rune::region_with("sidebar", inputs, || sidebar(s, p))
}