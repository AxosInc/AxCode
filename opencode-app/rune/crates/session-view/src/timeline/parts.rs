use opencode_kit::model::{self, InboxItem, Message, Part, Transcript};
use rune::{Color, El, TextStyle, Tx, col, el, row, text};

use crate::TimelineHost;
use crate::focus::FocusExt as _;
use crate::fold::Fold;
use crate::palette::Pal;
use crate::style::INSTANT;
pub use crate::style::{BUBBLE_MAX, markdown_style, markdown_tinted, markdown_with_highlights, readable};

#[derive(Clone, Copy)]
pub struct Place {
    pub above: bool,
    pub below: bool,
    pub top: f32,
    pub fold: Fold,
}

pub fn joins(a: &Message, b: &Message) -> bool {
    match (a, b) {
        (Message::User { text: x, .. }, Message::User { id, text: y }) => {
            !x.trim().is_empty() && !y.trim().is_empty() && !super::attachments::any(id)
        }
        _ => false,
    }
}

pub fn prompts_join(a: &str, b: &InboxItem) -> bool {
    !a.trim().is_empty() && !b.text.trim().is_empty() && b.files.is_empty() && !super::attachments::any(&b.id)
}

pub fn default_user_menu<S: TimelineHost>(s: &S, p: &Pal, id: &str, body: &str) -> Option<El> {
    if body.trim().is_empty() {
        return None;
    }
    let copy_key = format!("copy-u-{id}");
    let copied = body.to_owned();
    let glyph = crate::copied::glyph(s, &copy_key, 14.0, p.icon_muted);
    Some(
        user_menu_button(p, format!("copy-{id}"), opencode_i18n::t!("ui.message.copyMessage"), false)
            .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                tx.copy(copied.clone());
                crate::copied::mark_copied(s, copy_key.clone(), tx);
            })
            .child(glyph),
    )
}

pub fn user_menu_button(p: &Pal, key: String, label: &str, open: bool) -> El {
    let b = row().key(key).role("button").label(label.to_owned()).size(20.0, 20.0).center().radius(4.0).focus_inset(p);
    if open { b.fill(p.pressed) } else { b.hover(p.hover).press(p.pressed).hover_motion(INSTANT, INSTANT) }
}

const PROMPT_META: TextStyle = TextStyle::new(12.0, 440.0).lh(18.0).tracking(0.05);

const MENU_INSET: f32 = 8.0 + (21.0 - 20.0) / 2.0;

pub fn prompt_meta<S: TimelineHost>(s: &S, t: &Transcript, message: Option<usize>) -> Vec<(String, bool)> {
    let model_of = |m: &Message| match m {
        Message::Assistant(a) => a.model.clone().filter(|m| !m.id.is_empty() || !m.provider.is_empty()),
        _ => None,
    };
    let turn = message.and_then(|i| {
        let end = t.messages[i + 1..].iter().position(|m| matches!(m, Message::User { .. } | Message::Note { .. })).map_or(t.messages.len(), |n| i + 1 + n);
        t.messages[i + 1..end].iter().rev().find_map(model_of)
    });
    let before = t.messages[..message.unwrap_or(t.messages.len())].iter().rev().find_map(model_of);
    let Some(m) = turn.or(before).filter(|_| !crate::style::narrow()) else { return Vec::new() };
    let mut items = vec![(s.model_name(&m), false)];
    if !m.variant.is_empty() && m.variant != "default" {
        let mut v = m.variant.chars();
        items.push((v.next().map(|c| c.to_uppercase().chain(v).collect()).unwrap_or_default(), true));
    }
    items
}

#[allow(clippy::too_many_arguments)]
pub fn user_bubble<S: TimelineHost>(s: &S, p: &Pal, session: &str, id: &str, body: &str, place: Place, glow: f32, steer: Option<&str>, quotes: Option<El>, meta: &[(String, bool)]) -> El {
    let Place { above, below, top: over, fold } = place;
    let pending = steer.is_some();
    let menu = s.user_menu(p, session, id, body, pending);
    let open = s.user_menu_open_on(id);
    let (top, end) = (if above { 4.0 } else { 10.0 }, if below { 4.0 } else { 10.0 });
    let fill = if pending { p.layer1 } else { p.layer2 };
    let mut bubble = col()
        .key("bubble")
        .max_w(crate::style::bubble_max())
        .shrink()
        .px(12.0)
        .py(8.0)
        .corners([10.0, top, end, 10.0])
        .fill(fill)
        .hover_group_focus()
        .hover_motion(INSTANT, INSTANT);
    if glow > 0.0 {
        let lift = p.lift;
        bubble = bubble.child(
            el().key("glow").absolute(0.0, 0.0).w_full().h_full().corners([10.0, top, end, 10.0])
                .fill(lift.alpha(0.1))
                .opacity(glow)
                .opacity_motion(INSTANT),
        );
    }
    let ink = if pending { p.muted } else { p.text };
    let (shown, badges, links, paths) = crate::user_parts::bubble_badges(s, p, id, body);
    let highlights = if !pending { s.find_text_highlights(p, &format!("u-{id}")) } else { Vec::new() };
    let units: Vec<_> = if has_rtl(&shown) {
        rune::text::ltr_units(&shown)
            .into_iter()
            .filter(|u| !badges.iter().any(|(r, _)| r.start < u.end && u.start < r.end))
            .collect()
    } else {
        Vec::new()
    };
    let mut words = text(shown.clone()).key(format!("text-{id}")).font(crate::style::bubble_font(p.dark)).color(ink).wrap_anywhere().pills(badges).text_highlights(highlights);
    for r in paths.into_iter().chain(units) {
        words = words.isolate(r, rune::Direction::Ltr);
    }
    if !links.is_empty() {
        for link in links {
            words = words.link(link);
        }
        words = words
            .on_link(|s: &mut S, link: &str, tx: &mut Tx| {
                if tx.button() == rune::PointerButton::Middle {
                    return;
                }
                if let Some(sid) = crate::user_parts::session_of_link(link) {
                    s.open_session(sid, tx);
                }
            })
            .on_link_secondary(|s: &mut S, link: &str, press, tx: &mut Tx| {
                if let Some(sid) = crate::user_parts::session_of_link(link) {
                    s.session_chip_menu(sid, press, tx);
                }
            });
    }
    let words = readable(p, words).dir_by_paragraph();
    let inline = quotes.is_some() && s.inline_quotes();
    let has_body = !body.trim().is_empty();
    let (words, quotes) = if inline && has_body {
        (col().key("body").min_w(0.0).child(words).children(quotes.map(|q| q.mt(8.0))), None)
    } else {
        (words, quotes)
    };
    let words = crate::fold::view(s, p, id, &shown, words, fold, quotes.is_some() && has_body);
    let mut face = match quotes {
        Some(quotes) if inline => bubble.child(quotes),
        Some(cards) if !has_body => cards.key("bubble"),
        Some(cards) => bubble.w(342.0).pb(12.0).children(words).child(cards),
        None => bubble.children(words),
    };
    if let Some(button) = menu {
        let rtl = shown.lines().next().and_then(rune::Direction::of) == Some(rune::Direction::Rtl);
        let (from, to) = if rtl { (fill, fill.alpha(0.0)) } else { (fill.alpha(0.0), fill) };
        let fade = el().key("menu-fade").w(16.0).h(20.0).linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, from), (1.0, to)]);
        let under = el().key("menu-under").size(20.0, 20.0).fill(fill).child(button);
        let corner = if rtl { row().pin(Some(MENU_INSET), Some(MENU_INSET), None, None).child(under).child(fade) } else { row().pin(None, Some(MENU_INSET), Some(MENU_INSET), None).child(fade).child(under) };
        let corner = corner.key("menu").unmirrored().dir(rune::Direction::Ltr).h(20.0).corners([4.0; 4]);
        face = face.child(if open || crate::style::hover_none() { corner.opacity(1.0).opacity_motion(INSTANT) } else { corner.group_opacity(0.0, 1.0) });
    }
    let face = crate::images::menu::on_message::<S>(face, session, id);
    let status = s.user_status(p, id);
    let _ = meta;
    let c = col()
        .w_full()
        .pt(over)
        .child(row().w_full().justify_end().child(row().w_frac(0.82).justify_end().child(face)));
    let _ = (below, steer);
    match status {
        Some(status) => c.child(row().key("actions").w_full().h(20.0).mt(8.0).justify_end().child(status)),
        None => c,
    }
}

pub fn pending_footer_row<S: TimelineHost>(s: &S, p: &Pal) -> El {
    let label = text(opencode_i18n::t!("ui.message.pending")).key("pending").font(PROMPT_META).color(p.faint);
    let label = if s.reduced_motion() {
        label
    } else {
        label
            .live_opacity(s.working_state().fades.binding_pending())
            .transition(
                rune::Transition::asymmetric(rune::Transition::none(), rune::Transition::opacity())
                    .springs(rune::SpringPair::new(rune::Spring::NONE, rune::Spring::new(0.05, 0.0))),
            )
    };
    row().key("pending-footer").w_full().pt(6.0).h(24.0).justify_end().child(label)
}

fn has_rtl(s: &str) -> bool {
    !s.is_ascii()
        && s.chars().any(|c| {
            matches!(
                c as u32,
                0x0590..=0x08FF
                    | 0x200F
                    | 0x202B
                    | 0x202E
                    | 0x2067
                    | 0xFB1D..=0xFDFF
                    | 0xFE70..=0xFEFF
                    | 0x10800..=0x10FFF
                    | 0x1E800..=0x1EFFF
            )
        })
}

pub const REPLY_HOVER: &str = "reply-hover";

pub(super) const META: TextStyle = TextStyle::new(12.0, 440.0).lh(18.0).tracking(0.05);

pub fn footer_text(t: &Transcript, message: usize, part: usize) -> bool {
    let text = |p: &Part| matches!(p, Part::Text { text } if !text.trim().is_empty());
    let last = t.messages.iter().rposition(|m| matches!(m, Message::Assistant(a) if a.parts.iter().any(text)));
    last == Some(message)
        && matches!(&t.messages[message], Message::Assistant(a) if a.parts.iter().rposition(text) == Some(part))
}

pub fn turn_footer_text(t: &Transcript, message: usize, part: usize) -> bool {
    let text = |p: &Part| matches!(p, Part::Text { text } if !text.trim().is_empty());
    let Some(Message::Assistant(a)) = t.messages.get(message) else { return false };
    if a.parts.iter().rposition(text) != Some(part) {
        return false;
    }
    let Some(next) = t.messages[message + 1..].iter().position(|m| matches!(m, Message::User { .. } | Message::Note { .. })) else { return false };
    !t.messages[message + 1..message + 1 + next].iter().any(|m| matches!(m, Message::Assistant(a) if a.parts.iter().any(text)))
}

pub fn reply_hover(t: &Transcript, mi: usize, part: usize, live: bool, footer: bool) -> Option<String> {
    if (!live && turn_footer_text(t, mi, part)) || footer {
        return Some(settled_hover(t.messages[mi].id()));
    }
    None
}

pub fn settled_hover(id: &str) -> String {
    format!("{REPLY_HOVER}-{id}")
}

pub fn latest_copy_message<S: TimelineHost>(s: &S, t: &Transcript) -> Option<usize> {
    let visible = &t.messages[..t.visible_len(s.session_revert(&t.session))];
    let busy = s.run_state(&t.session).is_running();
    let live = if busy {
        visible.iter().rposition(|m| matches!(m, Message::User { .. } | Message::Note { .. })).unwrap_or(0)
    } else {
        visible.len()
    };
    let text = |p: &Part| matches!(p, Part::Text { text } if !text.trim().is_empty());
    visible.get(..live)?.iter().rposition(|m| matches!(m, Message::Assistant(a) if a.parts.iter().any(text)))
}

pub(super) fn reply_meta<S: TimelineHost>(s: &S, t: &Transcript, message: usize) -> Vec<(String, bool)> {
    let mut items = Vec::new();
    let agent = t.messages[..=message].iter().rev().find_map(|m| match m {
        Message::Assistant(a) => a.agent.clone().filter(|a| !a.is_empty()),
        _ => None,
    });
    if let Some(agent) = agent {
        // Matches packages/session-ui/src/message/agent-label.ts: first letter upper-cased.
        let mut chars = agent.chars();
        let label = chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or(agent);
        items.push((label, false));
    }
    let model = t.messages[..=message].iter().rev().find_map(|m| match m {
        Message::Assistant(a) => a.model.clone(),
        _ => None,
    });
    if let Some(m) = model.filter(|m| (!m.id.is_empty() || !m.provider.is_empty()) && !crate::style::narrow()) {
        items.push((s.model_name(&m), false));
        if !m.variant.is_empty() && m.variant != "default" {
            let mut v = m.variant.chars();
            items.push((v.next().map(|c| c.to_uppercase().chain(v).collect()).unwrap_or_default(), true));
        }
    }
    let prompt = t.messages[..message].iter().rposition(|m| matches!(m, Message::User { .. } | Message::Note { .. }));
    let started = prompt.and_then(|i| match &t.messages[i] {
        Message::User { id, .. } => model::user_created(id),
        _ => None,
    });
    let first_step = t.messages[prompt.map_or(0, |i| i + 1)..=message].iter().find_map(|m| match m {
        Message::Assistant(a) if a.created > 0 => Some(a.created),
        _ => None,
    });
    let from = prompt.map_or(0, |i| i + 1);
    let end = t.messages[message..].iter().position(|m| matches!(m, Message::User { .. } | Message::Note { .. })).map_or(t.messages.len(), |n| message + n);
    let done = t.messages[from..end].iter().rev().find_map(|m| match m {
        Message::Assistant(a) => a.completed,
        _ => None,
    });
    if let (Some(done), Some(from)) = (done, started.or(first_step)) {
        let total = ((done - from).max(0) as f64 / 1000.0).round() as i64;
        items.push((
            if total < 60 {
                opencode_i18n::t!("ui.message.duration.seconds", count = opencode_i18n::integer(total))
            } else {
                opencode_i18n::t!("ui.message.duration.minutesSeconds", minutes = opencode_i18n::integer(total / 60), seconds = opencode_i18n::integer(total % 60))
            },
            false,
        ));
    }
    let last = t.messages[message..end].iter().rposition(|m| matches!(m, Message::Assistant(_))).map_or(message, |n| message + n);
    if let Some(tps) = model::turn::tokens_per_second(&t.messages, last) {
        items.push((opencode_i18n::t!("ui.message.tokensPerSecond", value = opencode_i18n::fraction_digits(tps, 1, 1)), false));
    }
    items
}

pub(crate) fn sources_of<S: TimelineHost>(s: &S, t: &Transcript, index: usize) -> Option<crate::sources_chip::Chip> {
    (s.knobs().get(&crate::knobs::SOURCES_ENABLED) > 0.5).then(|| crate::sources_chip::of(t, index)).flatten()
}

pub(crate) fn last_reply_text(message: &Message) -> Option<&str> {
    let Message::Assistant(a) = message else { return None };
    a.parts.iter().rev().find_map(|part| match part {
        Part::Text { text } if !text.trim().is_empty() => Some(text.as_str()),
        _ => None,
    })
}

pub(crate) fn footer_top(last_text: Option<&str>, sources: bool) -> f32 {
    use crate::working::COPY_AT;
    let gap = if sources { 16.0 } else { COPY_AT.1 };
    let Some(t) = last_text else { return gap };
    let code = ends_with_code(t);
    let trim = if code { 0.0 } else { super::rhythm::prose_bottom_trim(t).round() };
    gap.max(if code { COPY_AT.1 + 16.0 } else { 0.0 }) + trim
}

fn ends_with_code(src: &str) -> bool {
    let mut fence: Option<(u8, usize)> = None;
    let mut last_code = false;
    for line in src.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let bytes = trimmed.as_bytes();
        let mark = bytes[0];
        let run = bytes.iter().take_while(|&&b| b == mark).count();
        if let Some((open, len)) = fence {
            if mark == open && run >= len && bytes[run..].iter().all(|b| b.is_ascii_whitespace()) {
                fence = None;
                last_code = true;
            }
            continue;
        }
        if (mark == b'`' || mark == b'~') && run >= 3 && (mark == b'~' || !bytes[run..].contains(&b'`')) {
            fence = Some((mark, run));
            last_code = true;
        } else {
            last_code = false;
        }
    }
    last_code && fence.is_none()
}


pub fn markdown_view<S: TimelineHost>(p: &Pal, src: &str, fade: f32, streaming: bool) -> El {
    markdown_tinted::<S>(p, src, fade, streaming, p.text, crate::style::content_w())
}

#[allow(clippy::too_many_arguments)]
pub fn markdown_view_find<S: TimelineHost>(s: &S, p: &Pal, row_key: &str, src: &str, fade: f32, streaming: bool, message: Option<&str>, prompt: Option<rune::Direction>) -> El {
    let hits = s.find_row_hits(row_key);
    let chips = if hits.is_none() { crate::session_chips::chips(s, src) } else { None };
    let tips = if chips.is_some() { crate::session_chips::tips(s, src) } else { Vec::new() };
    let src = chips.as_deref().unwrap_or(src);
    let links = s.code_links(src, streaming);
    let media = crate::images::markdown::MdMedia { message: message.map(std::rc::Rc::from), scope: Some(std::rc::Rc::from(row_key)), ..crate::images::md_media(s) };
    let render = |body: &str, section_hits, highlights| {
        crate::genui::reply(s, p, row_key, body, fade, streaming, section_hits, &tips, links.clone()).unwrap_or_else(|| {
            crate::style::markdown_styled_wrap::<S, _>(
                p,
                body,
                fade,
                streaming,
                markdown_style(p, p.text, crate::genui::width(s)),
                highlights,
                crate::copied::current(s),
                Some(media.clone()),
                &tips,
                prompt,
                links.clone(),
                crate::style::CodeWrap::of(s, row_key),
            )
        })
    };
    let el = crate::video::reply(s, p, row_key, src, streaming, |range, suffix| {
        let marks = crate::genui::hits_in(hits, &range);
        let active = marks.iter().position(|(_, _, on)| *on);
        let ranges: Vec<_> = marks.iter().map(|(_, m, _)| m.clone()).collect();
        let highlights = marks.iter().map(|(i, m, on)| (m.as_slice(), crate::style::markdown_mark(p, *i, *on))).collect();
        let owned;
        let segment = if suffix.is_empty() {
            &src[range.clone()]
        } else {
            owned = format!("{}{suffix}", &src[range.clone()]);
            owned.as_str()
        };
        let seg_scope = format!("{row_key}-v-{}", range.start);
        if let Some(view) = crate::genui::reply(s, p, &seg_scope, segment, fade, streaming, hits.map(|_| (ranges.as_slice(), active)), &tips, links.clone()) {
            return view;
        }
        crate::style::markdown_styled_wrap::<S, _>(
            p,
            segment,
            fade,
            streaming,
            markdown_style(p, p.text, crate::genui::width(s)),
            highlights,
            crate::copied::current(s),
            Some(media.clone()),
            &tips,
            prompt,
            links.clone(),
            crate::style::CodeWrap::of(s, &seg_scope),
        )
    }).unwrap_or_else(|| render(src, hits, s.find_markdown_highlights(p, row_key)));
    match message {
        Some(id) => crate::images::menu::on_message::<S>(el, "", id),
        None => el,
    }
}

pub fn markdown_colored<S: TimelineHost>(p: &Pal, src: &str, fade: f32, streaming: bool, color: Color, width: f32) -> El {
    markdown_tinted::<S>(p, src, fade, streaming, color, width)
}