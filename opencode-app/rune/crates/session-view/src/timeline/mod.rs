
use opencode_kit::model::{self, InboxItem, Message, Part, Transcript};
use rune::{El, GrowthSpec, ScrollSpec, col, el, row, text};

use crate::TimelineHost;
use crate::compaction::Run;
use crate::fold::Fold;
use crate::palette::Pal;
use crate::style::UI;
use crate::turns::{self, Block, Entry, Step};

pub mod attachments;
mod delivery;
mod dividers;
mod group_hash;
pub mod parts;
mod projection;
pub mod rhythm;
mod span;
pub mod tail;
mod wrap;

pub use dividers::divider_runs;
pub use parts::*;
pub use tail::*;
pub use projection::{Projection, poll as projection_poll, rows, wanted as projection_wanted};

#[derive(Clone, PartialEq)]
pub struct RowSpec {
    pub key: String,
    pub content: RowContent,
    pub streaming: bool,
    pub under: f32,
    pub divider: Option<crate::compaction::Beside>,
}

#[derive(Clone, PartialEq)]
pub enum RowContent {
    User { message: usize, above: bool, below: bool, top: f32, fold: Fold },
    Pending { id: String, pending_key: String, above: bool, below: bool, top: f32, fold: Fold },
    PendingFooter,
    Notice { message: usize, alongside: Option<usize>, from: Option<usize>, run: Run, pt: f32 },
    PendingNotice(String, bool, f32),
    Error { message: usize, pt: f32 },
    Compaction { message: usize, piece: crate::compaction::Piece, run: Run },
    CompactionQueued(Run),
    TurnDivider(Run),
    TurnText { message: usize, part: usize, live: bool, pt: f32 },
    Turn { start: usize, end: usize, block: usize, live: bool, shimmers: bool, pt: f32, edges: rhythm::Edges, loc: Option<turns::Loc>, fold: String },
    TurnTail { run: String, reply: Option<usize>, anchor: usize, busy: bool, tail: f32 },
    TurnFooter { reply: Option<usize>, anchor: usize, interrupted: bool, sources: bool },
    UserImages { id: String, pt: f32 },
    ToolImages { start: usize, end: usize, tools: Vec<String> },
    TurnDiff { idle: usize, from: String, files: Vec<String>, pt: f32 },
}

impl RowSpec {
    pub(crate) fn room_under<S: TimelineHost>(&self, s: &S) -> f32 {
        self.under + self.divider.map_or(0.0, |beside| crate::compaction::side(s, beside))
    }

    #[allow(clippy::too_many_arguments)]
    fn text_row<S: TimelineHost>(&self, s: &S, p: &Pal, t: &Transcript, mi: usize, part: usize, body: &str, fade: f32, live: bool, pt: f32, footer: bool) -> El {
        let message = t.messages[mi].id();
        let prompt = prompt_dir(t, mi);
        let body = s.line_hold().paced(&t.session, message, part).filter(|&n| body.is_char_boundary(n)).map_or(body, |n| &body[..n]);
        let trim_bottom = rhythm::prose_bottom_trim(body);
        let md_el = markdown_view_find(s, p, &self.key, body, fade, live, Some(message), prompt);
        let md_el = if trim_bottom > 0.0 { md_el.mb(-trim_bottom) } else { md_el };
        let words = col().w_full().pt(pt).child(md_el);
        let row = self.wrap(s, words);
        match reply_hover(t, mi, part, live, footer) {
            Some(group) => row.hover_group_shared(group).hover_motion(crate::style::INSTANT, crate::style::INSTANT),
            None => row,
        }
    }

    pub fn build<S: TimelineHost>(&self, s: &S, p: &Pal, t: &Transcript, fade: f32, latest_copy: Option<usize>) -> El {
        let eager = EAGER_ROWS.get();
        let find_ver = s.find_row_version(&self.key);
        let k = s.knobs();
        if !eager {
            match &self.content {
                RowContent::TurnText { message, part, live, pt } => {
                    if let Message::Assistant(a) = &t.messages[*message]
                        && let Some(Part::Text { text: body }) = a.parts.get(*part)
                    {
                        let dw = if body.contains("mermaid") { crate::genui::width(s).to_bits() } else { 0 };
                        let line = (crate::experiments::version_key(k), s.line_hold().paced(&t.session, &a.id, *part));
                        let has_fence = body.contains("```") || body.contains("~~~");
                        let copied = has_fence.then(|| crate::copied::current(s));
                        let wrap = has_fence.then(|| {
                            let default = s.wrap_code_blocks();
                            let overrides = s
                                .code_wrap_overrides()
                                .filter(|m| !m.is_empty())
                                .map(|m| {
                                    let mut v: Vec<(String, bool)> = m
                                        .iter()
                                        .filter(|(k, _)| k.strip_prefix(self.key.as_str()).is_some_and(|rest| rest.starts_with(':') || rest.starts_with("-md-") || rest.starts_with("-v-")))
                                        .map(|(k, &on)| (k.clone(), on))
                                        .collect();
                                    v.sort();
                                    v
                                })
                                .unwrap_or_default();
                            (default, overrides)
                        });
                        let has_math = rune_kit::math::may_have_math(body);
                        if has_math && let Some(m) = s.math_client() {
                            m.hold();
                        }
                        let math_gen = has_math.then(|| rune_kit::math::version(&self.key));
                        let footer = footer_text(t, *message, *part);
                        let favicons = footer && k.get(&crate::knobs::SOURCES_ENABLED) > 0.5 && k.get(&crate::knobs::SOURCES_ICONS) > 0.5;
                        let pictures = (body.contains("![") || body.contains("://") || favicons).then(|| {
                            let m = s.media_store();
                            let directory = s.active_session_id().and_then(|id| s.session_directory(id));
                            (m.markdown.version(), m.viewing.as_ref().map(|v| v.id.clone()), directory, favicons)
                        });
                        let own = reply_hover(t, *message, *part, *live, footer);
                        let chips = body.contains("ses_").then(|| crate::session_chips::version(s, body));
                        let code = (!*live && body.contains('`')).then(|| s.code_links_version());
                        let videos = (!*live && opencode_kit::path::mentions_video(body)).then(|| (s.media_store().videos.version(), s.active_session_id().and_then(|id| s.session_directory(id))));
                        let scale_bits = crate::scroller::device_scale().to_bits();
                        let look = (p.theme, p.generation, p.dark, p.readable, opencode_ui::readability::stamp(), opencode_i18n::locale().id(), crate::style::hover_none());
                        let ver = (&t.session, body.as_str(), *live, [pt.to_bits(), self.room_under(s).to_bits()], fade.to_bits(), look, self.streaming, find_ver, dw, s.diagrams().hidden_in(body), line, (copied, wrap, math_gen, pictures, footer, crate::style::content_w().to_bits(), scale_bits, chips, own, (code, videos)));
                        return rune::memo(self.key.clone(), ver, || {
                            ROW_BUILDS.set(ROW_BUILDS.get() + 1);
                            if has_math {
                                return rune_kit::math::collect(&self.key, || self.text_row(s, p, t, *message, *part, body, fade, *live, *pt, footer));
                            }
                            self.text_row(s, p, t, *message, *part, body, fade, *live, *pt, footer)
                        });
                    }
                }
                RowContent::Turn { start, end, block, live, shimmers, pt, .. } if !*shimmers && (self.key.starts_with("c-") || self.key.strip_prefix("th-").is_some_and(|r| !s.expanded().contains(&format!("r-{r}")))) => {
                    let disclosure = self.disclosure();
                    let open = s.expanded().contains(&disclosure);
                    let shutting = !open && crate::disclosure::is_shutting(s, &disclosure);
                    let fold = crate::disclosure::fold(k).duration.to_bits();
                    let feather = k.get(&crate::disclosure::FOLD_FEATHER).to_bits();
                    let detail = s.timeline_detail();
                    let script_diffs = s.full_codemode(&t.session);
                    let flatten_cm = s.flatten_code_mode();
                    let flat_exec = script_diffs && !flatten_cm;
                    let thoughts = s.expanded().stamp("r-");
                    let tools_exp = (open || shutting)
                        .then(|| (s.expanded().stamp("tool:"), s.expanded().stamp(&format!("{}:events:", self.key))));
                    let look = (p.theme, p.generation, p.dark, p.readable, opencode_ui::readability::stamp(), opencode_i18n::locale().id(), crate::style::hover_none());
                    let ver = (
                        &t.session,
                        group_hash::of(s, t, *start..*end, &detail, script_diffs, flatten_cm),
                        (open || shutting).then_some((*start, *end)),
                        *block,
                        *live,
                        [pt.to_bits(), self.room_under(s).to_bits(), fade.to_bits()],
                        look,
                        (self.streaming, open, shutting),
                        (fold, feather, crate::style::content_w().to_bits(), crate::scroller::device_scale().to_bits(), detail, (script_diffs, flatten_cm), s.shell_output_version(), crate::style::sticky_top().to_bits(), s.reduced_motion(), thoughts, tools_exp, s.smooth_timeline()),
                    );
                    return rune::memo(self.key.clone(), ver, || {
                        ROW_BUILDS.set(ROW_BUILDS.get() + 1);
                        let blocks = turns::fold_with_flags(&entries(&t.messages[*start..*end], &detail), *live, &detail, script_diffs, flatten_cm);
                        self.wrap(s, turns::block_row(s, p, &t.session, &blocks, *block, *start..*end, *live, fade, *pt, flat_exec))
                    });
                }
                RowContent::User { message, above, below, top, fold } => {
                    if let Message::User { id, text, .. } = &t.messages[*message]
                        && s.user_glow_at(id).is_none()
                        && !s.user_menu_open_on(id)
                        && model::user_comments(id).is_empty()
                        && opencode_kit::mention::user_mentions(id).is_empty()
                        && !text.contains("ses_")
                    {
                        let prompt = crate::fold::key(id);
                        let open = s.expanded().contains(&prompt);
                        let shutting = crate::disclosure::is_shutting(s, &prompt);
                        let quotes = s.expanded().stamp(&format!("quote-open:{id}:"));
                        let meta = prompt_meta(s, t, Some(*message));
                        let (turn, more) = if s.assistive() { (turn_of(t, *message), s.more_above(&t.session)) } else { ((0, 0), false) };
                        let look = (p.theme, p.generation, p.dark, p.readable, opencode_ui::readability::stamp(), opencode_i18n::locale().id(), crate::style::hover_none());
                        let ver = (&t.session, id.as_str(), text.as_str(), [*above, *below, fold.past, s.fold_user_messages(), open, shutting, self.streaming, s.smooth_timeline()], quotes, (look, fold.viewport.to_bits(), [top.to_bits(), self.room_under(s).to_bits()], crate::scroller::device_scale().to_bits()), find_ver, s.user_status_version(id), &meta, (crate::style::content_w().to_bits(), turn, more, s.assistive()));
                        return rune::memo(self.key.clone(), ver, || {
                            ROW_BUILDS.set(ROW_BUILDS.get() + 1);
                            let run = Place { above: *above, below: *below, top: *top, fold: *fold };
                            self.wrap_turn(s, turn, more, text, user_bubble(s, p, &t.session, id, text, run, 0.0, None, None, &meta))
                        });
                    }
                }
                RowContent::TurnFooter { reply, anchor, interrupted, sources } => {
                    let keep_copy = reply.is_some() && latest_copy == *reply;
                    let meta = reply.map(|i| parts::reply_meta(s, t, i));
                    let favicons = (*sources && k.get(&crate::knobs::SOURCES_ICONS) > 0.5).then(|| s.media_store().markdown.version());
                    let look = (p.theme, p.generation, p.dark, p.readable, opencode_ui::readability::stamp(), opencode_i18n::locale().id(), crate::style::hover_none());
                    let ids = (t.messages[*anchor].id(), reply.map(|i| t.messages[i].id()));
                    let ver = (&t.session, ids, [*interrupted, *sources, keep_copy], crate::copied::current(s), meta, look, (favicons, self.room_under(s).to_bits(), crate::scroller::device_scale().to_bits(), find_ver, s.message_footer_version()));
                    return rune::memo(self.key.clone(), ver, || {
                        ROW_BUILDS.set(ROW_BUILDS.get() + 1);
                        self.wrap(s, settled_tail(s, p, t, *reply, *anchor, *interrupted, *sources, keep_copy))
                    });
                }
                _ => {}
            }
        }
        ROW_BUILDS.set(ROW_BUILDS.get() + 1);
        let el = match &self.content {
            RowContent::User { message, above, below, top, fold } => match &t.messages[*message] {
                Message::User { id, text, .. } => {
                    let glow = s.user_glow_at(id).map_or(0.0, |at| crate::knobs::glow(k, s.clock() - at));
                    let run = Place { above: *above, below: *below, top: *top, fold: *fold };
                    let bubble = user_bubble(s, p, &t.session, id, text, run, glow, None, crate::user_parts::quotes_on_message(s, p, id, text, false), &prompt_meta(s, t, Some(*message)));
                    if !s.assistive() {
                        return self.wrap(s, bubble);
                    }
                    return self.wrap_turn(s, turn_of(t, *message), s.more_above(&t.session), text, bubble);
                }
                _ => unreachable!(),
            },
            RowContent::Pending { id, pending_key, above, below, top, fold } => {
                let item = s.inbox_for(&t.session).and_then(|i| i.items.iter().find(|i| &i.id == id));
                match item {
                    Some(item) => {
                        let cards = crate::user_parts::quotes_on_message(s, p, id, &item.text, true);
                        let label = if cards.is_some() { item.text.clone() } else { s.pending_steer_label(item) };
                        let run = Place { above: *above, below: *below, top: *top, fold: *fold };
                        user_bubble(s, p, &t.session, id, &label, run, 0.0, Some(pending_key), cards, &prompt_meta(s, t, None))
                    }
                    None => col(),
                }
            }
            RowContent::Notice { message, alongside, from, run, pt } => match &t.messages[*message] {
                Message::Notice(n) => {
                    let along_n = alongside.and_then(|j| match &t.messages[j] {
                        Message::Notice(x) => Some(x),
                        _ => None,
                    });
                    let from_n = from.and_then(|j| match &t.messages[j] {
                        Message::Notice(x) => Some(x),
                        _ => None,
                    });
                    col().w_full().pt(*pt).child(crate::turn_errors::notice_with(s, p, n, along_n, from_n, *run))
                }
                _ => unreachable!(),
            },
            RowContent::PendingNotice(id, _, pt) => match s.inbox_for(&t.session).and_then(|i| i.waiting_notices().find(|n| &n.id == id)) {
                Some(n) => col().w_full().pt(*pt).child(crate::turn_errors::notice(s, p, n, Run::default())),
                None => col(),
            },
            RowContent::Error { message, pt } => match &t.messages[*message] {
                Message::Assistant(a) => crate::turn_errors::error(s, p, a).pt(*pt),
                _ => unreachable!(),
            },
            RowContent::Compaction { message, piece, run } => match &t.messages[*message] {
                Message::Compaction(c) => crate::compaction::view(s, p, c, *piece, *run),
                _ => unreachable!(),
            },
            RowContent::PendingFooter => parts::pending_footer_row(s, p),
            RowContent::CompactionQueued(run) => crate::compaction::queued(s, p, *run),
            RowContent::TurnDivider(run) => crate::compaction::divider_of(s, p, text(opencode_i18n::t!("ui.message.interrupted")).key("label").font(UI).color(p.faint), *run),
            RowContent::TurnDiff { idle, from, files, pt } => crate::turn_diff::view(s, p, &t.session, t.messages[*idle].id(), from, files, *pt),
            RowContent::TurnTail { run, reply, anchor, busy, tail } => turn_tail(s, p, t, run, *reply, *anchor, *busy, *tail),
            RowContent::TurnFooter { reply, anchor, interrupted, sources } => settled_tail(s, p, t, *reply, *anchor, *interrupted, *sources, reply.is_some() && latest_copy == *reply),
            RowContent::UserImages { id, pt } => attachments::view(s, p, id).map_or_else(col, |a| col().w_full().child(a)).pt(*pt),
            RowContent::ToolImages { start, end, tools } => attachments::tool_images(s, p, &t.messages[*start..*end], tools),
            RowContent::TurnText { message, part, live, pt } => match &t.messages[*message] {
                Message::Assistant(a) => match &a.parts[*part] {
                    Part::Text { text: body } => return self.text_row(s, p, t, *message, *part, body, fade, *live, *pt, footer_text(t, *message, *part)),
                    _ => unreachable!(),
                },
                _ => unreachable!(),
            },
            RowContent::Turn { start, end, block, live, pt, loc, .. } => {
                let detail = s.timeline_detail();
                let script_diffs = s.full_codemode(&t.session);
                let flatten_cm = s.flatten_code_mode();
                let flat_exec = script_diffs && !flatten_cm;
                if self.key.starts_with("a-")
                    && let Some(at) = loc
                    && let Some(step) = at.step(&t.messages[*start..*end], script_diffs)
                {
                    return self.wrap(s, turns::subagent_row(s, p, &t.session, &step).pt(*pt));
                }
                let blocks = turns::fold_with_flags(&entries(&t.messages[*start..*end], &detail), *live, &detail, script_diffs, flatten_cm);
                match blocks.get(*block) {
                    Some(Block::Text { body, live, msg, part, .. }) => {
                        let mi = start + msg;
                        return self.text_row(s, p, t, mi, *part, body, fade, *live, *pt, footer_text(t, mi, *part));
                    }
                    _ => turns::block_row(s, p, &t.session, &blocks, *block, *start..*end, *live, fade, *pt, flat_exec),
                }
            }
        };
        self.wrap(s, el)
    }
}

pub fn entries<'a>(messages: &'a [Message], detail: &crate::detail::Detail) -> Vec<Entry<'a>> {
    messages.iter().map(|m| match m {
        Message::Assistant(a) => Entry::Step(a),
        Message::Note { step, .. } => Entry::Step(step),
        Message::Notice(n) if n.kind == model::NoticeKind::Idle => Entry::Idle,
        Message::Notice(n) if crate::detail::notice_folds(n, detail) => Entry::Notice(n),
        _ => Entry::Skip,
    }).collect()
}

const TURN_WORDS: usize = 80;

pub fn turn_words((turn, turns): (usize, usize), more: bool, text: &str) -> String {
    let first: String = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(TURN_WORDS).collect();
    if more {
        return opencode_i18n::t!("rune.a11y.turnFromEnd", back = turns + 1 - turn, text = first);
    }
    opencode_i18n::t!("rune.a11y.turn", turn = turn, turns = turns, text = first)
}

pub fn turn_of(t: &Transcript, message: usize) -> (usize, usize) {
    type TurnsKey = (String, usize, Option<String>);
    type TurnsCache = (Option<TurnsKey>, Vec<usize>);
    thread_local! {
        static TURNS: std::cell::RefCell<TurnsCache> = const { std::cell::RefCell::new((None, Vec::new())) };
    }
    let last = t.messages.last().map(|m| m.id());
    TURNS.with(|c| {
        let mut c = c.borrow_mut();
        let same = c.0.as_ref().is_some_and(|(s, n, l)| *s == t.session && *n == t.messages.len() && l.as_deref() == last);
        if !same {
            c.1 = t.messages.iter().enumerate().filter(|(_, m)| matches!(m, Message::User { .. })).map(|(i, _)| i).collect();
            c.0 = Some((t.session.clone(), t.messages.len(), last.map(str::to_owned)));
        }
        (c.1.partition_point(|&i| i < message) + 1, c.1.len())
    })
}

thread_local! {
    pub static ROW_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub static EAGER_ROWS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn timeline_reset_row_builds() {
    ROW_BUILDS.set(0);
}

pub fn timeline_row_builds() -> usize {
    ROW_BUILDS.get()
}

const TAIL: f32 = 92.0;

pub fn timeline<S: TimelineHost>(s: &S, p: &Pal, id: &str, t: Option<&Transcript>, lane: f32, header: Option<El>) -> El {
    let t = t.filter(|_| !s.ends().due(id));
    let sticky = if header.is_some() { crate::style::HEADER_H } else { 0.0 };
    crate::style::set_sticky_top(sticky);
    let e = crate::experiments::stream_edge(s.knobs());
    let specs = t.map(|t| rows(s, t)).unwrap_or_default();
    let working_foot = crate::working::LANE - crate::working::LANE_TEXT_TOP - crate::working::LINE;
    let fade_floor = (crate::jump::fade(s, lane) - working_foot).max(crate::jump::fade(s, 0.0));
    let mut stack = col()
        .key("timeline")
        .w_full()
        .center()
        .px(crate::style::sides() / 2.0)
        .pt(crate::style::timeline_top())
        .pb(((if crate::style::hover_none() { 104.0 } else { TAIL }) - crate::working::LANE).max(fade_floor))
        .selection_group(true)
        .tab_index(-1).no_focus_ring()
        .on_selection_change(S::on_timeline_selection_change)
        .hold_landing_width()
        .whole_rows()
        .growth(GrowthSpec { spring: crate::knobs::growth(s.knobs()), edge: e });
    let eager = EAGER_ROWS.get();
    let marks = s.ends().recall.marks(id);
    if t.is_some() {
        let (marks, keys) = (marks.clone(), specs.clone());
        stack = stack.on_visible_rows(move |_: &mut S, shown| {
            marks.shown((shown.start.min(keys.len())..shown.end.min(keys.len())).filter_map(|i| keys.get(i).map(|r| r.key.as_str())));
            false
        });
    }
    let latest_copy = t.and_then(|t| parts::latest_copy_message(s, t));
    if eager && let Some(t) = t {
        stack = stack.virtualize(80.0)
            .children((0..specs.len()).filter_map(|i| specs.get(i)).map(|r| marks.row(&r.key, r.build(s, p, t, e.word_fade, latest_copy).key(r.key.clone()))));
    } else if t.is_some() {
        let keys = specs.clone();
        let id = id.to_owned();
        let p = *p;
        let n = specs.len();
        let marks = marks.clone();
        let version = specs.generation;
        stack = stack.virtual_rows(
            n,
            80.0,
            move |_: &S, i| keys.get(i).map_or_else(|| "".into(), |r| r.key.clone().into()),
            move |s: &S, i| {
                crate::style::set_sticky_top(sticky);
                let Some(r) = specs.get(i) else { return col() };
                let row_el = s.with_transcript(&id, |t| r.build(s, &p, t, e.word_fade, latest_copy)).unwrap_or_else(col);
                let row_el = if s.timeline_highlighted_row(&id) == Some(r.key.as_str()) { row_el.fill(p.accent.alpha(0.12)).radius(8.0) } else { row_el };
                marks.row(&r.key, row_el).focus_return(format!("scroll-{id}"))
            },
        ).virtual_rows_version(version);
    }
    if t.is_none() {
        if let Some(head)=s.partial_output(id) {
            let copy_label = format!("{} · {}", opencode_i18n::t!("ui.message.copy"), opencode_i18n::t!("plugin.file.view.preview"));
            let session=id.to_owned();
            stack=stack.child(col().key("output-preview").w_full().max_w(crate::style::content_w()).padding(12.0).gap(4.0).fill(p.bg_base)
                .child(text(opencode_i18n::t!("plugin.file.view.preview")).font(crate::style::UI_MED).color(p.text))
                .child(crate::scroller::scroller("output-head").hidden(col().w_full().max_h(240.0),crate::tools::preview_words::<S>(p,head)))
                .child(row().key("copy-preview").self_start().role("button").focusable(true).label(copy_label.clone()).px(8.0).min_h(28.0).center().radius(6.0).hover(p.hover).fill(p.layer2)
                    .on_press_tx(move |s:&mut S,tx|{if let Some(part)=s.partial_output(&session){tx.copy(part.to_owned());}})
                    .child(text(copy_label).font(UI).color(p.text))));
        }
        if let Some(why) = s.loading_error(id) {
            let session = id.to_owned();
            stack = stack.child(
                row()
                    .key("loading")
                    .w_full()
                    .max_w(crate::style::content_w())
                    .h(40.0)
                    .gap(8.0)
                    .center()
                    .child(text(why).font(UI).color(p.faint))
                    .child(
                        row().key("loading-retry").role("button").focusable(true).label_static(opencode_i18n::t!("common.retry")).px(8.0).min_h(28.0).center().radius(6.0).hover(p.hover).fill(p.layer2)
                            .on_press_tx(move |s: &mut S, tx: &mut rune::Tx| s.retry_loading(&session, tx))
                            .child(text(opencode_i18n::t!("common.retry")).font(UI).color(p.text)),
                    ),
            );
        }
    }
    let bottom_fade = rune::ScrollFade::strength(20.0).stops(&[(0.25, 0.16), (0.5, 0.5), (0.75, 0.84)]);
    let fade = match header {
        Some(_) => rune::ScrollFade::strength(16.0).linear().full_at(0.01).below_sticky().with_end(bottom_fade),
        None => bottom_fade.end_only(),
    };
    let mut scroll = marks.view(col())
        .key(format!("scroll-{id}"))
        .grow(1.0)
        .shrink()
        .w_full()
        .scroll(ScrollSpec { stick_bottom: true })
        .scroll_fade(fade)
        .focusable(true)
        .tab_index(-1)
        .role("region")
        .label_static(opencode_i18n::t!("ui.scrollView.ariaLabel"))
        .no_focus_ring()
        .on_key(S::on_timeline_key)
        .children(header.map(|h| h.sticky_top(0.0)))
        .children(s.more_above(id).then(|| el().key("above").grow(1.0)))
        .child(stack);
    if let Some(top) = s.watch_scroll_top(id) {
        scroll = scroll.on_scroll_offset(top);
    }
    scroll
}

pub(crate) fn project<S: TimelineHost>(s: &S, t: &Transcript) -> Vec<RowSpec> {
    let inputs = span::Inputs::read(s, t);
    span::project(s, t, &inputs, 0..inputs.shown, true)
}

pub fn row_message<S: TimelineHost>(s: &S, t: &Transcript, key: &str) -> Option<usize> {
    let rows = rows(s, t);
    let r = rows.iter().find(|r| r.key == key)?;
    match &r.content {
        RowContent::User { message, .. } | RowContent::Error { message, .. } | RowContent::Compaction { message, .. } | RowContent::TurnText { message, .. } => Some(*message),
        RowContent::TurnTail { anchor, .. } | RowContent::TurnFooter { anchor, .. } => Some(*anchor),
        RowContent::Notice { message, .. } => Some(*message),
        RowContent::Turn { start, .. } | RowContent::ToolImages { start, .. } => Some(*start),
        RowContent::TurnDiff { idle, .. } => Some(*idle),
        RowContent::UserImages { id, .. } => t.messages.iter().position(|m| m.id() == id),
        RowContent::Pending { .. } | RowContent::PendingFooter | RowContent::PendingNotice(..) | RowContent::CompactionQueued(_) | RowContent::TurnDivider(_) => None,
    }
}

pub fn has_row<S: TimelineHost>(s: &S, t: &Transcript, key: &str) -> bool {
    rows(s, t).iter().any(|r| r.key == key)
}

pub fn row_keys<S: TimelineHost>(s: &S, t: &Transcript) -> Vec<String> {
    rows(s, t).iter().map(|r| r.key.clone()).collect()
}

pub fn prompt_images(out: &mut Vec<RowSpec>, id: &str, older: bool, above: bool) -> f32 {
    let start = out.is_empty() && !older;
    let gallery = attachments::any(id);
    if gallery {
        let pt = if start { 8.0 } else { 16.0 };
        out.push(RowSpec { key: format!("ui-{id}"), content: RowContent::UserImages { id: id.to_owned(), pt }, streaming: false, under: 0.0, divider: None });
    }
    if above { 4.0 } else if start || gallery { 8.0 } else { 16.0 }
}

pub fn part_gap(prev: Option<bool>, tool: bool) -> f32 {
    match prev {
        None if !tool => 24.0,
        None => 0.0,
        Some(true) if tool => 8.0,
        Some(_) => 16.0,
    }
}

pub fn turn_rows(out: &mut Vec<RowSpec>, steps: &[Entry], start: usize, end: usize, live: bool, detail: &crate::detail::Detail, script_diffs: bool, flatten_cm: bool) {
    let blocks = turns::fold_with_flags(steps, live, detail, script_diffs, flatten_cm);
    let mut prev: Option<bool> = None;
    for (i, b) in blocks.into_iter().enumerate() {
        let tool = !matches!(b, Block::Text { .. });
        let pt = part_gap(prev, tool);
        let shimmers = match &b {
            Block::Thought { live: thinking, steps, .. } => *thinking || (live && steps.iter().any(|st| matches!(st, Step::Thought { secs: None, .. }))),
            Block::Group { steps, .. } => {
                live && !steps.is_empty()
                    && steps.iter().all(|st| matches!(st, Step::Thought { .. }))
                    && steps.iter().any(|st| matches!(st, Step::Thought { secs: None, .. }))
            }
            _ => false,
        };
        let loc = match &b {
            Block::Subagent { at, .. } if end - start == steps.len() => Some(*at),
            _ => None,
        };
        let fold = match &b {
            Block::Group { key, steps, .. } => turns::group_disclosure_key(key, steps),
            _ => String::new(),
        };
        let content = RowContent::Turn { start, end, block: i, live, shimmers, pt, edges: rhythm::block_edges(&b), loc, fold };
        match b {
            Block::Group { key, steps, .. } => {
                out.push(RowSpec { streaming: false, content, key, under: 0.0, divider: None });
                let tools = attachments::group_tool_image_ids(&steps);
                if let Some(first) = tools.first() {
                    let key = format!("ti-{first}");
                    let content = RowContent::ToolImages { start, end, tools };
                    out.push(RowSpec { key, content, streaming: false, under: 0.0, divider: None });
                }
            }
            Block::Text { key, msg, part, live, .. } => {
                let content = if end - start == steps.len() { RowContent::TurnText { message: start + msg, part, live, pt } } else { content };
                out.push(RowSpec { content, key, streaming: live, under: 0.0, divider: None });
            }
            Block::Events { key, .. } | Block::Subagent { key, .. } => out.push(RowSpec { key, content, streaming: false, under: 0.0, divider: None }),
            Block::Question { id, .. } => out.push(RowSpec { key: format!("q-{id}"), content, streaming: false, under: 0.0, divider: None }),
            Block::Thought { key, .. } | Block::Calls { key, .. } => out.push(RowSpec { key, content, streaming: false, under: 0.0, divider: None }),
        }
        prev = Some(tool);
    }
    let Some((at, a)) = steps.iter().enumerate().rev().find_map(|(i, e)| match e {
        Entry::Step(a) => Some((i, *a)),
        _ => None,
    }) else { return };
    let message = start + at;
    if live && a.retry.is_some() {
        return;
    }
    if a.error.is_some() && !a.failure.as_ref().is_some_and(|f| interrupted(&f.kind)) {
        out.push(RowSpec { key: format!("e-{}", a.id), content: RowContent::Error { message, pt: 24.0 }, streaming: false, under: 0.0, divider: None });
    }
}

pub fn interrupted(kind: &str) -> bool {
    let k = kind.to_lowercase();
    k.contains("abort") || k.contains("interrupt")
}

fn prompt_dir(t: &Transcript, mi: usize) -> Option<rune::Direction> {
    let upto = (mi + 1).min(t.messages.len());
    t.messages[..upto].iter().rev().find_map(|m| match m {
        Message::User { text, .. } => Some(rune::Direction::of(text)),
        _ => None,
    })?
}