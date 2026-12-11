
pub mod data;
pub mod diff;
pub mod file;
pub mod find_bar;
pub mod fold;
pub mod notes;
pub mod prepared;

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::LazyLock;

use rune::{Color, KeyEvent, Keybind, Span, TextStyle, Tx};
use rune_kit::syntax::{Highlight, Paint, Syntax, SyntaxTheme, highlight};
use opencode_ui::palette::{Pal, kit};

pub use diff::{DiffDocState, DiffFind, DiffViewer, PreparedDiffDoc, default_file_header};
pub use file::{
    CodeDocState, CodeViewer, Content, ContentEffect, ContentEvent, DocFind, DocFindEvent,
    FileLineSelection,
};
pub use find_bar::{FindBar, find_bar, over};
pub use fold::{ExpandMode, Fold, FoldEffect, FoldEvent, GapFacts, Reveal};
pub use notes::{Handoff, LineNotes, LineRange, diff_range};
pub use prepared::{BAND_LINES, Prepared, Prior, band_keys, drop_off_ui, ensure_band_keys, fresh_line_ids};

pub const LINE_H: f32 = 24.0;
pub const HEADER_H: f32 = 33.0;
pub const GAP_H: f32 = 24.0;
pub const NOTE_H: f32 = 36.0;
pub const BAR_W: f32 = 2.0;
pub const TAB: u32 = 2;
const NUMBER_INSET: f32 = 2.0;
pub const EDGE_FADE: f32 = 24.0;
pub const CHUNK_LINES: u32 = 128;

pub trait KeyMatch {
    fn is_find(&self, ev: &KeyEvent, tx: &Tx) -> bool;
    fn is_copy_selection(&self, ev: &KeyEvent, tx: &Tx) -> bool;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultKeys;

impl KeyMatch for DefaultKeys {
    fn is_find(&self, ev: &KeyEvent, tx: &Tx) -> bool {
        static FIND: LazyLock<Keybind> = LazyLock::new(|| Keybind::new("mod+f"));
        FIND.matches_tx(ev, tx)
    }

    fn is_copy_selection(&self, ev: &KeyEvent, tx: &Tx) -> bool {
        static COPY: LazyLock<Keybind> = LazyLock::new(|| Keybind::new("mod+c"));
        COPY.matches_tx(ev, tx)
    }
}

#[derive(Clone, Copy)]
pub struct TraceHooks {
    pub on: fn() -> bool,
    pub view: fn(),
    pub row: fn(&str, u32),
}

pub fn scroll_gutter(bar: &rune_kit::ScrollBarStyle, viewport: &str, rows: &str) -> f32 {
    let Some(view) = rune::memo::layout_with(viewport, |r| r[3]) else { return 0.0 };
    if rune::memo::layout_with(rows, move |r| r[3] > view + 0.5) == Some(true) {
        bar.strip()
    } else {
        0.0
    }
}

pub fn scroll_bar(p: &Pal) -> rune_kit::ScrollBarStyle {
    rune_kit::ScrollBarStyle::native(p.border_muted, p.q.border_strong).inside()
}

#[derive(Clone, Copy)]
pub struct DiffTints {
    pub line: Color,
    pub word: Color,
    pub word_text: Color,
    pub number: Color,
    pub bar: Color,
}

#[derive(Clone)]
pub struct CodeLook {
    pub dark: bool,
    pub mono: TextStyle,
    pub mono_small: TextStyle,
    pub label: TextStyle,
    pub label_med: TextStyle,
    pub adv: f32,
    pub bg: Color,
    pub header_bg: Color,
    pub text: Color,
    pub plain: Color,
    pub muted: Color,
    pub faint: Color,
    pub border: Color,
    pub border_muted: Color,
    pub hover: Color,
    pub add: DiffTints,
    pub del: DiffTints,
    pub empty_bg: Color,
    pub selected: Color,
    pub selected_number: Color,
    pub selection: Color,
    pub match_bg: Color,
    pub active_match_bg: Color,
    pub accent: Color,
    pub syntax: SyntaxTheme,
    pub version: u64,
}

fn tint(base: Color, hue: Color, t: f32) -> Color {
    let [a, b] = [base.to_oklab(), hue.to_oklab()];
    Color::from_oklab([0, 1, 2, 3].map(|i| if i == 3 { a[3] } else { a[i] + (b[i] - a[i]) * t }))
}

impl CodeLook {
    pub fn new(p: &Pal) -> Self {
        let k = kit(p);
        let bg = p.code_bg;
        let dark = p.dark;
        let d = &p.diff;
        let mono = TextStyle::new(13.0, 440.0).mono().lh(LINE_H);
        let mono_small = TextStyle::new(11.5, 400.0).mono().lh(16.0);
        let label = TextStyle::new(12.5, 450.0).lh(18.0).tracking(-0.04);
        let label_med = TextStyle::new(12.5, 530.0).lh(18.0).tracking(-0.04);
        let mut h = DefaultHasher::new();
        dark.hash(&mut h);
        for c in [bg, p.text, p.diff_add, p.diff_del, p.info, p.layer1] {
            [c.r, c.g, c.b, c.a].map(f32::to_bits).hash(&mut h);
        }
        (p.theme, p.generation, opencode_i18n::locale().id()).hash(&mut h);
        mono.size.to_bits().hash(&mut h);

        Self {
            dark,
            mono,
            mono_small,
            label,
            label_med,
            adv: 0.6 * mono.size,
            bg,
            header_bg: p.layer1,
            text: p.text,
            plain: p.syntax.parameter,
            muted: p.muted,
            faint: p.faint,
            border: p.border,
            border_muted: p.border_muted,
            hover: d.hover,
            add: DiffTints { line: d.add_row, word: d.add_word, word_text: d.add_word_text, number: d.add_bar, bar: d.add_bar },
            del: DiffTints { line: d.del_row, word: d.del_word, word_text: d.del_word_text, number: d.del_bar, bar: d.del_bar },
            empty_bg: d.empty,
            selected: d.selected,
            selected_number: p.accent,
            selection: p.timeline_selection,
            match_bg: tint(bg, p.warning, if dark { 0.28 } else { 0.22 }),
            active_match_bg: tint(bg, p.warning, if dark { 0.48 } else { 0.38 }),
            accent: p.info,
            syntax: p.syntax.syntax(SyntaxTheme::from_kit(k), p.diff_add, p.diff_del),
            version: h.finish(),
        }
    }

    pub fn number_w(&self, digits: u32) -> f32 {
        (NUMBER_INSET + digits.max(3) as f32 + 1.0) * self.adv
    }

    pub fn spans(&self, len: usize, highlights: &[(Range<usize>, Paint)], bgs: &[(Range<usize>, Color)], word: Option<(Color, Color)>) -> Vec<Span> {
        let syntax: Vec<(Range<usize>, Color)> = highlights.iter().map(|(r, p)| (r.clone(), self.syntax.paint(*p))).collect();
        let mut spans = layer_spans(len, &syntax, bgs);
        for (r, _) in highlights.iter().filter(|(_, p)| *p == Paint::Kind(Syntax::Heading)) {
            for sp in spans.iter_mut().filter(|sp| r.start <= sp.start as usize && sp.end as usize <= r.end) {
                sp.weight = Some(700.0);
            }
        }
        if let Some((fill, ink)) = word {
            for sp in spans.iter_mut().filter(|sp| sp.bg == Some(fill)) {
                sp.color = Some(ink);
            }
        }
        spans
    }
}

pub fn lang_for_path(path: &str) -> Option<&'static str> {
    rune_kit::syntax::lang_for_path(path)
}

#[derive(Clone, Debug, Default)]
pub struct SourceLines {
    text: std::sync::Arc<String>,
    lines: std::sync::Arc<[(u32, u32)]>,
    columns: u32,
}

impl SourceLines {
    pub fn new(src: &str) -> Self {
        Self::from_string(src.to_owned())
    }

    pub fn from_string(src: String) -> Self {
        let mut lines = Vec::new();
        let mut max_cols = 0u32;
        let mut start = 0usize;
        for (i, _) in src.match_indices('\n') {
            let end = if src[..i].ends_with('\r') { i - 1 } else { i };
            max_cols = max_cols.max(visual_columns(&src[start..end]));
            lines.push((start as u32, end as u32));
            start = i + 1;
        }
        if start < src.len() {
            let end = if src.ends_with('\r') { src.len() - 1 } else { src.len() };
            max_cols = max_cols.max(visual_columns(&src[start..end]));
            lines.push((start as u32, end as u32));
        }
        Self {
            text: std::sync::Arc::new(src),
            lines: lines.into(),
            columns: max_cols,
        }
    }

    pub fn len(&self) -> u32 {
        self.lines.len() as u32
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn columns(&self) -> u32 {
        self.columns
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn line(&self, n: u32) -> Option<&str> {
        let &(a, b) = self.lines.get((n as usize).checked_sub(1)?)?;
        Some(&self.text[a as usize..b as usize])
    }
}

pub fn visual_columns(line: &str) -> u32 {
    let mut col = 0u32;
    for ch in line.chars() {
        if ch == '\t' {
            col += TAB - (col % TAB);
        } else {
            col += 1;
        }
    }
    col
}

pub struct HighlightChunk {
    starts: Vec<u32>,
    hl: std::sync::Arc<[Highlight]>,
    line_hashes: Box<[u64]>,
}

const CONTEXT_BYTES: usize = 120 * 1024;

fn hash_paint(paint: Paint, h: &mut impl Hasher) {
    match paint {
        Paint::Kind(k) => {
            0u8.hash(h);
            k.hash(h);
        }
        Paint::Color(c) => {
            1u8.hash(h);
            [c.r, c.g, c.b, c.a].map(f32::to_bits).hash(h);
        }
    }
}

impl HighlightChunk {
    pub fn lines<'a>(lang: Option<&str>, first: u32, last: u32, line: impl Fn(u32) -> &'a str) -> std::sync::Arc<Self> {
        Self::build_with(first, last, line, |buf, base| {
            highlight(lang, buf)
                .iter()
                .filter(|(r, _)| r.end > base)
                .map(|(r, p)| (r.start.max(base) - base..r.end - base, *p))
                .collect()
        })
    }

    pub fn lines_worker<'a>(lang: Option<&str>, first: u32, last: u32, line: impl Fn(u32) -> &'a str) -> std::sync::Arc<Self> {
        Self::build_with(first, last, line, |buf, base| {
            rune_kit::syntax::builtin(lang, buf)
                .into_iter()
                .filter(|(r, _)| r.end > base)
                .map(|(r, p)| (r.start.max(base) - base..r.end - base, p))
                .collect()
        })
    }

    fn build_with<'a>(
        first: u32,
        last: u32,
        line: impl Fn(u32) -> &'a str,
        lex: impl FnOnce(&str, usize) -> Vec<Highlight>,
    ) -> std::sync::Arc<Self> {
        let mut from = first;
        let mut context = 0;
        while from > 1 && context + line(from - 1).len() < CONTEXT_BYTES {
            from -= 1;
            context += line(from).len() + 1;
        }
        let mut buf = String::with_capacity(context);
        for m in from..first {
            buf.push_str(line(m));
            buf.push('\n');
        }
        let base = buf.len();
        let mut starts = Vec::with_capacity(CHUNK_LINES as usize + 1);
        for m in first..=last {
            starts.push((buf.len() - base) as u32);
            buf.push_str(line(m));
            buf.push('\n');
        }
        starts.push((buf.len() - base) as u32);
        let hl: std::sync::Arc<[Highlight]> = lex(&buf, base).into();
        let line_count = starts.len().saturating_sub(1);
        let mut line_hashes = Vec::with_capacity(line_count);
        let mut idx = 0usize;
        for offset in 0..line_count {
            let a = starts[offset] as usize;
            let b = starts[offset + 1].saturating_sub(1) as usize;
            let mut h = DefaultHasher::new();
            if a < b {
                while idx < hl.len() && hl[idx].0.end <= a {
                    idx += 1;
                }
                for (r, paint) in &hl[idx..] {
                    if r.start >= b {
                        break;
                    }
                    let s = r.start.max(a) - a;
                    let e = r.end.min(b) - a;
                    if s < e {
                        (s, e).hash(&mut h);
                        hash_paint(*paint, &mut h);
                    }
                }
            }
            line_hashes.push(h.finish());
        }
        std::sync::Arc::new(Self {
            starts,
            hl,
            line_hashes: line_hashes.into_boxed_slice(),
        })
    }

    pub fn line_hash(&self, offset: usize) -> u64 {
        self.line_hashes.get(offset).copied().unwrap_or(0)
    }

    pub fn line_highlights(&self, offset: usize) -> Vec<Highlight> {
        let Some(&a) = self.starts.get(offset) else {
            return Vec::new();
        };
        let b = self.starts.get(offset + 1).copied().unwrap_or(a).saturating_sub(1);
        if a >= b {
            return Vec::new();
        }
        let (a, b) = (a as usize, b as usize);
        let start_idx = self.hl.partition_point(|(r, _)| r.end <= a);
        let mut out = Vec::new();
        for (r, paint) in &self.hl[start_idx..] {
            if r.start >= b {
                break;
            }
            let s = r.start.max(a) - a;
            let e = r.end.min(b) - a;
            if s < e {
                out.push((s..e, *paint));
            }
        }
        out
    }
}

pub type ChunkMap<K> = HashMap<K, std::sync::Arc<HighlightChunk>>;

#[derive(Debug, Default)]
pub struct RowHeights(std::cell::RefCell<HashMap<String, f32>>);

impl RowHeights {
    pub fn get(&self, key: &str) -> Option<f32> {
        self.0.borrow().get(key).copied()
    }

    pub fn record(&self, key: &str, h: f32) -> bool {
        let mut map = self.0.borrow_mut();
        match map.insert(key.to_owned(), h) {
            Some(old) => (old - h).abs() >= 0.25,
            None => false,
        }
    }

    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    pub fn retain_prefix(&self, prefix: u32) {
        self.0.borrow_mut().retain(|k, _| {
            k.strip_prefix("cl")
                .and_then(|n| n.parse::<u32>().ok())
                .is_some_and(|n| n <= prefix)
        });
    }
}

pub fn report_height<S: 'static>(row: rune::El, record: impl Fn(&mut S, f32) -> bool + 'static) -> rune::El {
    row.on_layout_tx(move |s: &mut S, r: [f32; 4], tx: &mut Tx| {
        if !record(s, r[3]) {
            tx.live_only();
        }
    })
}

pub fn layer_spans(
    len: usize,
    syntax: &[(Range<usize>, Color)],
    bgs: &[(Range<usize>, Color)],
) -> Vec<Span> {
    if syntax.is_empty() && bgs.is_empty() {
        return Vec::new();
    }
    let mut cuts: Vec<usize> = syntax
        .iter()
        .flat_map(|(r, _)| [r.start.min(len), r.end.min(len)])
        .chain(bgs.iter().flat_map(|(r, _)| [r.start.min(len), r.end.min(len)]))
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = Vec::new();
    for pair in cuts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a >= b {
            continue;
        }
        let fg = syntax
            .iter()
            .find(|(r, _)| r.start <= a && b <= r.end)
            .map(|(_, c)| *c);
        let bg = bgs
            .iter()
            .rfind(|(r, _)| r.start <= a && b <= r.end)
            .map(|(_, c)| *c);
        if fg.is_some() || bg.is_some() {
            out.push(Span {
                color: fg,
                bg,
                ..Span::new(a, b)
            });
        }
    }
    out
}

pub fn expand_tabs(line: &str, spans: Vec<Span>) -> (String, Vec<Span>) {
    if !line.contains('\t') {
        return (line.to_owned(), spans);
    }
    let mut out = String::with_capacity(line.len() + 8);
    let mut map = vec![0usize; line.len() + 1];
    let mut col = 0usize;
    let tab = TAB as usize;
    for (byte_i, ch) in line.char_indices() {
        map[byte_i] = out.len();
        if ch == '\t' {
            let n = tab - (col % tab);
            for _ in 0..n {
                out.push(' ');
            }
            col += n;
        } else {
            out.push(ch);
            col += 1;
        }
    }
    map[line.len()] = out.len();
    let shifted = spans
        .into_iter()
        .filter_map(|mut sp| {
            let s = *map.get(sp.start as usize)?;
            let e = *map.get(sp.end as usize)?;
            (s < e).then(|| {
                sp.start = s as u32;
                sp.end = e as u32;
                sp
            })
        })
        .collect();
    (out, shifted)
}