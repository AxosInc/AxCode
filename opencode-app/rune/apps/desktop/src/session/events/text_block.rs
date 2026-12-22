
use serde_json::Value;

use crate::App;

impl App {
    pub(super) fn opens_text_block(&self, sid: &str, data: &Value) -> bool {
        use opencode_kit::model::{Message, Part};
        let (Some(id), Some(delta)) = (data["assistantMessageID"].as_str(), data["delta"].as_str()) else { return false };
        let Some(t) = self.transcripts.get(sid) else { return false };
        let Some(Message::Assistant(a)) = t.messages.iter().rev().take(8).find(|m| m.id() == id) else { return false };
        let last = a.parts.iter().rev().find_map(|p| match p {
            Part::Text { text } => Some(text),
            _ => None,
        });
        let Some(before) = last.and_then(|text| text.strip_suffix(delta)) else { return false };
        if delta.contains('\n') && in_mermaid_fence(before) {
            return true;
        }
        if delta.trim().is_empty() {
            return false;
        }
        before.trim().is_empty() || before.ends_with('\n') || delta.trim_end_matches('\n').contains('\n')
    }
}

fn in_mermaid_fence(src: &str) -> bool {
    let mut fence: Option<(u8, usize, bool)> = None;
    for line in src.lines() {
        let t = line.trim();
        let Some(&mark) = t.as_bytes().first().filter(|&&b| b == b'`' || b == b'~') else { continue };
        let run = t.bytes().take_while(|&b| b == mark).count();
        if run < 3 {
            continue;
        }
        let rest = &t[run..];
        match fence {
            Some((open, len, _)) if mark == open && run >= len && rest.trim().is_empty() => fence = None,
            Some(_) => {}
            None if mark == b'~' || !rest.contains('`') => fence = Some((mark, run, rest.trim().eq_ignore_ascii_case("mermaid"))),
            None => {}
        }
    }
    fence.is_some_and(|(_, _, mermaid)| mermaid)
}