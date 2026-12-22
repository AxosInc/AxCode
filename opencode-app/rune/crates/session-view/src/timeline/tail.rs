
use opencode_kit::model::{Message, Part, Retry, Transcript};
use rune::{El, Tx, col, el, row, text};

use super::parts::{META, footer_top, last_reply_text, reply_meta, settled_hover, sources_of};
use crate::TimelineHost;
use crate::focus::FocusExt as _;
use crate::palette::Pal;
use crate::run_state::{LiveActivity, TurnTailState};
use crate::style::{INSTANT, UI, interrupted_label};
use crate::working::{COPY, COPY_AT, COPY_GLYPH};

#[derive(Clone, Debug, PartialEq)]
pub struct MessageFooterInfo<'a> {
    pub session_id: &'a str,
    pub message_id: &'a str,
    pub model: Option<&'a str>,
    pub provider: Option<&'a str>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub reasoning_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub cost: f64,
    pub steps: u32,
    pub completed: bool,
}

fn turn_footer_info<'a>(t: &'a Transcript, idx: usize, completed: bool) -> Option<MessageFooterInfo<'a>> {
    if !matches!(t.messages.get(idx), Some(Message::Assistant(_))) {
        return None;
    }
    let prompt = t.messages[..idx].iter().rposition(|m| matches!(m, Message::User { .. } | Message::Note { .. }));
    let from = prompt.map_or(0, |i| i + 1);
    let end = t.messages[idx..]
        .iter()
        .position(|m| matches!(m, Message::User { .. } | Message::Note { .. }))
        .map_or(t.messages.len(), |n| idx + n);
    let mut message_id = None;
    let mut model = None;
    let mut provider = None;
    let mut input_tokens = 0u64;
    let mut output_tokens = 0u64;
    let mut reasoning_tokens = 0u64;
    let mut cache_read_tokens = 0u64;
    let mut cache_write_tokens = 0u64;
    let mut cost = 0.0f64;
    let mut steps = 0u32;
    for msg in t.messages.get(from..end).into_iter().flatten() {
        if let Message::Assistant(a) = msg {
            if message_id.is_none() {
                message_id = Some(a.id.as_str());
            }
            steps = steps.saturating_add(1);
            cost += a.cost;
            if let Some(tok) = &a.tokens {
                input_tokens = input_tokens.saturating_add(tok.input);
                output_tokens = output_tokens.saturating_add(tok.output);
                reasoning_tokens = reasoning_tokens.saturating_add(tok.reasoning);
                cache_read_tokens = cache_read_tokens.saturating_add(tok.cache_read);
                cache_write_tokens = cache_write_tokens.saturating_add(tok.cache_write);
            }
            if let Some(m) = &a.model {
                if !m.id.is_empty() {
                    model = Some(m.id.as_str());
                }
                if !m.provider.is_empty() {
                    provider = Some(m.provider.as_str());
                }
            }
        }
    }
    Some(MessageFooterInfo {
        session_id: &t.session,
        message_id: message_id?,
        model,
        provider,
        input_tokens,
        output_tokens,
        reasoning_tokens,
        cache_read_tokens,
        cache_write_tokens,
        cost,
        steps,
        completed,
    })
}

fn with_plugin_footer(lane: El, extra: Vec<El>) -> El {
    if extra.is_empty() {
        return lane;
    }
    col().w_full().child(lane).child(col().key("plugin-message-footer").w_full().mt(4.0).gap(4.0).children(extra))
}

#[allow(clippy::too_many_arguments)]
pub fn turn_tail<S: TimelineHost>(s: &S, p: &Pal, t: &Transcript, run_key: &str, reply: Option<usize>, anchor: usize, busy: bool, tail_extra: f32) -> El {
    let session = t.session.as_str();
    let anchor_msg = &t.messages[anchor];
    let last_text = reply.and_then(|i| last_reply_text(&t.messages[i]));
    let has_text = reply.is_some();
    let copy_id = t.messages[reply.unwrap_or(anchor)].id();
    let fades = (s.active_session_id() == Some(session)).then(|| &s.working_state().fades);
    let tk = format!("{session}\u{0}{run_key}");
    let draining = reply.is_some_and(|i| s.line_hold().is_draining(session, t.messages[i].id()));
    let settling = s.working_state().is_settling(session, run_key);
    let raw_busy = busy || draining;
    let busy = raw_busy || settling;
    let run = s.run_state(session);
    let tail_state = if settling && !raw_busy {
        TurnTailState::Live(s.working_state().settling_activity(session).unwrap_or(LiveActivity::Working))
    } else {
        TurnTailState::of(run, busy, anchor_msg)
    };
    let shown = !busy && has_text;
    let interrupted = matches!(tail_state, TurnTailState::Interrupted);
    let working = tail_state.status().is_some();
    let words = crate::working::status(s, session, run);
    let retry = match tail_state {
        TurnTailState::Live(LiveActivity::Retrying) => crate::run_state::open_retry(t, s.session_revert(session)).map(|r| retry_note(s, p, r)),
        _ => None,
    };
    let hint_lane = match tail_state {
        TurnTailState::Live(_) => true,
        TurnTailState::Completed | TurnTailState::Interrupted => fades.is_some(),
    };
    let items = reply.filter(|_| shown).map_or_else(Vec::new, |i| reply_meta(s, t, i));
    let sources = reply.filter(|_| !interrupted).and_then(|i| sources_of(s, t, i));
    let copy_y = footer_top(last_text, sources.is_some());
    let footer = lane_footer(last_text, has_text, interrupted, sources.is_some());
    let delay_working_in = fades.is_some_and(|f| f.footer.is_visible_for(&tk) || f.interrupted.is_visible_for(&tk));
    let is_thinking = matches!(tail_state, TurnTailState::Live(LiveActivity::Thinking));
    let thought_heading = if is_thinking { crate::working::live_thought_heading(s, session) } else { None };
    let has_retry = retry.is_some();
    let (status_el, working_drawn) = status_row(s, p, session, &tk, words, thought_heading, working, delay_working_in, hint_lane, fades, retry);
    let lane_h = if !has_text && !interrupted && !working && !working_drawn && !has_retry {
        0.0
    } else {
        (tail_extra + crate::working::LANE).max(footer)
    };
    let lane = el().w_full().h(lane_h)
        .frame_motion(INSTANT)
        .opacity_motion(INSTANT)
        .hover_group_shared(settled_hover(copy_id))
        .hover_group_focus()
        .hover_motion(INSTANT, INSTANT)
        .child(status_el);
    let faded_interrupted = |tail: El, on: bool| match fades {
        Some(f) => {
            f.interrupted.show(&tk, on, s.clock(), s.reduced_motion());
            tail.live_opacity(f.interrupted.binding_after_fade())
        }
        None => tail.opacity(if on { 1.0 } else { 0.0 }).opacity_motion(INSTANT),
    };
    let plugin_footer = if s.message_footer_version() != 0 {
        turn_footer_info(t, reply.unwrap_or(anchor), !busy).map_or_else(Vec::new, |info| s.message_footer(p, &info))
    } else {
        Vec::new()
    };
    let button = copy_button(s, p, session, copy_id, shown);
    let footer_row = |content: El| match fades {
        Some(f) => {
            f.footer.show(&tk, shown, s.clock(), s.reduced_motion());
            content.live_opacity(f.footer.binding_after_fade())
        }
        None => content.opacity(if shown { 1.0 } else { 0.0 }).opacity_motion(INSTANT),
    };
    if interrupted {
        let tail = faded_interrupted(interrupted_tail(p, items, true).pin(Some(0.0), Some(copy_y), Some(0.0), None).justify_end(), true);
        let copy_wrap = has_text.then(|| {
            let items_row = row().key("reply-footer-items").h(COPY).gap(4.0).center_y().child(button.ml(COPY_AT.0));
            footer_row(row().key("reply-footer").h(COPY).gap(4.0).center_y().child(items_row).pin(Some(0.0), Some(copy_y), None, None))
        });
        let lane = lane.children(copy_wrap).child(tail);
        return with_plugin_footer(lane, plugin_footer);
    }
    let lane = match fades {
        Some(_) => lane.child(faded_interrupted(interrupted_tail(p, Vec::new(), false).pin(Some(0.0), Some(copy_y), Some(0.0), None).justify_end(), false).inert().a11y_hidden()),
        None => lane,
    };
    let copy = button.ml(if sources.is_some() { 4.0 } else { COPY_AT.0 });
    let items_row = row().key("reply-footer-items").h(COPY).gap(4.0).center_y()
        .frame_motion(INSTANT)
        .child(copy)
        .children((!items.is_empty()).then(|| meta_row(p, items)));
    let wrapper = row().key("reply-footer").h(COPY).gap(4.0).center_y()
        .children(sources.as_ref().filter(|_| shown).map(|c| crate::sources_chip::chip(s, p, c)))
        .child(items_row)
        .pin(Some(0.0), Some(copy_y), Some(0.0), None);
    let lane = lane.child(footer_row(wrapper));
    with_plugin_footer(lane, plugin_footer)
}

pub(super) fn lane_footer(last_text: Option<&str>, has_text: bool, interrupted: bool, sources: bool) -> f32 {
    if !(has_text || interrupted) { 0.0 } else { footer_top(last_text, sources && !interrupted) + COPY }
}

#[allow(clippy::too_many_arguments)]
pub fn settled_tail<S: TimelineHost>(s: &S, p: &Pal, t: &Transcript, reply: Option<usize>, anchor: usize, interrupted: bool, sources: bool, keep_copy: bool) -> El {
    let last_text = reply.and_then(|i| last_reply_text(&t.messages[i]));
    let sources = reply.filter(|_| sources && !interrupted).and_then(|i| sources_of(s, t, i));
    let items = reply.map_or_else(Vec::new, |i| reply_meta(s, t, i));
    let hover_id = t.messages[reply.unwrap_or(anchor)].id();
    let button = reply.map(|i| copy_button(s, p, &t.session, t.messages[i].id(), true));
    use rune::AnimExt as _;
    let wrapper = row()
        .key("reply-footer")
        .h(COPY)
        .mt(footer_top(last_text, sources.is_some()))
        .gap(4.0)
        .center_y()
        .opacity(1.0)
        .opacity_motion(rune::Anim::from(rune::Curve::tween(0.14, rune::Easing::EASE_OUT)).delay(0.09))
        .transition(
            rune::Transition::asymmetric(rune::Transition::opacity(), rune::Transition::identity())
                .springs(rune::SpringPair::new(rune::Spring::new(0.14, 0.0), rune::Spring::NONE)),
        )
        .enter_delay(0.09);
    let footer = if interrupted {
        let copy = button.map(|b| {
            let b = b.ml(COPY_AT.0);
            if keep_copy { b } else { crate::style::hover_reveal(b) }
        });
        wrapper.w_full().children(copy).child(rune::spacer()).child(interrupted_tail(p, items, false))
    } else {
        let Some(button) = button else { return col() };
        let copy = button.ml(if sources.is_some() { 4.0 } else { COPY_AT.0 });
        let items_row = row().key("reply-footer-items").h(COPY).gap(4.0).center_y().child(copy).children((!items.is_empty()).then(|| meta_row(p, items)));
        let trailing = if keep_copy { items_row } else { crate::style::hover_reveal(items_row) };
        wrapper.children(sources.as_ref().map(|c| crate::sources_chip::chip(s, p, c))).child(trailing)
    };
    let plugin_footer = if s.message_footer_version() != 0 {
        turn_footer_info(t, reply.unwrap_or(anchor), true).map_or_else(Vec::new, |info| s.message_footer(p, &info))
    } else {
        Vec::new()
    };
    col()
        .w_full()
        .hover_group_shared(settled_hover(hover_id))
        .hover_group_focus()
        .hover_motion(INSTANT, INSTANT)
        .child(footer)
        .children((!plugin_footer.is_empty()).then(|| col().key("plugin-message-footer").w_full().mt(4.0).gap(4.0).children(plugin_footer)))
}

fn copy_button<S: TimelineHost>(s: &S, p: &Pal, session: &str, id: &str, enabled: bool) -> El {
    let copy_key = format!("copy-{id}");
    let button = row().key("copy").role("button").label_static(opencode_i18n::t!("ui.message.copyResponse"))
        .size(COPY, COPY).center().radius(4.0)
        .child(crate::copied::glyph(s, &copy_key, COPY_GLYPH, p.icon_muted));
    if enabled { copy_press(s, p, button, session, id, copy_key) } else { button.inert().a11y_hidden() }
}

fn interrupted_tail(p: &Pal, items: Vec<(String, bool)>, ride: bool) -> El {
    let mut end = row().key("tail").h(COPY).gap(4.0).center_y();
    if !items.is_empty() {
        let sep = crate::style::hover_reveal(text("\u{00b7}").key("sep-interrupted").font(META).color(p.faint));
        let meta = if ride {
            crate::style::hover_reveal(row().key("late-meta").h(COPY).gap(4.0).center_y().ride_trailing().child(meta_row(p, items)).child(sep))
        } else {
            row().key("late-meta").h(COPY).gap(4.0).center_y().child(meta_row(p, items)).child(sep)
        };
        end = end.child(meta);
    }
    let label = interrupted_label(p);
    end.child(if ride { label.ride_trailing() } else { label })
}

fn meta_row(p: &Pal, items: Vec<(String, bool)>) -> El {
    let mut r = row().key("meta").h(COPY).gap(4.0).center_y().a11y_hidden();
    for (k, (label, variant)) in items.into_iter().enumerate() {
        if k > 0 && !variant {
            r = r.child(text("\u{00b7}").key(format!("sep{k}")).font(META).color(p.faint));
        }
        r = r.child(text(label).key(format!("item{k}")).font(META).color(p.faint));
    }
    crate::style::hover_reveal(r)
}

fn copy_press<S: TimelineHost>(s: &S, p: &Pal, button: El, session: &str, id: &str, copy_key: String) -> El {
    let done = crate::copied::is_copied(s, &copy_key);
    let label = if done { opencode_i18n::t!("ui.message.copied") } else { opencode_i18n::t!("ui.message.copyResponse") };
    let (session, id) = (session.to_owned(), id.to_owned());
    button.label_static(label).help(label).help_above().help_open(done)
        .focus_inset(p).hover(p.hover).press(p.pressed).hover_motion(INSTANT, INSTANT)
        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
            let copied = s
                .with_transcript(&session, |t| {
                    t.messages.iter().find(|m| m.id() == id).and_then(|m| match m {
                        Message::Assistant(a) => Some(
                            a.parts
                                .iter()
                                .filter_map(|part| match part {
                                    Part::Text { text } => Some(text.as_str()),
                                    _ => None,
                                })
                                .collect::<Vec<_>>()
                                .join("\n\n"),
                        ),
                        _ => None,
                    })
                })
                .flatten();
            if let Some(body) = copied {
                tx.copy(body);
                crate::copied::mark_copied(s, copy_key.clone(), tx);
            }
        })
}

fn retry_note<S: TimelineHost>(s: &S, p: &Pal, r: &Retry) -> El {
    let (message, info) = crate::turn_errors::retry_copy(r, s.now_ms());
    let message = crate::tools::plain::one_line_owned(message);
    row().key("retry").h(crate::working::H).gap(4.0).center_y().shrink().min_w(0.0).role("status")
        .hit().cursor(rune::Cursor::Help).help(r.message.clone()).help_above()
        .child(text(info).key("info").font(UI.features("\"tnum\"")).color(p.faint))
        .child(text("\u{00b7}").key("sep").font(UI).color(p.faint))
        .child(text(message).key("what").font(UI).color(p.faint).shrink().min_w(0.0).truncate_fade())
}

#[allow(clippy::too_many_arguments)]
fn status_row<S: TimelineHost>(s: &S, p: &Pal, session: &str, turn_key: &str, words: &'static str, thought_heading: Option<(String, String)>, working: bool, delay_in: bool, hint_lane: bool, fades: Option<&crate::working::Fades>, retry: Option<El>) -> (El, bool) {
    use crate::working::{H, LANE, ROW_TOP};
    let reduced = s.reduced_motion();
    let drawn = match fades {
        Some(f) => f.working.show_fresh_in(turn_key, working, s.clock(), reduced),
        None => working,
    };
    let word_el = crate::working::row(s, p, session, drawn, words, fades.map(|_| turn_key)).key("working");
    let (heading_key, heading_text) = match thought_heading {
        Some((k, h)) if drawn => (k, h),
        _ => (format!("status-thought-{session}"), String::new()),
    };
    let heading_el = crate::working::heading_row_with(
        s,
        p,
        &heading_key,
        &heading_text,
        8.0,
        crate::working::HEADING_STAGGER,
    )
    .key("thought-heading");
    let mut status_pair = row()
        .key("status-pair")
        .h(H)
        .center_y()
        .gap(0.0)
        .shrink()
        .min_w(0.0)
        .animate_layout()
        .animated_changes()
        .motion(opencode_ui::roll::SLIDE)
        .child(word_el)
        .child(heading_el);
    if drawn && !reduced {
        status_pair = status_pair
            .matched(format!("working-status/{session}"))
            .matched_motion(opencode_ui::roll::SLIDE);
    }
    let status_pair = match fades {
        Some(f) => status_pair.live_opacity(f.working.binding_working(delay_in)),
        None => status_pair.opacity(if working { 1.0 } else { 0.0 }).opacity_motion(INSTANT),
    };
    let hint = s.turn_tail_extra(p, session, hint_lane);
    let hint = retry.or(hint);
    let gap = if drawn && hint.is_some() { 8.0 } else { 0.0 };
    let status = row()
        .key("status")
        .w_full()
        .h(H)
        .center_y()
        .gap(gap)
        .animate_layout()
        .animated_changes()
        .motion(opencode_ui::roll::SLIDE)
        .transition(
            rune::Transition::asymmetric(rune::Transition::identity(), rune::Transition::opacity())
                .springs(rune::SpringPair::new(rune::Spring::NONE, rune::Spring::new(0.09, 0.0))),
        )
        .child(status_pair)
        .children(hint)
        .pin(Some(0.0), None, Some(0.0), Some(LANE - ROW_TOP - H))
        .ride_bottom(ROW_TOP);
    (status, drawn)
}