
use opencode_kit::model::{Message, Part, Transcript};

use super::{RowContent, RowSpec};
use crate::turns::{self, Block};

pub const S: f32 = 16.0;
pub const M: f32 = 20.0;
pub const L: f32 = 32.0;
pub const NOTICE_PT: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Who {
    User,
    Agent,
    Event,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Item {
    Prose,
    Line,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edges {
    who: Who,
    item: Item,
    top: f32,
    bottom: f32,
    reports: bool,
    assistant_part: bool,
    execute_id: u64,
    changes_script_id: u64,
}

const fn edges(who: Who, item: Item, inset: f32) -> Edges {
    Edges { who, item, top: inset, bottom: inset, reports: false, assistant_part: false, execute_id: 0, changes_script_id: 0 }
}

fn script_tag(id: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    id.hash(&mut h);
    h.finish().max(1)
}

pub(super) const LINE_INSET: f32 = 6.0;
fn line_insets(md: rune::TextStyle) -> (f32, f32) {
    let s = crate::scroller::device_scale();
    let line = (md.line_px() * s * 64.0).round() / 64.0;
    let text = (md.size * s * 1984.0 / 2048.0).round() + (md.size * s * 494.0 / 2048.0).round();
    let over = ((line - text) / 2.0).floor();
    (over / s, (line - text - over) / s)
}

pub(crate) fn prose_insets() -> (f32, f32) {
    line_insets(crate::style::md_font(true))
}

fn atx_heading(line: &str) -> Option<rune::TextStyle> {
    let s = line.trim_start_matches(' ');
    if line.len() - s.len() > 3 { return None; }
    let n = s.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&n) { return None; }
    let rest = &s[n..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) { return None; }
    Some(crate::style::md_headings()[(n - 1).min(3)])
}

pub(crate) fn prose_top_inset(body: &str) -> f32 {
    let first = body.trim().lines().next().unwrap_or("");
    if first.starts_with("```") || first.starts_with("~~~") { 0.0 } else { line_insets(atx_heading(first).unwrap_or_else(|| crate::style::md_font(true))).0 }
}

pub(crate) fn prose_bottom_trim(body: &str) -> f32 {
    let trimmed = body.trim();
    let last = trimmed.lines().next_back().unwrap_or("").trim();
    if last.is_empty()
        || last.ends_with("```")
        || last.ends_with("~~~")
        || last.starts_with('|')
        || matches!(last, "---" | "***" | "___")
        || (last.starts_with("![") && last.ends_with(')'))
    {
        return 0.0;
    }
    let mut open_fence: Option<u8> = None;
    for line in trimmed.lines() {
        let l = line.trim_start();
        if let Some(mark) = open_fence {
            if (mark == b'`' && l.starts_with("```")) || (mark == b'~' && l.starts_with("~~~")) {
                open_fence = None;
            }
        } else if l.starts_with("```") {
            open_fence = Some(b'`');
        } else if l.starts_with("~~~") {
            open_fence = Some(b'~');
        }
    }
    if open_fence.is_some() {
        return 0.0;
    }
    line_insets(atx_heading(last).unwrap_or_else(|| crate::style::md_font(true))).1
}

fn prose(body: &str) -> Edges {
    Edges { top: prose_top_inset(body), ..edges(Who::Agent, Item::Prose, 0.0) }
}



pub fn block_edges(b: &Block) -> Edges {
    match b {
        Block::Text { body, .. } => prose(body),
        Block::Events { steps, .. } => Edges {
            reports: steps.iter().all(|s| matches!(s, turns::Step::Notice(_))),
            assistant_part: true,
            ..edges(Who::Agent, Item::Line, LINE_INSET)
        },
        Block::Subagent { .. } | Block::Group { .. } | Block::Thought { .. } => Edges { assistant_part: true, ..edges(Who::Agent, Item::Line, LINE_INSET) },
        Block::Calls { kind, steps, .. } => {
            let top = if *kind == turns::Calls::Files && turns::file_run_head_is_card(steps) { 0.0 } else { LINE_INSET };
            let execute_id = if *kind == turns::Calls::One {
                steps.first().and_then(turns::Step::tool_ref).filter(|t| t.name == "execute").map_or(0, |t| script_tag(t.id))
            } else {
                0
            };
            let changes_script_id = if *kind == turns::Calls::Files {
                match steps.first() {
                    Some(turns::Step::Change { script, .. }) => script_tag(script),
                    _ => 0,
                }
            } else {
                0
            };
            Edges {
                top,
                assistant_part: true,
                execute_id,
                changes_script_id,
                ..edges(Who::Agent, Item::Line, LINE_INSET)
            }
        }
        Block::Question { .. } => Edges { assistant_part: true, ..edges(Who::Agent, Item::Line, LINE_INSET) },
    }
}

fn edges_of(t: &Transcript, row: &RowContent) -> Option<Edges> {
    Some(match row {
        RowContent::User { .. } | RowContent::Pending { .. } => edges(Who::User, Item::Line, 0.0),
        RowContent::Notice { message, .. } => match &t.messages[*message] {
            Message::Notice(n) if crate::turn_errors::is_divider(n) => return None,
            Message::Notice(n) if matches!(n.kind, opencode_kit::model::NoticeKind::Finished(ref f) if f.subagent) => Edges { assistant_part: true, ..edges(Who::Agent, Item::Line, LINE_INSET) },
            Message::Notice(n) if matches!(n.kind, opencode_kit::model::NoticeKind::Finished(_)) => Edges { reports: true, assistant_part: true, ..edges(Who::Agent, Item::Line, LINE_INSET) },
            _ => edges(Who::Event, Item::Line, 0.0),
        },
        RowContent::PendingNotice(_, subagent, _) => {
            if *subagent {
                Edges { assistant_part: true, ..edges(Who::Agent, Item::Line, LINE_INSET) }
            } else {
                Edges { reports: true, assistant_part: true, ..edges(Who::Agent, Item::Line, LINE_INSET) }
            }
        },
        RowContent::Error { .. } => edges(Who::Agent, Item::Line, 0.0),
        RowContent::TurnText { message, part, .. } => match &t.messages[*message] {
            Message::Assistant(a) => match a.parts.get(*part) {
                Some(Part::Text { text }) => prose(text),
                _ => prose(""),
            },
            _ => prose(""),
        },
        RowContent::Turn { edges, .. } => *edges,
        RowContent::ToolImages { .. } => Edges { top: 0.0, bottom: 8.0, assistant_part: true, ..edges(Who::Agent, Item::Line, 0.0) },
        RowContent::TurnFooter { .. } => edges(Who::Agent, Item::Prose, 0.0),
        _ => return None,
    })
}

fn gap(above: Edges, below: Edges) -> f32 {
    if below.reports || above.who != below.who || below.who == Who::User {
        L
    } else if above.item == below.item {
        let before_own_changes = above.execute_id != 0 && above.execute_id == below.changes_script_id;
        if above.assistant_part && !before_own_changes { M } else { S }
    } else {
        M
    }
}

pub(super) fn space(t: &Transcript, out: &mut [RowSpec]) {
    space_at(t, out, 0..out.len());
}

pub(super) fn space_at(t: &Transcript, out: &mut [RowSpec], at: std::ops::Range<usize>) {
    let mut above: Option<(usize, Option<Edges>)> = out[..at.start.min(out.len())].iter().enumerate().next_back().map(|(i, r)| (i, edges_of(t, &r.content)));
    let end = at.end.min(out.len());
    for i in at.start.min(end)..end {
        let here = edges_of(t, &out[i].content);
        let Some((up, prev)) = above.replace((i, here)) else { continue };
        if let (Some(prev), Some(h)) = (prev, here) {
            let room = (gap(prev, h) - prev.bottom - h.top).max(0.0);
            match &mut out[i].content {
                RowContent::User { top, .. } | RowContent::Pending { top, .. } => if prev.who != Who::User && room > 0.0 { *top = room },
                RowContent::Notice { pt, .. } | RowContent::PendingNotice(_, _, pt) => *pt = room,
                RowContent::Error { pt, .. } | RowContent::TurnText { pt, .. } | RowContent::Turn { pt, .. } => *pt = room,
                _ => {}
            }
        }
        let prompt = matches!(out[i].content, RowContent::User { .. } | RowContent::Pending { .. } | RowContent::UserImages { .. });
        let after_active_tail = matches!(out[up].content, RowContent::TurnTail { .. });
        match top_of(&mut out[i].content) {
            Some(room) if prompt && after_active_tail => *room = 0.0,
            Some(room) if prompt => out[up].under = std::mem::take(room).round(),
            Some(room) => *room = room.round(),
            None => {}
        }
    }
}

pub(super) fn top_of(row: &mut RowContent) -> Option<&mut f32> {
    match row {
        RowContent::User { top, .. } | RowContent::Pending { top, .. } => Some(top),
        RowContent::Notice { pt, .. } | RowContent::PendingNotice(_, _, pt) => Some(pt),
        RowContent::Error { pt, .. } | RowContent::TurnText { pt, .. } | RowContent::Turn { pt, .. } => Some(pt),
        RowContent::UserImages { pt, .. } | RowContent::TurnDiff { pt, .. } => Some(pt),
        _ => None,
    }
}

pub(super) fn tail_extra(_t: &Transcript, _rows: &[RowSpec]) -> f32 {
    0.0
}