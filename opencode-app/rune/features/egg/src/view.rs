
use rune::{Anim, Curve, Cursor, El, Easing, PointerEvent, Transition, Tx, el, row, text};
use opencode_ui::palette::Pal;

use super::lodger::{HOLE, Stage};
use super::wordmark::{self, Grip, State};
use super::{EggHost, Geo, gpu};

pub const SINK: Easing = Easing::cubic(0.34, 1.56, 0.64, 1.0);

struct WordmarkParts {
    boxed: El,
    geo: Geo,
    stage: Stage,
    near: Option<(El, [f64; 2])>,
    grip: Option<(El, [f64; 2])>,
    lifted: bool,
}

fn wordmark_parts(s: &dyn EggHost, p: &Pal, width: f32, top: Option<f32>, dark: bool) -> WordmarkParts {
    let geo = rest_geo(width, top, dark);
    s.egg().rest.set(geo);
    let stage = geo.stage();
    let live = s.egg().live.as_deref();
    if let Some(live) = live {
        live.geo.set(read_geo(geo));
    }
    let [bx, by, bw, bh] = geo.logo;
    let k = stage.k as f32;
    let at = [(stage.x - bx) as f32, (stage.y - by) as f32];
    let mut boxed = el().key("wordmark-box").w(bw as f32).h(bh as f32).instant_changes();
    let (stem, weak) = letter_colors(p);
    let (stem, weak) = (stem.alpha(stem.a * 0.28), weak.alpha(weak.a * 0.28));
    let still = logo_at(k, stem, weak).key("wordmark").absolute(at[0], at[1]);
    boxed = boxed.child(match live {
        None => still,
        Some(l) => still.opacity(if l.page.flat == super::Flat::Page { 1.0 } else { 0.0 }).opacity_motion(Anim::INSTANT),
    });
    if live.is_some() {
        boxed = boxed.child(el().key("egg-mid").transition(Transition::none()).absolute(at[0], at[1]).size(180.0 * k, 42.0 * k).effect(gpu::MID).a11y_hidden());
    }
    let state = live.map_or(State::Hidden, |l| l.state);
    let near = live.is_none_or(|l| l.state == State::Hidden && l.board.is_none()).then(|| {
        let zone = [HOLE[0] - 24.0, HOLE[1] - 24.0];
        let el = el()
            .key("egg-near")
            .absolute(at[0] + zone[0] as f32 * k, at[1] + zone[1] as f32 * k)
            .size(48.0 * k, 48.0 * k)
            .a11y_hidden();
        (el, zone)
    });
    let grip = wordmark::grip(state);
    let grip = (grip != Grip::None).then(|| {
        let (gx, gy, gw, gh) = if grip == Grip::Hidden { (213.0, 8.0, 18.0, 14.0) } else { (234.0, 18.0, 24.0, 24.0) };
        let el = el()
            .key("egg-grip")
            .absolute(at[0] + gx as f32 * k, at[1] + gy as f32 * k)
            .size(gw as f32 * k, gh as f32 * k)
            .role("button")
            .label(opencode_i18n::t!("rune.egg.play"))
            .focusable(true)
            .preserve_focus_on_press(true)
            .hover_passes_below()
            .touch_drags_at_once();
        (el, [gx, gy])
    });
    let lifted = live.is_some_and(|l| wordmark::lifted(l.state));
    WordmarkParts { boxed, geo, stage, near, grip, lifted }
}

fn wordmark_row(boxed: El, lifted: bool) -> El {
    row().key("wordmark-row").w_full().justify_center().paint_order(if lifted { 1 } else { 0 }).child(boxed)
}

pub fn wordmark<H: EggHost + 'static>(s: &H, p: &Pal, width: f32, top: Option<f32>, dark: bool) -> El {
    let WordmarkParts { mut boxed, geo, stage, near, grip, lifted } = wordmark_parts(s, p, width, top, dark);
    if let Some((near, zone)) = near {
        boxed = boxed.child(
            near.on_pointer_move_local(move |s: &mut H, e: PointerEvent, tx: &mut Tx| {
                super::pointer_move_at(s, geo, stage.x + zone[0] * stage.k + f64::from(e.x), stage.y + zone[1] * stage.k + f64::from(e.y), tx);
            })
            .on_hover_change(|s: &mut H, inside, tx| if !inside { super::pointer_leave(s, tx) }),
        );
    }
    if let Some((grip, [gx, gy])) = grip {
        let at = move |x: f32, y: f32| (stage.x + gx * stage.k + f64::from(x), stage.y + gy * stage.k + f64::from(y));
        boxed = boxed.child(
            grip.on_key(|s: &mut H, ev, tx| super::grip_key(s, ev, tx))
                .on_pointer_move_local(move |s: &mut H, e: PointerEvent, tx: &mut Tx| {
                    let (x, y) = at(e.x, e.y);
                    super::pointer_move_at(s, geo, x, y, tx);
                })
                .on_drag(move |s: &mut H, d, tx| {
                    let (x, y) = at(d.x, d.y);
                    match d.phase {
                        rune::Phase::Down if tx.button() == rune::PointerButton::Primary => super::grab_at(s, geo, x, y, tx),
                        rune::Phase::Down => {}
                        rune::Phase::Move => super::pointer_move_at(s, geo, x, y, tx),
                        rune::Phase::Up => super::release(s, tx),
                    }
                }),
        );
    }
    wordmark_row(boxed, lifted)
}

pub fn logo_at(k: f32, stem: rune::Color, weak: rune::Color) -> El {
    // AXCODE wordmark from packages/app/src/new-session/wordmark-glyphs.ts GRID (60x14 cells of 3 units).
    // 1 = counter shadow, 2 = light "ax", 3 = strong "code".
    const RECTS: [(f32, f32, f32, f32, u8); 40] = [(138., 0., 6., 6., 3), (3., 6., 18., 3., 2), (30., 6., 6., 6., 2), (48., 6., 6., 6., 2), (60., 6., 24., 6., 3), (90., 6., 24., 6., 3), (120., 6., 24., 6., 3), (150., 6., 24., 6., 3), (0., 9., 6., 9., 2), (6., 9., 12., 9., 1), (18., 9., 6., 9., 2), (33., 12., 6., 6., 2), (45., 12., 6., 6., 2), (60., 12., 6., 18., 3), (90., 12., 6., 18., 3), (108., 12., 6., 18., 3), (120., 12., 6., 18., 3), (138., 12., 6., 18., 3), (150., 12., 6., 6., 3), (168., 12., 6., 6., 3), (0., 18., 24., 3., 2), (36., 18., 12., 6., 2), (66., 18., 18., 12., 1), (96., 18., 12., 12., 1), (126., 18., 12., 12., 1), (150., 18., 24., 6., 3), (0., 21., 6., 12., 2), (6., 21., 12., 12., 1), (18., 21., 6., 12., 2), (33., 24., 6., 6., 2), (45., 24., 6., 6., 2), (150., 24., 6., 6., 3), (156., 24., 18., 6., 1), (30., 30., 6., 6., 2), (48., 30., 6., 6., 2), (60., 30., 24., 6., 3), (90., 30., 24., 6., 3), (120., 30., 24., 6., 3), (150., 30., 24., 6., 3), (3., 33., 18., 3., 2)];
    let mut logo = el().size(60.0 * 3.0 * k, 14.0 * 3.0 * k).dir(rune::Direction::Ltr);
    for (x, y, w, h, cls) in RECTS {
        let fill = match cls {
            1 => weak,
            2 => stem.alpha(stem.a * 0.55),
            _ => stem,
        };
        logo = logo.child(el().absolute(x * k, y * k).size(w * k, h * k).fill(fill));
    }
    logo
}

fn rest_geo(width: f32, top: Option<f32>, dark: bool) -> Geo {
    let width = f64::from(if width > 0.0 { width } else { 1280.0 });
    // packages/app/src/new-session/wordmark.tsx: w-full max-w-[320px], aspect 180 / 42.
    let span = (width - 48.0).min(320.0);
    let content = (width - 48.0).min(880.0);
    let x = 24.0 + (width - 48.0 - content) / 2.0 + (content - span) / 2.0;
    let y = f64::from(top.unwrap_or(0.0));
    Geo { panel: [0.0, 0.0, width, 0.0], logo: [x, y, span, span * 42.0 / 180.0], composer: None, wrap: None, radius: f64::from(opencode_ui::style::COMPOSER_RADIUS), dark }
}

fn read_geo(rest: Geo) -> Geo {
    let Some(panel) = rune::memo::layout("draft") else { return rest };
    let rel = |r: [f32; 4]| [f64::from(r[0] - panel[0]), f64::from(r[1] - panel[1]), f64::from(r[2]), f64::from(r[3])];
    let logo = rune::memo::layout("wordmark-box").map_or(rest.logo, rel);
    let composer = rune::memo::layout("composer").map(rel);
    let wrap = rune::memo::layout("draft-composer").map(rel);
    Geo { panel: [f64::from(panel[0]), f64::from(panel[1]), f64::from(panel[2]), f64::from(panel[3])], logo, composer, wrap, ..rest }
}

fn under_parts(s: &dyn EggHost) -> Option<(Option<El>, El)> {
    let live = s.egg().live.as_deref()?;
    let slot = (live.board.is_some() || live.game.is_some()).then(|| el().key("egg-back").transition(Transition::none()).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).effect(gpu::BACK).a11y_hidden());
    let surface = el()
        .key("egg-panel")
        .transition(Transition::none())
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .a11y_hidden()
        .touch_drags_at_once();
    Some((slot, surface))
}

pub fn under<H: EggHost + 'static>(s: &H) -> [Option<El>; 2] {
    let Some((slot, surface)) = under_parts(s) else { return [None, None] };
    let surface = surface
        .on_pointer_move_local(|s: &mut H, e: PointerEvent, tx: &mut Tx| super::pointer_move(s, f64::from(e.x), f64::from(e.y), tx))
        .on_hover_change(|s: &mut H, inside, tx| if !inside { super::pointer_leave(s, tx) } else { super::pointer_entered(s, tx) })
        .on_drag(|s: &mut H, d, tx| match d.phase {
            rune::Phase::Down if tx.button() == rune::PointerButton::Primary => super::panel_press(s, f64::from(d.x), f64::from(d.y), tx),
            rune::Phase::Up => super::panel_release(s),
            _ => {}
        });
    [slot, Some(surface)]
}

pub fn front(s: &dyn EggHost) -> Option<El> {
    let live = s.egg().live.as_deref()?;
    live.board.as_ref()?;
    Some(el().key("egg-front").transition(Transition::none()).absolute(0.0, 0.0).size(1.0, 1.0).effect(gpu::FRONT).a11y_hidden())
}

pub fn composer_wrap(s: &dyn EggHost, wrap: El) -> El {
    let Some(live) = s.egg().live.as_deref() else { return wrap };
    let over = wordmark::drop_over(live.state);
    let sink = Anim::new(Curve::tween(0.26, SINK));
    let wrap = wrap.offset(0.0, if over { 3.0 } else { 0.0 }).scale(if over { 0.985 } else { 1.0 }).offset_motion(sink).scale_motion(sink);
    if live.page.composer_hidden { wrap.inert() } else { wrap }
}

pub fn composer_part(s: &dyn EggHost, part: El) -> El {
    let Some(live) = s.egg().live.as_deref() else { return part };
    part.opacity(if live.page.composer_hidden { 0.0 } else { 1.0 }).opacity_motion(Anim::new(Curve::tween(0.16, Easing::EASE_OUT)))
}

fn over_parts(s: &dyn EggHost, p: &Pal) -> Option<(El, El)> {
    let live = s.egg().live.as_deref()?;
    let g = live.game.as_deref()?;
    let css = || Anim::new(Curve::tween(0.3, Easing::cubic(0.4, 0.0, 0.2, 1.0)));
    let pills = (0..super::brick::machine::LIVES - 1).map(|i| {
        let left = i < g.spares;
        el().key(format!("egg-spare-{i}")).size(20.0, 6.0).radius(3.0).fill(p.icon_faint)
            .opacity(if left { 1.0 } else { 0.0 }).offset(0.0, if left { 0.0 } else { 4.0 })
            .opacity_motion(css()).offset_motion(css())
    });
    let hud = el()
        .key("egg-hud")
        .transition(Transition::none())
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .a11y_hidden()
        .opacity(if g.hud { 1.0 } else { 0.0 })
        .opacity_motion(css())
        .child(el().key("egg-wall-l").pin(Some((g.l - 1.0) as f32), Some(0.0), None, Some(0.0)).w(1.0).fill(p.border))
        .child(el().key("egg-wall-r").pin(Some(g.r as f32), Some(0.0), None, Some(0.0)).w(1.0).fill(p.border))
        .child(text(g.score_text()).key("egg-score").font(SCORE).color(p.faint).pin(None, Some(12.0), Some(16.0), None))
        .child(row().key("egg-spares").gap(6.0).pin(Some(16.0), None, None, Some(16.0)).children(pills));
    let surface = el()
        .key("egg-game")
        .transition(Transition::none())
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .role("group")
        .label(opencode_i18n::t!("rune.egg.help"))
        .cursor(if live.page.cursor_hidden { Cursor::Hidden } else { Cursor::Default })
        .focusable(true)
        .touch_drags_at_once();
    Some((hud, surface))
}

pub fn over<H: EggHost + 'static>(s: &H, p: &Pal) -> Vec<El> {
    let Some((hud, surface)) = over_parts(s, p) else { return Vec::new() };
    let surface = surface
        .on_key(|s: &mut H, ev, tx| super::game_key(s, ev, true, tx))
        .on_key_up(|s: &mut H, ev, tx| super::game_key(s, ev, false, tx))
        .on_physical_input(|s: &mut H, ev, _| {
            if matches!(ev, rune::PhysicalInput::FocusLost) {
                super::blur(s);
            }
            false
        })
        .on_pointer_move_local(|s: &mut H, e: PointerEvent, tx: &mut Tx| super::pointer_move(s, f64::from(e.x), f64::from(e.y), tx))
        .on_drag(|s: &mut H, d, tx| match d.phase {
            rune::Phase::Down if tx.button() == rune::PointerButton::Primary => super::panel_press(s, f64::from(d.x), f64::from(d.y), tx),
            rune::Phase::Move => super::pointer_move(s, f64::from(d.x), f64::from(d.y), tx),
            _ => {}
        });
    vec![hud, surface]
}

const SCORE: rune::TextStyle = rune::TextStyle::new(11.0, 400.0).mono().lh(16.0).features("\"tnum\"");

pub fn letter_colors(p: &Pal) -> (rune::Color, rune::Color) {
    let hex = |h: &str| rune::color::hex(h).unwrap_or(rune::Color::BLACK);
    match (p.theme, p.dark) {
        (0, true) => (hex("#7e7e7e"), hex("#343434")),
        (0, false) => (hex("#8f8f8f"), hex("#8f8f8f").alpha(0.3)),
        (_, _) => (p.standard.icon, p.standard.icon.alpha(0.3)),
    }
}