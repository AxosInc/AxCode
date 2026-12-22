
use opencode_kit::model::{Assistant, CompactionStatus, Message, Tokens, Transcript};

pub fn last_with_usage<'a>(t: &'a Transcript, boundary: Option<&str>, held: impl Fn(&str) -> bool) -> Option<(&'a Assistant, &'a Tokens)> {
    at(t, last_with_usage_at(t, boundary, held)?)
}

pub fn at(t: &Transcript, i: usize) -> Option<(&Assistant, &Tokens)> {
    match t.messages.get(i)? {
        Message::Assistant(a) => a.tokens.as_ref().map(|tokens| (a, tokens)),
        _ => None,
    }
}

pub fn last_with_usage_at(t: &Transcript, boundary: Option<&str>, held: impl Fn(&str) -> bool) -> Option<usize> {
    let end = match boundary {
        Some(b) => t.messages.iter().position(|m| m.id() == b && held(b))?,
        None => t.messages.len(),
    };
    for (i, m) in t.messages[..end].iter().enumerate().rev() {
        match m {
            Message::Compaction(c) if c.status == CompactionStatus::Completed && held(&c.id) => return None,
            Message::Assistant(a) if a.tokens.is_some() && held(&a.id) => return Some(i),
            _ => {}
        }
    }
    None
}