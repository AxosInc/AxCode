
use rune::{El, col, el, row};

use super::labels::{activity_words, used_words};
use super::{Calls, Loc, Step, call, file_like, file_tool, grouped_read, label, named_skill, script_change};
use crate::TimelineHost;
use crate::activity::{event_row, events, label as activity};
use crate::detail::Category;
use crate::focus::FocusExt;
use crate::palette::Pal;
use crate::style::{HOVER_FADE, ThoughtPart, arrow, reasoning_at};

const GROUP_GAP: f32 = crate::timeline::rhythm::S;
const SCRIPT_CHANGE_GAP: f32 = crate::timeline::rhythm::S;
const TRIGGER_INSET: f32 = 6.0;
const HEADER_PAD: f32 = GROUP_GAP - TRIGGER_INSET;
const STEP_HINT: f32 = 28.0;

#[allow(clippy::too_many_arguments)]
pub fn group<S: TimelineHost>(
    s: &S,
    p: &Pal,
    session: &str,
    key: &str,
    steps: &[Step],
    at: &[Loc],
    turn: std::ops::Range<usize>,
    live: bool,
    fade: f32,
    extra_after: &std::collections::HashSet<&str>,
) -> El {
    if steps.iter().all(|st| matches!(st, Step::Thought { .. })) {
        let foot = thought_foot(s, live, false, steps);
        return thoughts(s, p, steps, live, false, fade).pb((TRIGGER_INSET - foot).max(0.0));
    }
    let work = activity::work_events(steps);
    let work_only = !work.is_empty() && steps.iter().all(is_work);
    if work_only {
        let disclosure = group_disclosure_key(key, steps);
        let hint = run_events(steps).len() as f32 * STEP_HINT;
        let (rk, hk, dk) = (key.to_owned(), format!("{key}/trigger"), disclosure.clone());
        let (rk2, hk2, dk2) = (rk.clone(), hk.clone(), disclosure.clone());
        return event_row::view(
            s,
            p,
            session,
            &disclosure,
            &work,
            s.expanded().contains(&disclosure),
            move |s: &mut S, tx: &mut rune::Tx| {
                crate::disclosure::press_fold(s, tx, &dk, &rk, &hk, hint);
            },
            move |s: &mut S, tx: &mut rune::Tx| {
                if s.expanded().contains(&dk2) && !crate::disclosure::is_shutting(s, &dk2) {
                    crate::disclosure::press_fold(s, tx, &dk2, &rk2, &hk2, 0.0);
                }
            },
        );
    }
    let open = s.expanded().contains(key);
    let shutting = !open && crate::disclosure::is_shutting(s, key);
    let named = activity::activity_with_work(steps, &work, s.full_codemode(session));
    let words_text = named.as_ref().map_or_else(|| label(steps).text(), activity::Activity::text);
    let mut trigger = row()
        .key("trigger")
        .role("button")
        .label(words_text)
        .expanded(open)
        .w_full()
        .min_w(0.0)
        .h(28.0)
        .gap(4.0)
        .center_y()
        .animate_layout()
        .animated_changes()
        .motion(opencode_ui::roll::SLIDE)
        .radius(4.0)
        .focus_default(p)
        .hover_group_focus()
        .hover_motion(HOVER_FADE, HOVER_FADE)
        .animate_layout()
        .on_press_tx(crate::disclosure::toggle_group_with::<S>(key.to_owned(), steps.len() as f32 * STEP_HINT));
    let files = steps.iter().any(|st| file_tool(st) || matches!(st, Step::Change { file, .. } if crate::tools::script::is_card(file)));
    let open_thought = (open || shutting) && has_open_thought(s, live, steps);
    if open || shutting {
        trigger = trigger.fill(p.bg_base).sticky_top(crate::style::sticky_top());
        trigger = if files || open_thought {
            let pad_h = if files { HEADER_PAD } else { (HEADER_PAD - TRIGGER_INSET).max(0.0) };
            trigger.child(el().key("pad").pin(Some(0.0), Some(28.0), Some(0.0), None).h(pad_h).fill(p.bg_base))
        } else {
            trigger.stuck_shadow(rune::Shadow { y: 10.0, blur: 20.0, color: p.bg_base, ..Default::default() })
        };
    }
    trigger = match named {
        Some(a) => trigger.child(activity_words(s, p, key, &a)),
        None => trigger.child(used_words(s, p, key, &label(steps))),
    };
    let a = el().key("arrow").w(16.0).h(24.0).ml(2.0).center().child(arrow(p, open));
    trigger = trigger.child(if open || crate::style::hover_none() { a } else { a.group_opacity(0.0, 1.0) });
    let mut c = col().w_full().child(trigger);
    if open || shutting {
        let top = crate::style::sticky_top();
        let fold = crate::disclosure::fold(s.knobs());
        let edge = rune::StreamEdge { word_fade: 0.0, ..rune::edge::FEATHER };
        let items = std::rc::Rc::new(plan(steps));
        let flat = s.full_codemode(session) && !s.flatten_code_mode();
        let placement = super::script_output_for_steps(steps, flat);
        let mut after_refs: std::collections::HashSet<&str> = placement.after_changes.clone();
        after_refs.extend(extra_after.iter().copied());
        let edges: Vec<(f32, f32)> = items
            .iter()
            .map(|&(i, n)| {
                let slice = &steps[i..i + n];
                (step_head(slice), step_foot(s, session, live, slice, &after_refs, &placement.output_after))
            })
            .collect();
        let first_head = edges.first().map_or(TRIGGER_INSET, |&(h, _)| h);
        let last_foot = edges.last().map_or(TRIGGER_INSET, |&(_, f)| f);
        let top_gap = (GROUP_GAP - TRIGGER_INSET - first_head).max(0.0);
        let row_gaps: std::rc::Rc<Vec<f32>> = std::rc::Rc::new(
            items
                .iter()
                .enumerate()
                .map(|(j, _)| {
                    if j == 0 {
                        return 0.0;
                    }
                    (GROUP_GAP - edges[j - 1].1 - edges[j].0).max(0.0)
                })
                .collect(),
        );
        let pb = (TRIGGER_INSET - last_foot).max(0.0);
        let rail_top = top_gap + first_head;
        let rail_bottom = pb + last_foot;
        let after_ids: std::rc::Rc<std::collections::HashSet<String>> = std::rc::Rc::new(
            after_refs.into_iter().map(str::to_owned).collect(),
        );
        let output_after: std::rc::Rc<std::collections::HashMap<String, (String, String)>> = std::rc::Rc::new(
            placement.output_after.into_iter().map(|(k, (sid, text))| (k, (sid.to_owned(), text))).collect(),
        );
        let keys: std::rc::Rc<Vec<String>> = std::rc::Rc::new(items.iter().map(|&(i, _)| item_key(steps, at, i)).collect());
        let at: std::rc::Rc<[Loc]> = at.into();
        let flatten = s.flatten_code_mode();
        let version = (key, &*keys, flat, flatten);
        let (count, session, p, group_key) = (items.len(), session.to_owned(), *p, key.to_owned());
        let (row_keys, span) = (keys.clone(), turn);
        let list = col().key("rows").w_full().transition(rune::Transition::none()).growth(rune::GrowthSpec { spring: fold, edge })
            .virtual_rows(count, 36.0, move |_: &S, j| row_keys[j].clone().into(), move |s: &S, j| {
                crate::style::set_sticky_top(top);
                let (i, n) = items[j];
                let (built, closing) = s.with_transcript(&session, |t| {
                    let messages = t.messages.get(span.clone())?;
                    let steps: Vec<Step> = at.get(i..i + n)?.iter().map(|l| l.step(messages, flat)).collect::<Option<_>>()?;
                    let cx = crate::tools::Ctx { session: &session, live, sticky: top + 28.0 + HEADER_PAD };
                    Some((step_item(s, &p, cx, &group_key, &steps, live, fade, &after_ids, &output_after), closing_step(s, &group_key, &steps, &output_after)))
                }).flatten().unwrap_or_else(|| (col(), false));
                let feather = s.knobs().get(&crate::disclosure::FOLD_FEATHER);
                let row = col().w_full().pt(row_gaps[j]).child(built).fold_glide(crate::disclosure::fold(s.knobs())).fold_feather(feather);
                if closing { row.clip_soft(0.0) } else { row }
            })
            .virtual_rows_version(version);
        let rail = if open {
            crate::style::nested_rail(&p, rail_top, rail_bottom, crate::disclosure::collapse_group::<S>(key.to_owned()))
        } else {
            let line = p.border.alpha(p.border.a * 0.5);
            el().key("rail").pin(Some(2.0), Some(rail_top), None, Some(rail_bottom)).w(1.0).fill(line)
        };
        let list = col().key("steps").w_full().pt(top_gap).pb(pb).pl(14.0).transition(rune::Transition::none()).child(rail).child(list);
        let held = col().key("steps-box").w_full().transition(rune::Transition::none());
        c = c.child(if open { held } else { held.h(0.0) }.child(list));
    }
    c
}

fn is_work(st: &Step) -> bool {
    matches!(st, Step::Notice(n) if events::notice_event(n).is_some())
}

pub fn group_disclosure_key(key: &str, steps: &[Step]) -> String {
    if let Some(Step::Thought { msg, index, .. }) = steps.first()
        && steps.iter().all(|st| matches!(st, Step::Thought { .. }))
    {
        return format!("r-{msg}-{index}");
    }
    if let Some(first) = steps.first().filter(|st| is_work(st))
        && steps.iter().all(is_work)
    {
        return format!("{key}:events:{}", work_key(first));
    }
    key.to_owned()
}

fn plan(steps: &[Step]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < steps.len() {
        let run = |f: fn(&Step) -> bool| steps[i..].iter().take_while(|st| f(st)).count();
        let n = match &steps[i] {
            st if is_work(st) => run(is_work),
            Step::Thought { .. } => run(|st| matches!(st, Step::Thought { .. })),
            st if grouped_read(st) => run(grouped_read),
            st if file_like(st) => run(file_like),
            st if named_skill(st) => run(named_skill),
            _ => 1,
        };
        out.push((i, n));
        i += n;
    }
    out
}

fn item_key(steps: &[Step], at: &[Loc], i: usize) -> String {
    match &steps[i] {
        st if is_work(st) => work_key(st),
        Step::Thought { msg, index, .. } => format!("r-{msg}-{index}"),
        Step::Notice(n) => format!("notice-{}", n.id),
        Step::Text { .. } => match at.get(i) {
            Some(l) => format!("text-{}-{}", l.entry, l.part),
            None => format!("text-{i}"),
        },
        st if grouped_read(st) => format!("reads-{}", st.tool_ref().map_or("", |t| t.id)),
        st if file_like(st) => format!("files-{}", file_key(st)),
        st if named_skill(st) => format!("skills-{}", st.tool_ref().map_or("", |t| t.id)),
        st if st.tool_ref().is_some() => format!("step-{}", st.tool_ref().map_or("", |t| t.id)),
        Step::Change { .. } => format!("files-{}", file_key(&steps[i])),
        _ => format!("step-{i}"),
    }
}

fn work_key(st: &Step) -> String {
    match st {
        Step::Notice(n) => format!("work-{}", n.id),
        _ => String::from("work-"),
    }
}

fn run_events(steps: &[Step]) -> Vec<events::Event> {
    steps.iter().filter_map(activity::step_event).collect()
}

fn file_step_is_card(st: &Step) -> bool {
    match st {
        Step::Change { .. } => true,
        st if st.tool_ref().is_some() => call(st).is_some_and(|c| crate::tools::file_draws_card(&c)),
        _ => false,
    }
}

pub fn file_run_head_is_card(steps: &[Step]) -> bool {
    let Some(first) = steps.first() else { return false };
    if script_change(first) {
        file_step_is_card(first)
    } else {
        steps.iter().take_while(|st| !script_change(st)).any(file_step_is_card)
    }
}

fn file_run_foot_is_flush(steps: &[Step], output_after: &std::collections::HashMap<String, (&str, String)>) -> bool {
    let Some(last) = steps.last() else { return false };
    if let Step::Change { msg, script, index, .. } = last
        && output_after.get(&crate::tools::script::change_id(msg, script, *index)).is_some_and(|(_, t)| !t.is_empty())
    {
        return true;
    }
    if script_change(last) {
        file_step_is_card(last)
    } else {
        steps.iter().rev().take_while(|st| !script_change(st)).any(file_step_is_card)
    }
}

fn thought_is_open<S: TimelineHost>(s: &S, live: bool, thinking: bool, steps: &[Step]) -> bool {
    let Some(Step::Thought { msg, index, .. }) = steps.first() else { return false };
    let has_details = steps.iter().any(|st| matches!(st, Step::Thought { body, .. } if !body.trim().is_empty()));
    let thinking = thinking || (live && unfinished(steps));
    let key = format!("r-{msg}-{index}");
    has_details && (crate::disclosure::is_open(s, &key, thinking && s.timeline_detail().expanded(Category::Thinking)) || crate::disclosure::is_shutting(s, &key))
}

fn has_open_thought<S: TimelineHost>(s: &S, live: bool, steps: &[Step]) -> bool {
    let mut i = 0;
    while i < steps.len() {
        if matches!(steps[i], Step::Thought { .. }) {
            let n = steps[i..].iter().take_while(|st| matches!(st, Step::Thought { .. })).count();
            if thought_is_open(s, live, false, &steps[i..i + n]) {
                return true;
            }
            i += n;
        } else {
            i += 1;
        }
    }
    false
}

fn thought_foot<S: TimelineHost>(s: &S, live: bool, thinking: bool, steps: &[Step]) -> f32 {
    let Some(Step::Thought { msg, index, .. }) = steps.first() else { return TRIGGER_INSET };
    let has_details = steps.iter().any(|st| matches!(st, Step::Thought { body, .. } if !body.trim().is_empty()));
    let thinking = thinking || (live && unfinished(steps));
    let key = format!("r-{msg}-{index}");
    let open = has_details && crate::disclosure::is_open(s, &key, thinking && s.timeline_detail().expanded(Category::Thinking));
    if open { crate::timeline::rhythm::prose_insets().1 } else { TRIGGER_INSET }
}

fn step_head(steps: &[Step]) -> f32 {
    let Some(first) = steps.first() else { return TRIGGER_INSET };
    match first {
        st if is_work(st) => TRIGGER_INSET,
        Step::Thought { .. } => TRIGGER_INSET,
        Step::Notice(_) => 0.0,
        Step::Text { body } => crate::timeline::rhythm::prose_top_inset(body),
        st if grouped_read(st) || named_skill(st) => TRIGGER_INSET,
        _ if file_like(first) => if file_run_head_is_card(steps) { 0.0 } else { TRIGGER_INSET },
        st if st.tool_ref().is_some() => TRIGGER_INSET,
        Step::Change { .. } => if file_step_is_card(first) { 0.0 } else { TRIGGER_INSET },
        _ => TRIGGER_INSET,
    }
}

fn step_foot<S: TimelineHost>(
    s: &S,
    session: &str,
    live: bool,
    steps: &[Step],
    after_ids: &std::collections::HashSet<&str>,
    output_after: &std::collections::HashMap<String, (&str, String)>,
) -> f32 {
    let Some(first) = steps.first() else { return TRIGGER_INSET };
    match first {
        st if is_work(st) => TRIGGER_INSET,
        Step::Thought { .. } => thought_foot(s, live, false, steps),
        Step::Notice(_) => 0.0,
        Step::Text { body } => crate::timeline::rhythm::prose_bottom_trim(body),
        st if grouped_read(st) || named_skill(st) => TRIGGER_INSET,
        _ if file_like(first) => if file_run_foot_is_flush(steps, output_after) { 0.0 } else { TRIGGER_INSET },
        st if st.tool_ref().is_some() => {
            let id = st.tool_ref().map_or("", |t| t.id);
            let cx = crate::tools::Ctx { session, live, sticky: 0.0 };
            if call(st).is_some_and(|c| crate::tools::shows_body_with(s, cx, &c, after_ids.contains(id))) { 0.0 } else { TRIGGER_INSET }
        }
        Step::Change { .. } => if file_run_foot_is_flush(steps, output_after) { 0.0 } else { TRIGGER_INSET },
        _ => TRIGGER_INSET,
    }
}

fn calls_foot<S: TimelineHost>(
    s: &S,
    session: &str,
    live: bool,
    kind: Calls,
    steps: &[Step],
    after_changes: bool,
    output_after: &std::collections::HashMap<String, (&str, String)>,
) -> f32 {
    match kind {
        Calls::Reads => TRIGGER_INSET,
        Calls::Files => if file_run_foot_is_flush(steps, output_after) { 0.0 } else { TRIGGER_INSET },
        Calls::One => {
            let Some(first) = steps.first() else { return TRIGGER_INSET };
            let has_images = first.tool_ref().is_some_and(|t| !t.files.is_empty());
            if has_images {
                return 0.0;
            }
            let cx = crate::tools::Ctx { session, live, sticky: 0.0 };
            if call(first).is_some_and(|c| crate::tools::shows_body_with(s, cx, &c, after_changes)) { 0.0 } else { TRIGGER_INSET }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn step_item<S: TimelineHost>(
    s: &S,
    p: &Pal,
    cx: crate::tools::Ctx,
    group: &str,
    steps: &[Step],
    live: bool,
    fade: f32,
    after_ids: &std::collections::HashSet<String>,
    output_after: &std::collections::HashMap<String, (String, String)>,
) -> El {
    let Some(first) = steps.first() else { return col() };
    match first {
        st if is_work(st) => {
            let key = format!("{group}:events:{}", work_key(st));
            let hold = format!("work-{key}");
            let open = s.expanded().contains(&key);
            col().key(hold.clone()).w_full().child(event_row::view(
                s,
                p,
                cx.session,
                &key,
                &run_events(steps),
                open,
                crate::disclosure::set::<S>(key.clone(), false, hold.clone()),
                crate::disclosure::collapse::<S>(key.clone(), false, hold),
            ))
        }
        Step::Thought { .. } => thoughts_at(s, p, steps, live, false, fade, (cx.sticky - TRIGGER_INSET).max(0.0)),
        Step::Notice(n) => col().key(format!("notice-{}", n.id)).w_full().child(crate::turn_errors::notice(s, p, n, crate::compaction::Run::default())),
        Step::Text { body } => col().w_full().child(crate::timeline::markdown_view::<S>(p, body, fade, false)),
        st if grouped_read(st) => {
            let calls: Vec<crate::tools::Call> = steps.iter().filter_map(call).collect();
            crate::tools::cached(s, p, cx, &calls, || crate::tools::read_group(s, p, cx, &calls)).key(format!("reads-{}", calls[0].id))
        }
        st if file_like(st) => file_runs_owned(s, p, cx, steps, output_after),
        st if named_skill(st) => {
            let calls: Vec<crate::tools::Call> = steps.iter().filter_map(call).collect();
            col().key(format!("skills-{}", calls[0].id)).w_full().child(crate::tools::cached(s, p, cx, &calls, || crate::tools::skill_group(s, p, cx, &calls)))
        }
        st if st.tool_ref().is_some() => {
            let Some(t) = st.tool_ref() else { return col() };
            let c = crate::tools::Call { id: t.id, name: t.name, status: t.status, input: t.input, metadata: t.metadata };
            let after_changes = after_ids.contains(t.id);
            col().key(format!("step-{}", t.id)).w_full().child(crate::tools::view_with(s, p, cx, &c, after_changes))
        }
        Step::Change { .. } => file_runs_owned(s, p, cx, steps, output_after),
        _ => col(),
    }
}

fn closing_step<S: TimelineHost>(s: &S, group: &str, steps: &[Step], output_after: &std::collections::HashMap<String, (String, String)>) -> bool {
    let tool = |id: &str| {
        let b = crate::tools::key(id);
        crate::disclosure::is_shutting(s, &b) || crate::disclosure::is_shutting(s, &format!("{b}/output")) || crate::disclosure::is_shutting(s, &format!("{b}-error"))
    };
    match steps.first() {
        Some(Step::Thought { msg, index, .. }) => crate::disclosure::is_shutting(s, &format!("r-{msg}-{index}")),
        Some(st) if is_work(st) => crate::disclosure::is_shutting(s, &format!("{group}:events:{}", work_key(st))),
        Some(st) if file_like(st) || matches!(st, Step::Change { .. }) => steps.iter().any(|st| match st {
            Step::Change { msg, script, index, .. } => output_after.get(&crate::tools::script::change_id(msg, script, *index)).is_some_and(|(e, _)| tool(e)),
            _ => st.tool_ref().is_some_and(|t| tool(t.id) || output_after.get(t.id).is_some_and(|(e, _)| tool(e))),
        }),
        Some(st) => st.tool_ref().is_some_and(|t| tool(t.id)),
        None => false,
    }
}

fn unfinished(steps: &[Step]) -> bool {
    steps.iter().any(|st| matches!(st, Step::Thought { secs: None, .. }))
}

pub fn thoughts<S: TimelineHost>(s: &S, p: &Pal, steps: &[Step], live: bool, thinking: bool, fade: f32) -> El {
    thoughts_at(s, p, steps, live, thinking, fade, crate::style::sticky_top())
}

fn thoughts_at<S: TimelineHost>(s: &S, p: &Pal, steps: &[Step], live: bool, thinking: bool, fade: f32, sticky: f32) -> El {
    let Some(Step::Thought { msg, index, .. }) = steps.first() else { return col() };
    let key = format!("r-{msg}-{index}");
    let thinking = thinking || (live && unfinished(steps));
    let parts: Vec<ThoughtPart> = steps
        .iter()
        .filter_map(|st| match st {
            Step::Thought { body, secs, .. } => Some(ThoughtPart { body, streaming: live && secs.is_none() }),
            _ => None,
        })
        .collect();
    let took: Option<i64> = steps
        .iter()
        .map(|st| match st {
            Step::Thought { took_ms, .. } => *took_ms,
            _ => None,
        })
        .sum();
    let secs = took.filter(|_| !thinking).map(|ms| (ms as f64 / 1000.0).round() as i64);
    let open = crate::disclosure::is_open(s, &key, thinking && s.timeline_detail().expanded(Category::Thinking));
    reasoning_at::<S>(s, p, &key, &parts, secs, thinking, open, fade, sticky).key(key)
}

pub fn events<S: TimelineHost>(s: &S, p: &Pal, session: &str, key: &str, steps: &[Step]) -> El {
    let open = s.expanded().contains(key);
    let list: Vec<events::Event> = steps.iter().filter_map(activity::step_event).collect();
    event_row::view(
        s,
        p,
        session,
        key,
        &list,
        open,
        crate::disclosure::toggle_group_with::<S>(key.to_owned(), list.len() as f32 * STEP_HINT),
        crate::disclosure::collapse_group::<S>(key.to_owned()),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn block_row<S: TimelineHost>(
    s: &S,
    p: &Pal,
    session: &str,
    blocks: &[super::Block<'_>],
    block: usize,
    turn: std::ops::Range<usize>,
    live: bool,
    fade: f32,
    pt: f32,
    flat: bool,
) -> El {
    let placement = super::script_output_for_blocks(blocks, flat);
    match blocks.get(block) {
        Some(super::Block::Group { key, steps, at }) => group(s, p, session, key, steps, at, turn, live, fade, &placement.after_changes).pt(pt),
        Some(super::Block::Events { key, steps }) => events(s, p, session, key, steps).pt(pt),
        Some(super::Block::Subagent { step, .. }) => subagent(s, p, session, step).pt(pt),
        Some(super::Block::Question { id, status, input, metadata }) => crate::question_row::view(s, p, session, id, status, input, metadata).pt(pt),
        Some(super::Block::Thought { steps, live: thinking, .. }) => {
            let foot = thought_foot(s, live, live && *thinking, steps);
            thoughts(s, p, steps, live, live && *thinking, fade).pt(pt).pb((TRIGGER_INSET - foot).max(0.0))
        }
        Some(super::Block::Calls { kind, steps, .. }) => {
            let after = *kind == Calls::One
                && steps.first().and_then(Step::tool_ref).is_some_and(|t| placement.after_changes.contains(t.id));
            let foot = calls_foot(s, session, live, *kind, steps, after, &placement.output_after);
            calls(s, p, session, *kind, steps, live, after, &placement.output_after).pt(pt).pb((TRIGGER_INSET - foot).max(0.0))
        }
        _ => col(),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn calls<S: TimelineHost>(
    s: &S,
    p: &Pal,
    session: &str,
    kind: Calls,
    steps: &[Step],
    live: bool,
    after_changes: bool,
    output_after: &std::collections::HashMap<String, (&str, String)>,
) -> El {
    let cx = crate::tools::Ctx { session, live, sticky: crate::style::sticky_top() };
    if kind == Calls::Files {
        return file_runs(s, p, cx, steps, output_after);
    }
    let calls: Vec<crate::tools::Call> = steps.iter().filter_map(call).collect();
    let Some(first) = calls.first() else { return col() };
    match kind {
        Calls::Reads => crate::tools::cached(s, p, cx, &calls, || crate::tools::read_group(s, p, cx, &calls)).key(format!("reads-{}", first.id)),
        Calls::Files => col(),
        Calls::One => {
            let files = steps[0].tool_ref().map_or(&[][..], |t| t.files);
            col().key(format!("step-{}", first.id)).w_full().child(crate::tools::view_with(s, p, cx, first, after_changes))
                .children(crate::images::gallery(s, p, &format!("step-images-{}", first.id), files, false, 0.0, None).map(|g| g.pt(SCRIPT_CHANGE_GAP)))
        }
    }
}

pub fn subagent<S: TimelineHost>(s: &S, p: &Pal, session: &str, step: &Step) -> El {
    activity::step_event(step).map_or_else(col, |e| event_row::subagent(s, p, session, &e))
}

fn file_key(st: &Step) -> String {
    match st {
        Step::Change { msg, script, index, .. } => crate::tools::script::change_id(msg, script, *index),
        st if st.tool_ref().is_some() => st.tool_ref().map_or_else(String::new, |t| t.id.to_owned()),
        _ => String::new(),
    }
}

fn file_runs_owned<S: TimelineHost>(
    s: &S,
    p: &Pal,
    cx: crate::tools::Ctx,
    steps: &[Step],
    output_after: &std::collections::HashMap<String, (String, String)>,
) -> El {
    let borrowed: std::collections::HashMap<String, (&str, String)> =
        output_after.iter().map(|(k, (sid, txt))| (k.clone(), (sid.as_str(), txt.clone()))).collect();
    file_runs(s, p, cx, steps, &borrowed)
}

fn file_runs<S: TimelineHost>(
    s: &S,
    p: &Pal,
    cx: crate::tools::Ctx,
    steps: &[Step],
    output_after: &std::collections::HashMap<String, (&str, String)>,
) -> El {
    let Some(first) = steps.first() else { return col() };
    let mut out = col().key(format!("files-{}", file_key(first))).w_full().gap(crate::tools::script::CARD_GAP);
    let mut i = 0;
    while i < steps.len() {
        let changes = script_change(&steps[i]);
        let n = steps[i..].iter().take_while(|st| script_change(st) == changes).count();
        let run = &steps[i..i + n];
        out = out.child(if changes {
            let list: Vec<(&str, &str, usize, &serde_json::Value)> = run.iter().filter_map(|st| match st {
                Step::Change { msg, script, index, file } => Some((*msg, *script, *index, *file)),
                _ => None,
            }).collect();
            crate::tools::script::changes(s, p, cx, &list, output_after).key(format!("run-{}", file_key(&run[0])))
        } else {
            let calls: Vec<crate::tools::Call> = run.iter().filter_map(call).collect();
            col().key(format!("run-{}", file_key(&run[0]))).w_full().child(crate::tools::cached(s, p, cx, &calls, || crate::tools::file_group(s, p, cx, &calls)))
        });
        i += n;
    }
    out
}