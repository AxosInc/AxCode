
use super::{Message, Notice, NoticeKind};

pub fn tokens_per_second(messages: &[Message], index: usize) -> Option<f64> {
    let end = (index + 1).min(messages.len());
    let start = input_index(messages, end, legacy(messages)).map_or(0, |i| i + 1);
    let mut steps = 0;
    let mut output = 0;
    let mut total = 0;
    for m in &messages[start.min(end)..end] {
        let Message::Assistant(a) = m else { continue };
        steps += 1;
        total += (a.streamed? - a.first_token.unwrap_or(a.created)).max(0);
        output += a.tokens.as_ref().map_or(0, |t| t.output + t.reasoning);
    }
    if steps == 0 || output == 0 || total <= 0 {
        return None;
    }
    Some(output as f64 / (total as f64 / 1000.0))
}

fn legacy(messages: &[Message]) -> bool {
    !messages.iter().any(idle)
}

fn input_index(messages: &[Message], end: usize, legacy: bool) -> Option<usize> {
    let mut found = None;
    for i in (0..end).rev() {
        let m = &messages[i];
        if idle(m) {
            return found.or(Some(i));
        }
        if !input(m) {
            continue;
        }
        if legacy {
            return Some(i);
        }
        found = Some(i);
    }
    found
}

fn idle(m: &Message) -> bool {
    matches!(m, Message::Notice(Notice { kind: NoticeKind::Idle, .. }))
}

fn input(m: &Message) -> bool {
    matches!(m, Message::User { .. } | Message::Notice(Notice { kind: NoticeKind::Restart | NoticeKind::Finished(_) | NoticeKind::Job { .. }, .. }))
}