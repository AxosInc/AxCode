
use opencode_kit::model::{self, Message, Part, ToolStatus};

use super::{AgentRowsHost, Run, State, answer, step_of, steps_in, steps_of};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub from: Option<i64>,
    pub next: Option<Option<i64>>,
}

pub fn calls_to<'a>(host: &'a dyn AgentRowsHost, parent: &str, child: &str) -> Vec<(&'a str, Option<i64>)> {
    let mut out = Vec::new();
    for m in host.transcript(parent).map_or(&[][..], |t| &t.messages[..]) {
        let Message::Assistant(a) = m else { continue };
        for p in &a.parts {
            if let Part::Tool { id, name, input, metadata, .. } = p
                && matches!(name.as_str(), "task" | "subagent")
                && model::subagent_session(input, metadata) == Some(child)
            {
                let began = model::tool_ran(metadata).or_else(|| host.agent_rows().called.get(id).copied());
                out.push((id.as_str(), began));
            }
        }
    }
    out
}

pub fn window(host: &dyn AgentRowsHost, parent: &str, call: &str, child: &str) -> Option<Window> {
    let calls = calls_to(host, parent, child);
    if calls.len() < 2 {
        return None;
    }
    let k = calls.iter().position(|c| c.0 == call)?;
    let created = host.session_info(child).map(|i| i.created).filter(|c| *c > 0);
    let from = if k == 0 { calls[0].1.or(created) } else { calls[k].1 };
    Some(Window { from, next: calls.get(k + 1).map(|c| c.1) })
}

pub fn earlier_run(host: &dyn AgentRowsHost, child: &str, w: &Window, next: &Option<i64>, status: &ToolStatus) -> Run {
    let to = *next;
    let inside = |t: i64| w.from.is_none_or(|f| t >= f) && to.is_none_or(|n| t < n);
    let ended = host
        .agent_rows()
        .ends
        .get(child)
        .and_then(|e| e.iter().find(|e| inside(e.0)).copied())
        .or_else(|| finished(host, child, w.from, to));
    let (state, end) = match ended {
        Some((at, true)) => (State::Failed, Some(at)),
        Some((at, false)) => (State::Done, Some(at)),
        None if *status == ToolStatus::Error => (State::Failed, None),
        None => (State::Steered, to),
    };
    let (steps, taken) = match steps_in(host, child, w.from, end.or(to)).filter(|s| !s.0.is_empty()) {
        Some(s) => s,
        None => (steps_of(host, child, w.from, end.or(to)).find_map(|a| a.parts.iter().rev().find_map(tool_step)).into_iter().collect(), 0),
    };
    let ms = w.from.zip(end).map(|(f, e)| (e - f).max(0));
    let result = (state == State::Done).then(|| answer(host, child, w.from, to)).flatten();
    Run { state, steps, taken, ms, result, error: None }
}

fn finished(host: &dyn AgentRowsHost, child: &str, from: Option<i64>, to: Option<i64>) -> Option<(i64, bool)> {
    let last = steps_of(host, child, from, to).next()?;
    let answered = last.parts.iter().any(|p| matches!(p, Part::Text { text } if !text.trim().is_empty()));
    let called = last.parts.iter().any(|p| matches!(p, Part::Tool { .. }));
    let at = last.completed.filter(|_| answered && !called && (from.is_some() || to.is_some()))?;
    Some((at, last.error.is_some()))
}

fn tool_step(p: &Part) -> Option<String> {
    match p {
        Part::Tool { name, input, .. } => Some(step_of(name, input)),
        _ => None,
    }
}