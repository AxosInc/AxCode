
use std::ops::Range;

use rune::{Color, El, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Markdown, MarkdownStyle};
use rune_theme_opencode::icons as ic;

use crate::TimelineHost;
use crate::focus::FocusExt;
use crate::palette::Pal;

pub use opencode_ui::style::*;

const THOUGHT: TextStyle = TextStyle::new(13.0, 440.0).lh(20.0);

fn thought_font() -> TextStyle {
    if opencode_ui::readability::active() {
        TextStyle::new(13.5, 430.0).lh(21.5).tracking(0.05).features("'cv05' 1")
    } else {
        THOUGHT
    }
}

const THOUGHT_RUN_GAP: f32 = 12.0;

pub struct ThoughtPart<'a> {
    pub body: &'a str,
    pub streaming: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn reasoning<S: TimelineHost>(s: &S, p: &Pal, key: &str, parts: &[ThoughtPart], secs: Option<i64>, thinking: bool, open: bool, fade: f32) -> El {
    reasoning_at(s, p, key, parts, secs, thinking, open, fade, sticky_top())
}

#[allow(clippy::too_many_arguments)]
pub fn reasoning_at<S: TimelineHost>(s: &S, p: &Pal, key: &str, parts: &[ThoughtPart], secs: Option<i64>, thinking: bool, open: bool, fade: f32, sticky: f32) -> El {
    let streaming = thinking;
    let default_open = thinking && s.timeline_detail().expanded(crate::detail::Category::Thinking);
    let closing = crate::disclosure::is_shutting(s, key);
    let has_details = parts.iter().any(|part| !part.body.trim().is_empty());
    let title = if streaming { crate::working::shimmer(s, p, opencode_i18n::t!("ui.sessionTurn.status.thinking"), UI, 0.0) } else { text(opencode_i18n::t!("ui.message.thought")).font(UI).color(p.muted) };
    let latest_heading = streaming
        .then(|| parts.iter().rev().find_map(|part| crate::working::reasoning_heading(part.body)))
        .flatten();

    let heading = (!open).then_some(latest_heading).flatten();
    let duration = (!streaming).then_some(secs).flatten().map(|secs| crate::turns::elapsed(secs * 1000));
    let label = match (streaming, heading.as_deref(), duration.as_deref()) {
        (true, Some(head), _) => format!("{} {head}", opencode_i18n::t!("ui.sessionTurn.status.thinking")),
        (true, None, _) => opencode_i18n::t!("ui.sessionTurn.status.thinking").to_string(),
        (false, _, Some(took)) => format!("{} {took}", opencode_i18n::t!("ui.message.thought")),
        (false, _, None) => opencode_i18n::t!("ui.message.thought").to_string(),
    };
    let subtitle = match (heading.as_deref(), duration) {
        (Some(head), _) => Some(crate::working::heading_row(s, p, key, head)),
        (None, Some(took)) => Some(text(took).key("subtitle").font(UI.features("'tnum' 1")).color(p.muted).shrink().min_w(0.0).truncate_fade()),
        (None, None) => None,
    };
    let trigger = row()
        .key("trigger")
        .label(label)
        .busy(streaming)
        .w_full()
        .min_w(0.0)
        .h(28.0)
        .gap(6.0)
        .center_y()
        .radius(4.0)
        .animate_layout()
        .child(title.key(if streaming { "thinking" } else { "thought" }))
        .children(subtitle);
    let hold = format!("{key}/head");
    let trigger = if has_details {
        let a = el().key("arrow").w(16.0).h(24.0).center().child(arrow(p, open));
        trigger
            .role("button")
            .expanded(open)
            .focus_default(p)
            .hover_group_focus()
            .hover_motion(HOVER_FADE, HOVER_FADE)
            .on_press_tx(crate::disclosure::set::<S>(key.to_owned(), default_open, hold.clone()))
            .child(if open || hover_none() { a } else { a.group_opacity(0.0, 1.0) })
    } else {
        trigger.role("group")
    };
    let mut head = row().key("head").w_full().child(trigger);
    if has_details {
        head = head.fill(p.bg_base);
    }
    if (open || closing) && has_details {
        let soft = rune::Shadow { y: 10.0, blur: 20.0, color: p.bg_base, ..Default::default() };
        head = head.sticky_top(sticky).stuck_shadow(soft);
    }
    let mut c = col().w_full().child(head);
    if (open || closing) && has_details {
        let md = |part: &ThoughtPart| {
            let style = markdown_style(p, p.muted, content_w() - 48.0).body_font(thought_font()).heading_font(1, THOUGHT).heading_font(2, THOUGHT).heading_font(3, THOUGHT).heading_font(4, THOUGHT);
            let reveal = if part.streaming { fade } else { 0.0 };
            markdown_styled::<S, (&[Range<usize>], rune_kit::Highlight)>(p, part.body, reveal, part.streaming, style, Vec::new(), Vec::new(), None, &[], None, None)
        };
        let body = match parts {
            [one] => col().key("thought").w_full().child(md(one)),
            _ => col().key("thought").w_full().gap(THOUGHT_RUN_GAP).children(
                parts.iter().enumerate().filter(|(_, part)| part.streaming || !part.body.trim().is_empty()).map(|(i, part)| col().key(format!("part-{i}")).w_full().child(md(part))),
            ),
        };
        let fade_in = rune::Transition::asymmetric(rune::Transition::opacity(), rune::Transition::none())
            .springs(rune::SpringPair::new(rune::Spring::new(0.12, 0.0), rune::Spring::NONE));
        let section = nested_collapsible(p, NESTED_GAP, body, crate::disclosure::collapse::<S>(key.to_owned(), default_open, hold));
        let section = if closing { section } else { section.transition(fade_in).enter_in_instant() };
        c = c.child(crate::disclosure::body_slot(section, closing));
    }
    c
}

#[derive(Clone, Default)]
pub struct CodeWrap {
    pub default: bool,
    pub scope: std::rc::Rc<str>,
    pub overrides: Option<std::rc::Rc<std::collections::HashMap<String, bool>>>,
}

impl CodeWrap {
    pub fn of<S: TimelineHost>(s: &S, scope: &str) -> Self {
        let overrides = s
            .code_wrap_overrides()
            .map(|m| m.iter().filter(|(k, _)| k.strip_prefix(scope).is_some_and(|rest| rest.starts_with(':'))).map(|(k, &on)| (k.clone(), on)).collect::<std::collections::HashMap<_, _>>())
            .filter(|m| !m.is_empty())
            .map(std::rc::Rc::new);
        Self { default: s.wrap_code_blocks(), scope: std::rc::Rc::from(scope), overrides }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn markdown_styled<S: TimelineHost, H: rune_kit::markdown::HighlightItem>(
    p: &Pal,
    src: &str,
    fade: f32,
    streaming: bool,
    style: MarkdownStyle,
    highlights: Vec<H>,
    copied: Vec<String>,
    media: Option<crate::images::markdown::MdMedia>,
    chips: &[(String, String)],
    tentative: Option<rune::Direction>,
    code_links: Option<std::rc::Rc<std::collections::HashSet<String>>>,
) -> El {
    markdown_styled_wrap::<S, H>(p, src, fade, streaming, style, highlights, copied, media, chips, tentative, code_links, CodeWrap::default())
}

#[allow(clippy::too_many_arguments)]
pub fn markdown_styled_wrap<S: TimelineHost, H: rune_kit::markdown::HighlightItem>(
    p: &Pal,
    src: &str,
    fade: f32,
    streaming: bool,
    style: MarkdownStyle,
    highlights: Vec<H>,
    copied: Vec<String>,
    media: Option<crate::images::markdown::MdMedia>,
    chips: &[(String, String)],
    tentative: Option<rune::Direction>,
    code_links: Option<std::rc::Rc<std::collections::HashSet<String>>>,
    code_wrap: CodeWrap,
) -> El {
    use crate::user_parts::{session_of_link, session_of_raw_link};
    let style = style.math_scale(crate::scroller::device_scale());
    let full = std::rc::Rc::new(style.clone());
    let pal = *p;
    let rewritten = S::rewrite_markdown(src);
    let md_src = rewritten.as_deref().unwrap_or(src);
    let has_session_refs = !chips.is_empty() || md_src.contains("session-raw:");
    let tips = chips.to_vec();
    let code_click = code_links.clone();
    let code_help = code_links.clone();
    let code_menu = code_links.clone();
    let wrap_default = code_wrap.default;
    let wrap_scope = code_wrap.scope.clone();
    let mut md = Markdown::new(md_src)
        .style(style)
        .highlights(highlights)
        .reveal(fade)
        .streaming(streaming)
        .selectable(true)
        .scroll_wide(true)
        .wrap_anywhere(true)
        .wrap_code(wrap_default)
        .diagram_frame(move |card, d| crate::diagram::frame::<S>(&pal, card, d, &full))
        .diagram_frame_key((pal.theme, pal.generation, pal.dark, pal.forced, pal.readable, opencode_ui::readability::stamp(), opencode_i18n::locale().id(), crate::diagram::shown_id()))
        .code_frame_key((
            pal.theme,
            pal.generation,
            pal.dark,
            pal.forced,
            pal.readable,
            opencode_ui::readability::stamp(),
            opencode_i18n::locale().id(),
            &copied,
            wrap_default,
            &wrap_scope,
            crate::scroller::device_scale().to_bits(),
        ))
        .code_frame(move |card, c| code_card::<S>(&pal, card, c, &copied, wrap_default, &wrap_scope))
        .on_link_tx(move |s: &mut S, url: &str, tx: &mut Tx| match session_of_link(url) {
            Some(_) if tx.button() == rune::PointerButton::Middle => {}
            Some(id) => s.open_session(id, tx),
            None if session_of_raw_link(url).is_some() => {}
            None if url
                .strip_prefix(CODE_LINK)
                .is_some_and(|code| !code_click.as_ref().is_some_and(|f| f.contains(code))) => {}
            None => s.open_link(url, tx),
        })
        .link_help(move |url| {
            let genuine_code = url
                .strip_prefix(CODE_LINK)
                .is_some_and(|code| code_help.as_ref().is_some_and(|f| f.contains(code)));
            match genuine_code || session_of_raw_link(url).is_some() {
                true => None,
                false => tips.iter().find(|(l, _)| l == url).map(|(_, t)| t.clone()).or_else(|| S::reply_link_help(url)),
            }
        });
    if let Some(overrides) = code_wrap.overrides {
        let scope = code_wrap.scope;
        let mut scoped: Vec<(&str, bool)> = overrides
            .iter()
            .filter_map(|(k, &v)| k.strip_prefix(&*scope).filter(|r| r.starts_with(':')).map(|r| (r, v)))
            .collect();
        scoped.sort_unstable_by_key(|(k, _)| *k);
        md = md
            .code_wrap_key((wrap_default, &scoped))
            .code_wrap(move |index, _| overrides.get(&format!("{scope}:{index}")).copied().unwrap_or(wrap_default));
    }
    if has_session_refs {
        md = md.link_style(move |url| crate::session_chips::look(&pal, url));
    }
    let message = media.as_ref().and_then(|m| m.message.clone());
    md = md.on_link_secondary(move |s: &mut S, url: &str, press, tx: &mut Tx| {
        if let Some(id) = session_of_link(url).or_else(|| session_of_raw_link(url)) {
            s.session_chip_menu(id, press, tx);
        } else if url
            .strip_prefix(CODE_LINK)
            .is_some_and(|code| !code_menu.as_ref().is_some_and(|f| f.contains(code)))
        {
            if let Some(mid) = &message {
                let at = crate::images::menu::MenuAt {
                    session: s.active_session_id().map(str::to_owned),
                    message: Some(mid.to_string()),
                    image: None,
                };
                s.context_menu(at, press, tx);
            }
        } else if !s.reply_link_menu(url, press, tx) && let Some(mid) = &message {
            let at = crate::images::menu::MenuAt {
                session: s.active_session_id().map(str::to_owned), message: Some(mid.to_string()), image: None,
            };
            s.context_menu(at, press, tx);
        }
    });
    if let Some(found) = code_links {
        md = md.code_link(p.v2.text_code_path, move |code| found.contains(code).then(|| format!("{CODE_LINK}{code}")));
    }
    let md = match tentative {
        Some(d) => md.dir_tentative(d),
        None => md,
    };
    match media {
        Some(m) => crate::images::markdown_pictures::<S>(p, md, m),
        None => md,
    }.build(crate::palette::kit(p)).selection_group(false)
}

fn code_card<S: TimelineHost>(p: &Pal, card: El, c: &rune_kit::CodeFrame<'_>, copied: &[String], wrap_default: bool, scope: &str) -> El {
    let key = copy_key("code-copy", &(c.index, c.source));
    let copy = copy_button::<S>(p, c.source, key, opencode_i18n::t!("ui.message.copy"), copied);
    let actions = if c.open { Vec::new() } else { S::code_block_actions(p, c.language, c.source) };
    let wrap = (!c.open && c.overflows_at(crate::scroller::device_scale()))
        .then(|| wrap_button::<S>(p, format!("{scope}:{}", c.index), c.wrapped, wrap_default));
    let backdrop = el()
        .key("code-actions-bg")
        .pin(Some(-24.0), Some(-3.0), Some(-3.0), Some(-8.0))
        .clip_fade_linear(24.0, 0.0, 0.0, 8.0)
        .inert()
        .child(el().w_full().h_full().radius(5.0).fill(p.code_bg));
    let buttons = row()
        .key("code-actions")
        .gap(2.0)
        .pin(None, Some(4.0), Some(4.0), None)
        .child(backdrop)
        .children(actions)
        .children(wrap)
        .child(copy);
    let idle = if hover_none() { 1.0 } else { 0.0 };
    col()
        .w_full()
        .hover_group_focus()
        .hover_motion(HOVER_FADE, HOVER_FADE)
        .child(card)
        .child(buttons.group_opacity(idle, 1.0))
}

fn wrap_button<S: TimelineHost>(p: &Pal, key: String, wrapped: bool, wrap_default: bool) -> El {
    let label = if wrapped { opencode_i18n::t!("ui.message.unwrapLines") } else { opencode_i18n::t!("ui.message.wrapLines") };
    row()
        .key("wrap")
        .role("button")
        .label(label)
        .help(label)
        .help_above()
        .size(24.0, 24.0)
        .center()
        .radius(6.0)
        .focus_default(p)
        .hover(p.hover)
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .on_press_tx(move |s: &mut S, _tx: &mut Tx| {
            let next = !wrapped;
            s.set_code_wrap_override(key.clone(), (next != wrap_default).then_some(next));
        })
        .child(icon(&ic::TEXT_WRAP, 16.0).color(p.icon_muted))
}

fn copy_key(prefix: &str, what: &impl std::hash::Hash) -> String {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    what.hash(&mut h);
    format!("{prefix}-{:016x}", h.finish())
}

fn copy_button<S: TimelineHost>(p: &Pal, text: &str, key: String, label: &'static str, copied: &[String]) -> El {
    let done = copied.contains(&key);
    let label = if done { opencode_i18n::t!("ui.message.copied") } else { label };
    let text = text.to_owned();
    row()
        .key("copy")
        .role("button")
        .label(label)
        .help(label)
        .help_above()
        .help_open(done)
        .size(24.0, 24.0)
        .center()
        .radius(6.0)
        .focus_default(p)
        .hover(p.hover)
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
            tx.copy(text.clone());
            crate::copied::mark_copied(s, key.clone(), tx);
        })
        .child(icon(if done { &ic::CHECK } else { &ic::OUTLINE_COPY }, 16.0).color(p.icon_muted))
}

pub fn markdown_tinted<S: TimelineHost>(p: &Pal, src: &str, fade: f32, streaming: bool, color: Color, width: f32) -> El {
    markdown_with_highlights::<S>(p, src, fade, streaming, color, width, Vec::new(), Vec::new(), None, &[], None, None)
}

#[allow(clippy::too_many_arguments)]
pub fn markdown_with_highlights<S: TimelineHost>(
    p: &Pal,
    src: &str,
    fade: f32,
    streaming: bool,
    color: Color,
    width: f32,
    highlights: Vec<(&[Range<usize>], rune_kit::Highlight)>,
    copied: Vec<String>,
    media: Option<crate::images::markdown::MdMedia>,
    chips: &[(String, String)],
    tentative: Option<rune::Direction>,
    code_links: Option<std::rc::Rc<std::collections::HashSet<String>>>,
) -> El {
    markdown_styled::<S, _>(p, src, fade, streaming, markdown_style(p, color, width), highlights, copied, media, chips, tentative, code_links)
}

pub fn interrupted_label(p: &Pal) -> El {
    use crate::working::{COPY, COPY_AT, H, LANE_PAD};
    use rune::{Spring, SpringPair, Transition};
    let rise = LANE_PAD + H / 2.0 - (COPY_AT.1 + COPY / 2.0);
    let arrive = Transition::offset(0.0, rise).combined(Transition::opacity());
    row()
        .key("interrupted")
        .h(COPY)
        .center_y()
        .transition(Transition::asymmetric(arrive, Transition::opacity()).springs(SpringPair::new(Spring::new(0.24, 0.0), Spring::new(0.12, 0.0))))
        .child(text(opencode_i18n::t!("ui.message.interrupted")).font(TextStyle::new(12.0, 440.0).lh(18.0).tracking(0.05)).color(p.faint))
}