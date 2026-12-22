
use opencode_kit::model::{FileComment, NoteComment, PromptComment, Quote};
use rune::{El, Span, Tx, col, el, icon, rich, row, text};

use crate::TimelineHost;
use crate::palette::Pal;
use crate::style::{BUBBLE, readable};

const CLAMP: usize = 3;

const ICON: f32 = 14.0;
const ICON_GAP: f32 = 6.0;

const BAR: f32 = 2.0;
const BAR_GAP: f32 = 8.0;

fn open_key(id: &str, i: usize) -> String {
    format!("quote-open:{id}:{i}")
}

pub fn view<S: TimelineHost>(s: &S, p: &Pal, id: &str, pending: bool) -> Option<El> {
    let comments = opencode_kit::model::user_comments(id);
    if comments.is_empty() {
        return None;
    }
    let width = crate::fold::text_width(crate::fold::viewport_width(), false) - BAR - BAR_GAP;
    let mut out = col().key("quotes").gap(8.0).min_w(0.0);
    for (i, c) in comments.iter().enumerate() {
        let (quoted, comment) = match c {
            PromptComment::Quote(q) => (quote::<S>(s, p, id, i, q, pending, width), q.comment().map(str::to_owned)),
            PromptComment::File(f) => (Some(behind_bar(p, pending, file(p, f), true)), Some(f.comment.clone())),
            PromptComment::Note(n) => (Some(behind_bar(p, pending, note(p, n), true)), Some(n.comment.clone())),
        };
        let comment = comment.filter(|c| !c.trim().is_empty()).map(|c| remark(p, pending, c.trim()));
        out = out.child(col().key(format!("quote-{i}")).gap(4.0).min_w(0.0).children(quoted).children(comment));
    }
    Some(out)
}

fn behind_bar(p: &Pal, pending: bool, inner: El, single: bool) -> El {
    let bar = el().key("bar").w(BAR).self_stretch().fill(if pending { p.border } else { p.q.border_strong });
    let inner = if single { el().key("line").min_w(0.0).shrink().pb(1.0).child(inner) } else { inner };
    row().key("quote").gap(BAR_GAP).min_w(0.0).child(bar).child(inner)
}

fn quote<S: TimelineHost>(s: &S, p: &Pal, id: &str, i: usize, q: &Quote, pending: bool, width: f32) -> Option<El> {
    let quoted = q.text.trim();
    if quoted.is_empty() {
        return None;
    }
    let key = open_key(id, i);
    let shutting = crate::disclosure::is_shutting(s, &key);
    let open = s.expanded().contains(&key);
    let glyph = crate::user_parts::source_glyph(q);
    let lines = laid_out_lines(quoted, width, glyph.is_some());
    let expandable = open || shutting || lines > CLAMP;
    let ink = if pending { p.faint } else { p.muted };
    let mut words = text(quoted.to_owned()).key("text").font(BUBBLE).color(ink).wrap_anywhere();
    if let Some(glyph) = glyph {
        let mut mark = rune::InlineIcon::glyph(glyph).size(ICON).gap(ICON_GAP).color(p.icon_muted);
        if let Some(name) = q.source_label() {
            mark = mark.label(name).help(name);
        }
        words = words.inline_icon(0, mark);
    }
    let mut words = readable(p, words).dir_by_paragraph().shrink().min_w(0.0);
    let shutting = !open && crate::disclosure::is_shutting(s, &key);
    if !open && !shutting {
        words = words.max_lines(CLAMP);
    }
    if !expandable {
        return Some(behind_bar(p, pending, words, lines <= 1));
    }
    let row_key = format!("u-{id}");
    let button = col()
        .key("quote-text")
        .role("button")
        .label(quoted.to_owned())
        .expanded(open)
        .focusable(true)
        .shrink()
        .min_w(0.0)
        .radius(4.0)
        .cursor(rune::Cursor::Pointer)
        .hover_group_focus()
        .hover_motion(rune::Anim::INSTANT, rune::Anim::INSTANT)
        .instant_changes()
        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
            if crate::disclosure::press_fold(s, tx, &key, &row_key, &row_key, 0.0) {
                crate::disclosure::anchor_grow(s, tx, true, &row_key, &row_key);
            }
        })
        .child(words.group_color(p.text));
    Some(behind_bar(p, pending, button, false))
}

thread_local! {
    static LINES: std::cell::RefCell<std::collections::HashMap<(u64, u32), usize>> = std::cell::RefCell::default();
}

fn laid_out_lines(text: &str, width: f32, icon: bool) -> usize {
    use std::hash::{Hash, Hasher};
    let hard = text.split('\n').count();
    if hard > CLAMP {
        return hard;
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    icon.hash(&mut hasher);
    let key = (hasher.finish(), width.to_bits());
    if let Some(lines) = LINES.with_borrow(|kept| kept.get(&key).copied()) {
        return lines;
    }
    let led;
    let text = if icon {
        let space = rune::text::measure("\u{a0}", &[], BUBBLE, None).0.max(1.0);
        led = format!("{}{text}", "\u{a0}".repeat(((ICON + ICON_GAP) / space).ceil() as usize));
        led.as_str()
    } else {
        text
    };
    let (_, height) = crate::fold::measure(text, width);
    let lines = hard.max((height / BUBBLE.line_px()).round() as usize);
    LINES.with_borrow_mut(|kept| {
        if kept.len() >= 1024 {
            kept.clear();
        }
        kept.insert(key, lines);
    });
    lines
}

fn file(p: &Pal, f: &FileComment) -> El {
    let label = format!("{}{}", crate::user_parts::filename_truncated(&f.path, 40), f.lines_label());
    row()
        .key("reference")
        .gap(6.0)
        .center_y()
        .min_w(0.0)
        .child(icon(rune_theme_opencode::file_icons::file(&f.path), 14.0))
        .child(text(label).font(BUBBLE).color(p.muted).dir(rune::Direction::Ltr).truncate())
}

fn note(p: &Pal, n: &NoteComment) -> El {
    let glyph = match n.icon.as_deref() {
        Some("select-element") => &rune_theme_opencode::icons::SELECT_ELEMENT,
        _ => &rune_theme_opencode::icons::GLOBE,
    };
    let title = n.title.as_deref().map(str::trim).filter(|t| !t.is_empty()).unwrap_or(&n.label);
    row()
        .key("reference")
        .gap(6.0)
        .center_y()
        .min_w(0.0)
        .child(icon(glyph, 14.0).color(p.muted))
        .child(text(title.to_owned()).font(BUBBLE).color(p.muted).dir(rune::Direction::Ltr).truncate())
}

fn remark(p: &Pal, pending: bool, comment: &str) -> El {
    let mut spans = Vec::new();
    let mut at = 0;
    for word in comment.split_inclusive(char::is_whitespace) {
        let bare = word.trim_end();
        if let Some(i) = bare.find('@').filter(|&i| bare.len() > i + 1) {
            spans.push(Span::new(at + i, at + bare.len()).color(p.accent));
        }
        at += word.len();
    }
    readable(p, rich(comment.to_owned(), spans).key("comment").font(BUBBLE).color(if pending { p.muted } else { p.text }).wrap_anywhere()).dir_by_paragraph()
}