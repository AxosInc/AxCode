
mod labels;
pub mod codemode;
mod view;

pub use codemode::{script_output_for_blocks, script_output_for_steps};
pub use view::{block_row, calls, events as events_row, file_run_head_is_card, group, group_disclosure_key, subagent as subagent_row, thoughts};

use opencode_kit::model::{Assistant, Attachment, Notice, Part, ToolStatus};

use crate::activity::{events, rules};
use crate::detail::{Category, Detail, Placement};

#[derive(Clone, Copy, Debug)]
pub enum Entry<'a> {
    Step(&'a Assistant),
    Notice(&'a Notice),
    Skip,
    Idle,
}

#[derive(Clone, Copy)]
pub struct ToolRef<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub title: &'a str,
    pub status: &'a ToolStatus,
    pub files: &'a [Attachment],
    pub input: &'a serde_json::Value,
    pub metadata: &'a serde_json::Value,
}

#[derive(Debug)]
pub enum Step<'a> {
    Thought { msg: &'a str, index: usize, body: &'a str, secs: Option<i64>, took_ms: Option<i64>, started: i64 },
    Tool { id: &'a str, name: &'a str, title: &'a str, status: &'a ToolStatus, files: &'a [Attachment], input: &'a serde_json::Value, metadata: &'a serde_json::Value },
    Synthetic(Box<codemode::SyntheticTool>),
    Notice(&'a Notice),
    Text { body: &'a str },
    Change { msg: &'a str, script: &'a str, index: usize, file: &'a serde_json::Value },
}

impl<'a> Step<'a> {
    fn thought(msg: &'a str, index: usize, body: &'a str, started: i64, completed: Option<i64>) -> Self {
        let took_ms = completed.filter(|_| started > 0).map(|c| (c - started).max(0));
        let secs = took_ms.map(|ms| (ms as f64 / 1000.0).round() as i64);
        Step::Thought { msg, index, body, secs, took_ms, started }
    }

    pub fn tool_ref(&self) -> Option<ToolRef<'_>> {
        match self {
            Step::Tool { id, name, title, status, files, input, metadata } => Some(ToolRef { id, name, title, status, files, input, metadata }),
            Step::Synthetic(s) => Some(ToolRef { id: &s.id, name: &s.name, title: "", status: &s.status, files: &s.files, input: &s.input, metadata: &s.metadata }),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Calls {
    One,
    Reads,
    Files,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocKind {
    Direct,
    Notice,
    Thought(u32),
    Change(u32),
    FlattenedCall(u32),
    FlattenedError,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loc {
    pub entry: u32,
    pub part: u32,
    pub kind: LocKind,
}

impl Loc {
    pub fn step<'a>(self, messages: &'a [opencode_kit::model::Message], script_diffs: bool) -> Option<Step<'a>> {
        use opencode_kit::model::Message;
        let m = messages.get(self.entry as usize)?;
        if self.kind == LocKind::Notice {
            return match m {
                Message::Notice(n) => Some(Step::Notice(n)),
                _ => None,
            };
        }
        let a = match m {
            Message::Assistant(a) => a,
            Message::Note { step, .. } => &**step,
            _ => return None,
        };
        Some(match (a.parts.get(self.part as usize)?, self.kind) {
            (Part::Text { text }, _) => Step::Text { body: text },
            (Part::Reasoning { text, started, completed }, LocKind::Thought(n)) => Step::thought(&a.id, n as usize, text, *started, *completed),
            (Part::Tool { id, status, name, metadata, .. }, LocKind::Change(idx)) => {
                Step::Change { msg: &a.id, script: id, index: idx as usize, file: rules::script_change_at(name, status, metadata, idx as usize)? }
            }
            (Part::Tool { id, status, metadata, files, .. }, LocKind::FlattenedCall(idx)) => {
                Step::Synthetic(Box::new(codemode::resolve_execute_part(id, status, metadata, files, Some(idx), script_diffs)?))
            }
            (Part::Tool { id, status, metadata, files, .. }, LocKind::FlattenedError) => {
                Step::Synthetic(Box::new(codemode::resolve_execute_part(id, status, metadata, files, None, script_diffs)?))
            }
            (Part::Tool { id, name, title, status, input, files, metadata }, _) => Step::Tool { id, name, title, status, files, input, metadata },
            _ => return None,
        })
    }
}

#[derive(Debug)]
pub enum Block<'a> {
    Group { key: String, steps: Vec<Step<'a>>, at: Vec<Loc> },
    Text { key: String, body: &'a str, msg: usize, part: usize, live: bool },
    Events { key: String, steps: Vec<Step<'a>> },
    Subagent { key: String, step: Step<'a>, at: Loc },
    Question { id: &'a str, status: &'a ToolStatus, input: &'a serde_json::Value, metadata: &'a serde_json::Value },
    Thought { key: String, steps: Vec<Step<'a>>, live: bool },
    Calls { key: String, kind: Calls, steps: Vec<Step<'a>> },
}

fn all_thoughts(group: &[Step]) -> bool {
    !group.is_empty() && group.iter().all(|s| matches!(s, Step::Thought { .. }))
}

fn all_notices(group: &[Step]) -> bool {
    !group.is_empty() && group.iter().all(|s| matches!(s, Step::Notice(_)))
}

pub fn notice_row_key(n: &Notice, detail: &Detail) -> String {
    match events::notice_event(n) {
        Some(ev) if ev.kind == events::Kind::Subagent => format!("a-{}", n.id),
        Some(_) => format!("c-ev-{}", n.id),
        None if crate::detail::notice_folds(n, detail) => format!("c-{}", n.id),
        None => format!("n-{}", n.id),
    }
}

fn take_tail<'a>(out: &mut Vec<Block<'a>>, group: &mut Vec<Step<'a>>, at: &mut Vec<Loc>, key: &mut Option<String>) -> (Vec<Step<'a>>, Option<String>) {
    if group.is_empty() {
        if !matches!(out.last(), Some(Block::Thought { live: false, .. })) {
            return (Vec::new(), key.take());
        }
        return match out.pop() {
            Some(Block::Thought { key: k, steps, .. }) => (steps, Some(k)),
            _ => (Vec::new(), key.take()),
        };
    }
    let from = group.iter().rposition(|s| !matches!(s, Step::Thought { .. })).map_or(0, |i| i + 1);
    at.truncate(from);
    let tail = group.split_off(from);
    let kept = if from == 0 { key.take() } else { None };
    (tail, kept)
}

pub fn live_thinking_shows(detail: &Detail) -> bool {
    detail.placement(Category::Thinking) != Placement::Hidden
}

pub fn ends_in_thought(messages: &[opencode_kit::model::Message]) -> bool {
    use opencode_kit::model::{Message, NoticeKind};
    for m in messages.iter().rev() {
        let a = match m {
            Message::Assistant(a) => a,
            Message::Notice(n) if n.kind == NoticeKind::Idle => continue,
            _ => return false,
        };
        for part in a.parts.iter().rev() {
            match part {
                Part::Text { text } if text.trim().is_empty() => {}
                Part::Reasoning { .. } => return true,
                Part::Tool { name, input, status, metadata, .. } if rules::rule(name, input).hidden || (rules::stopped(status, metadata) && input.as_object().is_none_or(|o| o.is_empty())) => {}
                _ => return false,
            }
        }
    }
    false
}

fn thought_row_key(steps: &[Step]) -> String {
    match steps.first() {
        Some(Step::Thought { msg, index, .. }) => format!("th-{msg}-{index}"),
        _ => String::from("th-"),
    }
}

pub fn fold<'a>(steps: &[&'a Assistant], live: bool) -> Vec<Block<'a>> {
    let entries: Vec<Entry<'a>> = steps.iter().map(|a| Entry::Step(a)).collect();
    fold_with(&entries, live, &Detail::default())
}

fn events_of_notices(steps: &[Step]) -> bool {
    steps.iter().all(|s| matches!(s, Step::Notice(_)))
}

fn launched(group: &[Step], e: &events::Event) -> bool {
    let Some(key) = events::work_key(e) else { return false };
    group.iter().any(|st| st.tool_ref().is_some() && crate::activity::label::step_event(st).is_some_and(|l| events::work_key(&l) == Some(key)))
}

pub fn fold_with<'a>(entries: &[Entry<'a>], live: bool, detail: &Detail) -> Vec<Block<'a>> {
    fold_with_flags(entries, live, detail, false, false)
}

pub fn fold_with_flags<'a>(
    entries: &[Entry<'a>],
    live: bool,
    detail: &Detail,
    script_diffs: bool,
    flatten_code_mode: bool,
) -> Vec<Block<'a>> {
    let execute_block = script_diffs && !flatten_code_mode;
    let commentary = commentary(entries, !live);
    let mut out: Vec<Block<'a>> = Vec::new();
    let mut group: Vec<Step<'a>> = Vec::new();
    let mut at: Vec<Loc> = Vec::new();
    let mut key: Option<String> = None;
    let flush = |out: &mut Vec<Block<'a>>, group: &mut Vec<Step<'a>>, at: &mut Vec<Loc>, key: &mut Option<String>| {
        let seeded = key.take();
        if !group.is_empty() {
            out.push(Block::Group { key: seeded.unwrap_or_else(|| String::from("c-")), steps: std::mem::take(group), at: std::mem::take(at) });
        }
    };
    let push_event = |out: &mut Vec<Block<'a>>, key: String, step: Step<'a>| {
        let notice = matches!(step, Step::Notice(_));
        match out.last_mut() {
            Some(Block::Events { steps, .. }) if events_of_notices(steps) == notice => steps.push(step),
            _ => out.push(Block::Events { key, steps: vec![step] }),
        }
    };
    let last = entries.iter().rposition(|e| matches!(e, Entry::Step(_)));
    for (mi, e) in entries.iter().enumerate() {
        let a = match e {
            Entry::Notice(n) => {
                if let Some(ev) = events::notice_event(n) {
                    if ev.kind == events::Kind::Subagent {
                        flush(&mut out, &mut group, &mut at, &mut key);
                        out.push(Block::Subagent { key: notice_row_key(n, detail), step: Step::Notice(n), at: Loc { entry: mi as u32, part: 0, kind: LocKind::Notice } });
                    } else if !ev.failed && launched(&group, &ev) {
                        group.push(Step::Notice(n));
                        at.push(Loc { entry: mi as u32, part: 0, kind: LocKind::Notice });
                    } else {
                        flush(&mut out, &mut group, &mut at, &mut key);
                        push_event(&mut out, notice_row_key(n, detail), Step::Notice(n));
                    }
                    continue;
                }
                if all_thoughts(&group) {
                    flush(&mut out, &mut group, &mut at, &mut key);
                }
                if group.is_empty() {
                    key = Some(format!("c-{}", n.id));
                }
                group.push(Step::Notice(n));
                at.push(Loc { entry: mi as u32, part: 0, kind: LocKind::Notice });
                continue;
            }
            Entry::Skip | Entry::Idle => continue,
            Entry::Step(a) => *a,
        };
        let live_msg = live && Some(mi) == last;
        let (mut texts, mut thoughts) = (0, 0);
        for (pi, part) in a.parts.iter().enumerate() {
            let is_last = live_msg && pi + 1 == a.parts.len();
            let fold_in = |group: &mut Vec<Step<'a>>, at: &mut Vec<Loc>, key: &mut Option<String>, first: &dyn Fn() -> String, step: Step<'a>, kind: LocKind| {
                if key.is_none() {
                    *key = Some(first());
                }
                group.push(step);
                at.push(Loc { entry: mi as u32, part: pi as u32, kind });
            };
            match part {
                Part::Text { text } => {
                    let n = texts;
                    texts += 1;
                    if text.trim().is_empty() {
                        continue;
                    }
                    let placement = if commentary.binary_search(&(mi, pi)).is_ok() { detail.placement(Category::Commentary) } else { Placement::Separate };
                    match placement {
                        Placement::Hidden => {}
                        Placement::Grouped => fold_in(&mut group, &mut at, &mut key, &|| format!("c-{}-t{n}", a.id), Step::Text { body: text }, LocKind::Direct),
                        Placement::Separate => {
                            flush(&mut out, &mut group, &mut at, &mut key);
                            out.push(Block::Text { key: format!("t-{}-{n}", a.id), body: text, msg: mi, part: pi, live: is_last });
                        }
                    }
                }
                Part::Reasoning { text, started, completed } => {
                    let n = thoughts;
                    thoughts += 1;
                    if detail.placement(Category::Thinking) == Placement::Hidden {
                        continue;
                    }
                    let step = Step::thought(&a.id, n, text, *started, *completed);
                    let grouped = detail.placement(Category::Thinking) == Placement::Grouped;
                    if is_last && (completed.is_none() || text.trim().is_empty()) {
                        if grouped {
                            if all_notices(&group) {
                                flush(&mut out, &mut group, &mut at, &mut key);
                            }
                            if group.is_empty() && key.is_none() {
                                key = Some(format!("c-{}-{n}", a.id));
                            }
                            if !text.trim().is_empty() {
                                fold_in(&mut group, &mut at, &mut key, &|| format!("c-{}-{n}", a.id), step, LocKind::Thought(n as u32));
                            }
                            continue;
                        }
                        let (mut steps, _kept) = take_tail(&mut out, &mut group, &mut at, &mut key);
                        flush(&mut out, &mut group, &mut at, &mut key);
                        steps.push(step);
                        let key = thought_row_key(&steps);
                        out.push(Block::Thought { key, steps, live: true });
                        continue;
                    }
                    if text.trim().is_empty() {
                        if grouped && group.is_empty() && key.is_none() {
                            key = Some(format!("c-{}-{n}", a.id));
                        }
                        continue;
                    }
                    match detail.placement(Category::Thinking) {
                        Placement::Grouped => {
                            if all_notices(&group) {
                                flush(&mut out, &mut group, &mut at, &mut key);
                            }
                            fold_in(&mut group, &mut at, &mut key, &|| format!("c-{}-{n}", a.id), step, LocKind::Thought(n as u32))
                        }
                        _ if group.is_empty() && matches!(out.last(), Some(Block::Thought { live: false, .. })) => {
                            if let Some(Block::Thought { steps, .. }) = out.last_mut() {
                                steps.push(step);
                            }
                        }
                        _ => {
                            flush(&mut out, &mut group, &mut at, &mut key);
                            out.push(Block::Thought { key: format!("th-{}-{n}", a.id), steps: vec![step], live: false });
                        }
                    }
                }
                Part::Tool { id, name, title, status, input, files, metadata } => {
                    if name == "execute" && let Some(flat_parts) = codemode::flatten_execute_parts(id, status, metadata, files, script_diffs, execute_block) {
                        let (calls, errors): (Vec<_>, Vec<_>) = flat_parts.into_iter().partition(|p| !p.id.ends_with(":error"));
                        for p in calls {
                            let loc_kind = p.id.rsplit(":call:").next().and_then(|s| s.parse::<u32>().ok()).map_or(LocKind::Direct, LocKind::FlattenedCall);
                            place_tool(&mut out, &mut group, &mut at, &mut key, detail, (mi, pi), Step::Synthetic(Box::new(p)), loc_kind);
                        }
                        if script_diffs {
                            place_changes(&mut out, &mut group, &mut at, &mut key, detail, (mi, pi), (&a.id, id, name, status, metadata));
                        }
                        for p in errors {
                            place_tool(&mut out, &mut group, &mut at, &mut key, detail, (mi, pi), Step::Synthetic(Box::new(p)), LocKind::FlattenedError);
                        }
                        continue;
                    }
                    let rule = rules::rule(name, input);
                    let empty = input.as_object().is_none_or(|o| o.is_empty());
                    if rule.hidden {
                        continue;
                    }
                    if rules::stopped(status, metadata) && empty {
                        if script_diffs {
                            place_changes(&mut out, &mut group, &mut at, &mut key, detail, (mi, pi), (&a.id, id, name, status, metadata));
                        }
                        continue;
                    }
                    if rule.alone {
                        if !matches!(status, ToolStatus::Pending | ToolStatus::Running) {
                            flush(&mut out, &mut group, &mut at, &mut key);
                            out.push(Block::Question { id, status, input, metadata });
                        }
                        continue;
                    }
                    let step = Step::Tool { id, name, title, status, files, input, metadata };
                    place_tool(&mut out, &mut group, &mut at, &mut key, detail, (mi, pi), step, LocKind::Direct);
                    if script_diffs {
                        place_changes(&mut out, &mut group, &mut at, &mut key, detail, (mi, pi), (&a.id, id, name, status, metadata));
                    }
                }
            }
        }
    }
    let separate_live = live && detail.placement(Category::Thinking) == Placement::Separate;
    let (tail, _kept) = if separate_live { take_tail(&mut out, &mut group, &mut at, &mut key) } else { (Vec::new(), None) };
    if live && detail.placement(Category::Thinking) == Placement::Grouped && all_thoughts(&group) {
        group.clear();
        at.clear();
        key = None;
    }
    flush(&mut out, &mut group, &mut at, &mut key);
    if !tail.is_empty() {
        let key = thought_row_key(&tail);
        out.push(Block::Thought { key, steps: tail, live: true });
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn place_tool<'a>(
    out: &mut Vec<Block<'a>>,
    group: &mut Vec<Step<'a>>,
    at: &mut Vec<Loc>,
    key: &mut Option<String>,
    detail: &Detail,
    (mi, pi): (usize, usize),
    step: Step<'a>,
    loc_kind: LocKind,
) {
    let Some(t) = step.tool_ref() else { return };
    let rule = rules::rule(t.name, t.input);
    if rule.hidden {
        return;
    }
    let id = t.id.to_owned();
    let failed = rules::failed(t.name, t.status, t.metadata);
    let placement = detail.placement(rule.category);
    let flush = |out: &mut Vec<Block<'a>>, group: &mut Vec<Step<'a>>, at: &mut Vec<Loc>, key: &mut Option<String>| {
        let seeded = key.take();
        if !group.is_empty() {
            out.push(Block::Group { key: seeded.unwrap_or_else(|| String::from("c-")), steps: std::mem::take(group), at: std::mem::take(at) });
        }
    };
    if rule.category == Category::Subagents {
        if placement != Placement::Hidden {
            flush(out, group, at, key);
            out.push(Block::Subagent { key: format!("a-{id}"), step, at: Loc { entry: mi as u32, part: pi as u32, kind: loc_kind } });
        }
        return;
    }
    match placement {
        Placement::Hidden => {}
        Placement::Grouped if rule.layout != rules::Layout::Event || !failed => {
            if key.is_none() {
                *key = Some(format!("c-{id}"));
            }
            group.push(step);
            at.push(Loc { entry: mi as u32, part: pi as u32, kind: loc_kind });
        }
        _ if rule.layout == rules::Layout::Event => {
            flush(out, group, at, key);
            let notice = matches!(step, Step::Notice(_));
            match out.last_mut() {
                Some(Block::Events { steps, .. }) if events_of_notices(steps) == notice => steps.push(step),
                _ => out.push(Block::Events { key: format!("c-ev-{id}"), steps: vec![step] }),
            }
        }
        _ => {
            flush(out, group, at, key);
            let kind = if grouped_read(&step) {
                Calls::Reads
            } else if !failed && file_tool(&step) {
                Calls::Files
            } else {
                Calls::One
            };
            match out.last_mut() {
                Some(Block::Calls { kind: k, steps, .. }) if *k == kind && kind != Calls::One => steps.push(step),
                _ => out.push(Block::Calls { key: format!("p-{id}"), kind, steps: vec![step] }),
            }
        }
    }
}

#[allow(clippy::type_complexity)]
fn place_changes<'a>(
    out: &mut Vec<Block<'a>>,
    group: &mut Vec<Step<'a>>,
    at: &mut Vec<Loc>,
    key: &mut Option<String>,
    detail: &Detail,
    (mi, pi): (usize, usize),
    (msg, id, name, status, metadata): (&'a str, &'a str, &str, &ToolStatus, &'a serde_json::Value),
) {
    let placement = detail.placement(Category::Edit);
    if placement == Placement::Hidden {
        return;
    }
    for (k, file) in rules::script_changes(name, status, metadata) {
        let step = Step::Change { msg, script: id, index: k, file };
        if placement == Placement::Grouped {
            if group.is_empty() {
                *key = Some(format!("c-{msg}-{id}-f{k}"));
            }
            group.push(step);
            at.push(Loc { entry: mi as u32, part: pi as u32, kind: LocKind::Change(k as u32) });
            continue;
        }
        if !group.is_empty() {
            let key = key.take().unwrap_or_else(|| String::from("c-"));
            out.push(Block::Group { key, steps: std::mem::take(group), at: std::mem::take(at) });
        }
        match out.last_mut() {
            Some(Block::Calls { kind: Calls::Files, steps, .. }) => steps.push(step),
            _ => out.push(Block::Calls { key: format!("p-{msg}-{id}-f{k}"), kind: Calls::Files, steps: vec![step] }),
        }
    }
}

fn commentary(entries: &[Entry], settled: bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    for (i, e) in entries.iter().enumerate() {
        if matches!(e, Entry::Idle) {
            run_commentary(entries, from..i, true, &mut out);
            from = i + 1;
        }
    }
    run_commentary(entries, from..entries.len(), settled, &mut out);
    out
}

fn run_commentary(entries: &[Entry], run: std::ops::Range<usize>, settled: bool, out: &mut Vec<(usize, usize)>) {
    use opencode_kit::model::TextPhase;
    let parts = || entries[run.clone()].iter().zip(run.clone()).flat_map(|(e, mi)| {
        let step = match e {
            Entry::Step(a) => Some(*a),
            Entry::Notice(_) | Entry::Skip | Entry::Idle => None,
        };
        step.into_iter().flat_map(move |a| a.parts.iter().enumerate().map(move |(pi, p)| ((mi, pi), p, a.text_phase(pi))))
    });
    let last_tool = parts().rfind(|(_, p, _)| matches!(p, Part::Tool { .. })).map(|(at, _, _)| at);
    let start = out.len();
    for (at, p, phase) in parts() {
        if !matches!(p, Part::Text { .. }) {
            continue;
        }
        let is_commentary = phase == Some(TextPhase::Commentary)
            || (phase != Some(TextPhase::FinalAnswer) && last_tool.is_some_and(|lt| at < lt));
        if is_commentary {
            out.push(at);
        }
    }
    if start == out.len() {
        return;
    }
    let slice = &out[start..];
    let has_answer = parts().any(|(at, p, _)| {
        matches!(p, Part::Text { text } if !text.trim().is_empty()) && slice.binary_search(&at).is_err()
    });
    if settled && !has_answer {
        let last_visible = parts().rfind(|(_, p, _)| matches!(p, Part::Text { text } if !text.trim().is_empty())).map(|(at, _, _)| at);
        if let Some(answer) = last_visible
            && let Some(i) = out[start..].iter().position(|t| *t == answer)
        {
            out.remove(start + i);
        }
    }
}

pub fn tool_title(name: &str) -> &str {
    use opencode_i18n::t;
    match name {
        "read" => t!("ui.tool.read"),
        "list" => t!("ui.tool.list"),
        "glob" => t!("ui.tool.glob"),
        "grep" => t!("ui.tool.grep"),
        "browser" => t!("ui.tool.browser"),
        "webfetch" => t!("ui.tool.webfetch"),
        "websearch" => t!("ui.tool.websearch"),
        "subagent" | "task" => t!("ui.tool.agent.default"),
        "shell" | "bash" => t!("ui.tool.shell"),
        "execute" => t!("ui.tool.execute"),
        "edit" => t!("ui.messagePart.title.edit"),
        "write" => t!("ui.messagePart.title.write"),
        "patch" | "apply_patch" => t!("ui.tool.patch"),
        "question" => t!("ui.tool.questions"),
        "skill" => t!("ui.tool.skill"),
        _ => name,
    }
}

#[derive(Debug, PartialEq)]
pub struct Label {
    pub count: Option<usize>,
    pub title: String,
    pub before: String,
    pub between: String,
    pub after: String,
    pub text: String,
}

impl Label {
    pub fn text(&self) -> String {
        self.text.clone()
    }

    fn used(count: usize, title: String) -> Label {
        let text = opencode_i18n::plural!("ui.messagePart.tools.used", count, tools = title);
        let at = text.find(&title).unwrap_or(text.len());
        let before = text[..at].trim();
        let after = text.get(at + title.len()..).unwrap_or("").trim().to_owned();
        let digits = count.to_string();
        match before.find(&digits) {
            Some(n) => Label { count: Some(count), before: before[..n].trim().to_owned(), between: before[n + digits.len()..].trim().to_owned(), after, title, text },
            None => Label { count: None, before: before.to_owned(), between: String::new(), after, title, text },
        }
    }
}

pub fn label(steps: &[Step]) -> Label {
    let is_thought = |s: &Step| matches!(s, Step::Thought { .. });
    let thoughts = steps.iter().enumerate().filter(|(i, s)| is_thought(s) && !(*i > 0 && is_thought(&steps[i - 1]))).count();
    if thoughts == 0 {
        let updates = opencode_i18n::t!("ui.messagePart.context.updates");
        return Label { count: None, title: String::new(), before: updates.into(), between: String::new(), after: String::new(), text: updates.into() };
    }
    Label::used(thoughts, opencode_i18n::plural!("ui.messagePart.context.thought", thoughts))
}

pub fn elapsed(ms: i64) -> String {
    use opencode_i18n::{integer, t};
    let total = (ms / 1000).max(0);
    if total < 60 {
        return t!("ui.message.duration.seconds", count = integer(total));
    }
    if total < 3600 {
        return t!("ui.message.duration.minutesSeconds", minutes = integer(total / 60), seconds = integer(total % 60));
    }
    t!("ui.message.duration.hoursMinutes", hours = integer(total / 3600), minutes = integer(total / 60 % 60))
}

fn call<'a>(st: &'a Step<'a>) -> Option<crate::tools::Call<'a>> {
    let t = st.tool_ref()?;
    Some(crate::tools::Call { id: t.id, name: t.name, status: t.status, input: t.input, metadata: t.metadata })
}

fn grouped_read(st: &Step) -> bool {
    let Some(t) = st.tool_ref().filter(|t| t.name == "read") else { return false };
    let image = crate::images::shows(t.files) || crate::tools::path(t.input).is_some_and(|p| {
        let p = p.to_ascii_lowercase();
        [".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".avif", ".bmp", ".ico"].iter().any(|e| p.ends_with(e))
    });
    let loaded = t.metadata["loaded"].as_array().is_some_and(|a| a.iter().any(|v| v.is_string()));
    *t.status != ToolStatus::Error && !image && !loaded && codemode::repeat_count_of(t.metadata).is_none()
}


fn file_tool(st: &Step) -> bool {
    call(st).is_some_and(|c| crate::tools::is_file_tool(&c))
}

fn script_change(st: &Step) -> bool {
    matches!(st, Step::Change { .. })
}

fn file_like(st: &Step) -> bool {
    file_tool(st) || script_change(st)
}

fn named_skill(st: &Step) -> bool {
    st.tool_ref().is_some_and(|t| t.name == "skill" && *t.status != ToolStatus::Error && codemode::repeat_count_of(t.metadata).is_none())
        && call(st).is_some_and(|c| crate::tools::skill_name(&c).is_some())
}

