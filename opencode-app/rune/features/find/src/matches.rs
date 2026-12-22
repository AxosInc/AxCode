
use std::ops::Range;

use opencode_kit::model::Message;
use rune::{TextHighlight, Tx};
use session_view::palette::Pal;
pub use session_view::style::{ACTIVE_KEY, markdown_mark, text_mark};

use crate::scan::Answer;
use crate::transcript_index::{Results, RowHit, row_hash};
use crate::{Find, FindHost};

impl Find {
    pub(crate) fn results(&self) -> Option<&Results> {
        match &self.open()?.answer {
            Answer::None | Answer::Waiting { .. } => None,
            Answer::Partial { results, .. } | Answer::Complete { results, .. } => Some(results),
        }
    }

    pub(crate) fn answered(&self) -> Option<&str> {
        match &self.open()?.answer {
            Answer::None => None,
            Answer::Waiting { query, .. } | Answer::Partial { query, .. } | Answer::Complete { query, .. } => Some(query),
        }
    }

    pub(crate) fn lit(&self) -> Option<(&RowHit, usize)> {
        self.results()?.locate(self.active_index())
    }

    fn active_in(&self, row_key: &str) -> Option<usize> {
        self.lit().filter(|(h, _)| &*h.key == row_key).map(|(_, local)| local)
    }

    pub fn row_version(&self, row_key: &str) -> u64 {
        let Some(hit) = self.results().and_then(|r| r.get(row_key)) else { return 0 };
        match self.active_in(row_key) {
            Some(local) => row_hash(&hit.ranges, Some(local)),
            None => hit.version,
        }
    }

    pub fn text_highlights(&self, p: &Pal, row_key: &str) -> Vec<TextHighlight> {
        let Some(row) = self.results().and_then(|r| r.get(row_key)) else { return Vec::new() };
        let active = self.active_in(row_key);
        row.ranges
            .iter()
            .enumerate()
            .filter_map(|(i, rs)| Some(text_mark(p, rs.first()?.clone(), i, active == Some(i))))
            .collect()
    }

    pub fn markdown_highlights(&self, p: &Pal, row_key: &str) -> Vec<(&[Range<usize>], rune_kit::Highlight)> {
        let Some(row) = self.results().and_then(|r| r.get(row_key)) else { return Vec::new() };
        let active = self.active_in(row_key);
        row.ranges.iter().enumerate().map(|(i, rs)| (rs.as_slice(), markdown_mark(p, i, active == Some(i)))).collect()
    }

    #[allow(clippy::type_complexity)]
    pub fn row_hits(&self, row_key: &str) -> Option<(&[Vec<Range<usize>>], Option<usize>)> {
        let hit = self.results()?.get(row_key)?;
        Some((hit.ranges.as_slice(), self.active_in(row_key)))
    }
}

pub fn unfold_if_hidden(s: &mut dyn FindHost, sid: &str, row_key: &str, end_byte: usize) -> bool {
    if !s.fold_user_messages() {
        return false;
    }
    let Some(id) = row_key.strip_prefix("u-") else { return false };
    let fold_key = session_view::fold::key(id);
    if s.expanded().contains(&fold_key) {
        return false;
    }
    let Some(body) = s.transcript(sid).and_then(|t| {
        t.messages.iter().find_map(|m| match m {
            Message::User { id: mid, text } if mid == id => Some(text.clone()),
            _ => None,
        })
    }) else {
        return false;
    };
    let shown = s.bubble_text(id, &body);
    let quotes = !opencode_kit::model::user_comments(id).is_empty() && !body.trim().is_empty();
    let wrap_w = session_view::fold::text_width(session_view::fold::viewport_width(), quotes);
    if session_view::fold::lines(&shown, wrap_w) <= session_view::fold::OVER {
        return false;
    }
    let end = shown.ceil_char_boundary(end_byte.min(shown.len()));
    let prefix = &shown[..end];
    let (_, measured_h) = session_view::fold::measure(prefix, wrap_w);
    let bubble_lh = session_view::style::bubble_font(true).line_px();
    let hard_h = prefix.split('\n').count() as f32 * bubble_lh;
    let clear = session_view::fold::SHOW as f32 * bubble_lh - 40.0;
    if measured_h.max(hard_h) <= clear {
        return false;
    }
    drop(shown);
    s.expanded_mut().insert(fold_key);
    true
}

pub fn seek_active(s: &mut dyn FindHost, tx: &mut Tx) {
    let Some(sid) = s.active_session_id().map(str::to_owned) else { return };
    let Some((row_key, end_byte)) = s
        .find()
        .lit()
        .map(|(h, local)| (h.key.to_string(), h.ranges[local].last().map_or(0, |r| r.end)))
    else {
        return;
    };
    if unfold_if_hidden(s, &sid, &row_key, end_byte) {
        tx.instant();
    }
    let scroll_key = format!("scroll-{sid}");
    tx.scroll_center_in_instant(&scroll_key, &row_key);
    if let (Some([_, top, _, _]), Some([_, page_y, _, page_h])) = (s.timeline_view_rect(), s.timeline_page_rect()) {
        tx.scroll_key_center_at(ACTIVE_KEY, (page_y + page_h - top) * 0.5);
    } else {
        tx.scroll_center_in_instant(&scroll_key, ACTIVE_KEY);
    }
}