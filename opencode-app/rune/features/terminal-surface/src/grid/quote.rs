
use rune::{El, el};
use terminal::TerminalSnapshot;

pub const ORIGIN_KEY: &str = "terminal-quote-origin";

#[derive(Clone, Debug, PartialEq)]
pub struct QuotePlace {
    pub bounds: &'static str,
    pub origin: &'static str,
    pub boxes: Vec<[f32; 4]>,
    pub single: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct QuoteSource {
    row: u16,
    offset: u64,
    written: u64,
    grid: (u16, u16),
}

impl crate::TerminalTab {
    pub fn quote_source(&self) -> Option<QuoteSource> {
        self.quote_source.get()
    }
}

pub(super) fn place(snap: &TerminalSnapshot, cell_w: f32, cell_h: f32) -> Option<(QuoteSource, QuotePlace)> {
    let rows: Vec<(usize, u16, u16)> = snap.screen_rows.iter().enumerate()
        .filter_map(|(r, row)| {
            let mut selected = row.bg_spans.iter().filter(|s| s.selected);
            let first = selected.next()?;
            Some((r, first.start_col, selected.last().unwrap_or(first).end_col))
        })
        .collect();
    let (&(top, start, first_end), &(bottom, _, end)) = (rows.first()?, rows.last()?);
    let single = top == bottom;
    let end_x = f32::from(end) * cell_w;
    let boxes = if single {
        vec![[f32::from(start) * cell_w, 0.0, f32::from(first_end.saturating_sub(start)) * cell_w, cell_h]]
    } else {
        vec![[end_x, 0.0, 0.0, cell_h], [end_x, (bottom - top) as f32 * cell_h, 0.0, cell_h]]
    };
    let source = QuoteSource { row: top as u16, offset: snap.scrollbar.offset, written: snap.written, grid: (snap.cols, snap.rows) };
    Some((source, QuotePlace { bounds: super::VIEWPORT_KEY, origin: ORIGIN_KEY, boxes, single }))
}

pub(super) fn origin(snap: &TerminalSnapshot, source: QuoteSource, cell_h: f32) -> Option<El> {
    if source.written != snap.written || source.grid != (snap.cols, snap.rows) {
        return None;
    }
    let row = i64::from(source.row) + source.offset as i64 - snap.scrollbar.offset as i64;
    Some(el().key(ORIGIN_KEY).absolute(0.0, row as f32 * cell_h).size(1.0, 1.0).inert())
}