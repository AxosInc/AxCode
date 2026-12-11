
use rune::{El, Tx, col, icon, row, text};
use rune_theme_opencode::icons as ic;

use crate::TimelineHost;
use crate::focus::FocusExt;
use crate::palette::Pal;
use crate::style::{CONTENT_W, UI_MED};

pub const OVER: usize = 12;
pub const SHOW: usize = 8;
const FADE: f32 = 40.0;

thread_local! {
    static VIEWPORT_W: std::cell::Cell<f32> = const { std::cell::Cell::new(CONTENT_W + 48.0) };
}

pub fn viewport_width() -> f32 {
    VIEWPORT_W.get()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fold {
    pub viewport: f32,
    pub past: bool,
}

pub fn place<'a, S: TimelineHost>(s: &'a S, session: &str) -> impl Fn(&str) -> Fold + 'a {
    let fold_user = s.fold_user_messages();
    let any_open = fold_user && s.expanded().iter().any(|k| k.starts_with("user-expanded:"));
    let viewport = fold_user
        .then(|| rune::memo::layout_with(&format!("scroll-{session}"), |r| r[2].min(crate::style::content_w() + crate::style::sides())))
        .flatten()
        .unwrap_or(crate::style::content_w() + crate::style::sides());
    VIEWPORT_W.set(viewport);
    let top = any_open.then(|| rune::memo::window_layout_with(&format!("scroll-{session}"), |r| r[1])).flatten();
    move |id| {
        let past = top.is_some_and(|top| s.expanded().contains(&key(id)) && rune::memo::window_layout_with(&format!("u-{id}"), move |r| r[1] < top - 0.5).unwrap_or(false));
        Fold { viewport, past }
    }
}

pub fn key(id: &str) -> String {
    format!("user-expanded:{id}")
}

pub fn text_width(viewport: f32, quotes: bool) -> f32 {
    if quotes {
        return 342.0 - 24.0;
    }
    let row = (viewport - crate::style::sides()).clamp(0.0, crate::style::content_w());
    (row * 0.82).min(crate::style::bubble_max()) - 24.0
}

pub fn measure(text: &str, width: f32) -> (f32, f32) {
    rune::text::measure_with(text, &[], crate::style::bubble_font(true), Some(width.max(1.0)), rune::text::RichLayoutOptions::new().wrap_anywhere())
}

pub fn lines(text: &str, width: f32) -> usize {
    let hard = text.trim_end().split('\n').count();
    if hard > OVER || text.len() <= 30 * OVER {
        return hard;
    }
    let (_, h) = measure(text, width);
    hard.max((h / crate::style::bubble_font(true).line_px()).round() as usize)
}

pub fn view<S: TimelineHost>(s: &S, p: &Pal, id: &str, shown: &str, words: El, fold: Fold, quotes: bool) -> Vec<El> {
    if !s.fold_user_messages() || lines(shown, text_width(fold.viewport, quotes)) <= OVER {
        return vec![words];
    }
    let fold_key = key(id);
    let open = s.expanded().contains(&fold_key);
    let closing = !open && crate::disclosure::is_shutting(s, &fold_key);
    let mut clip = col().key("fold").child(words);
    if closing {
        clip = clip.max_h(SHOW as f32 * crate::style::bubble_font(true).line_px()).clip_soft(0.0);
    } else if !open {
        clip = clip.max_h(SHOW as f32 * crate::style::bubble_font(true).line_px()).clip_fade(0.0, 0.0, 0.0, FADE);
    }
    vec![clip, toggle::<S>(p, id, open, fold.past)]
}

fn toggle<S: TimelineHost>(p: &Pal, id: &str, open: bool, past: bool) -> El {
    let (id, label) = (id.to_owned(), if open { opencode_i18n::t!("ui.message.showLess") } else { opencode_i18n::t!("ui.message.readMore") });
    row()
        .key("fold-toggle")
        .role("button")
        .label(label)
        .expanded(open)
        .self_start()
        .h(24.0)
        .mt(2.0)
        .gap(2.0)
        .center_y()
        .radius(4.0)
        .cursor(rune::Cursor::Pointer)
        .focus_default(p)
        .hover_group_focus()
        .hover_motion(rune::Anim::INSTANT, rune::Anim::INSTANT)
        .instant_changes()
        .on_press_tx(move |s: &mut S, tx: &mut Tx| flip(s, &id, past, tx))
        .child(text(label).font(UI_MED).color(p.muted).group_color(p.text))
        .child(icon(&ic::CHEVRON_DOWN, 16.0).color(p.icon_muted).rotate(if open { std::f32::consts::PI } else { 0.0 }).rotate_motion(rune::Anim::INSTANT))
}

pub fn flip<S: TimelineHost>(s: &mut S, id: &str, past: bool, tx: &mut Tx) {
    let k = key(id);
    let row = format!("u-{id}");
    let header = if s.expanded().contains(&k) && past { format!("{row}/fold-toggle") } else { row.clone() };
    let opening = crate::disclosure::press_fold(s, tx, &k, &row, &header, 0.0);
    if opening {
        crate::disclosure::anchor_grow(s, tx, true, &row, &header);
    }
}