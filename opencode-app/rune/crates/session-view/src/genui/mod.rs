
pub mod inline;

use std::ops::Range;

use rune::{El, col};
use rune_kit::markdown::{self, Block, Case};
use rune_parts::Node;
use rune_parts::view::PartsTheme;

use crate::TimelineHost;
use crate::palette::Pal;
use crate::style::{markdown_mark, markdown_style, markdown_styled};

#[derive(Debug, PartialEq)]
pub enum Seg {
    Md(Range<usize>),
    Ui {
        at: Range<usize>,
        src_at: usize,
        line: usize,
        nodes: Vec<Node>,
        code: Range<usize>,
        open: bool,
    },
}

const UI_EDGES: (f32, f32) = (12.0, 24.0);

fn line_starts(s: &str) -> Vec<usize> {
    std::iter::once(0).chain(s.match_indices('\n').map(|(i, _)| i + 1)).collect()
}

fn may_open_ui(line: &str) -> bool {
    let t = line.trim_start_matches(' ');
    let Some(c) = t.chars().next().filter(|c| matches!(c, '`' | '~')) else { return false };
    let n = t.chars().take_while(|&x| x == c).count();
    n >= 3 && "ui".starts_with(t[n..].trim_end())
}

pub fn split(body: &str, streaming: bool) -> Option<Vec<Seg>> {
    let tail_at = if streaming && !body.ends_with('\n') { body.rfind('\n').map_or(0, |i| i + 1) } else { body.len() };
    let tail_opens = may_open_ui(&body[tail_at..]);
    if !tail_opens && !body.contains("```ui") && !body.contains("~~~ui") {
        return None;
    }
    let blocks = rune_parts::parse_note(body, streaming);
    let in_fence = matches!(blocks.last(), Some(rune_parts::Block::Ui { open: true, .. } | rune_parts::Block::Fence { open: true, .. }));
    let held = tail_opens && !in_fence;
    if !held && !blocks.iter().any(|b| matches!(b, rune_parts::Block::Ui { .. })) {
        return None;
    }
    let starts = line_starts(body);
    let start = |line: usize| starts.get(line).copied().unwrap_or(body.len());
    let end = if held { tail_at } else { body.len() };
    let mut out = Vec::new();
    let mut at = 0;
    for b in blocks {
        let rune_parts::Block::Ui { line, src, nodes, open } = b else { continue };
        let fence = start(line - 1);
        if !body[at..fence].trim().is_empty() {
            out.push(Seg::Md(at..fence));
        }
        let rows = src.split_inclusive('\n').count();
        let close = if open { body.len() } else { start(line + rows + 1) };
        let src_at = start(line);
        out.push(Seg::Ui { at: fence..close, src_at, line, nodes, code: src_at..(src_at + src.len()).min(body.len()), open });
        at = close;
    }
    if at < end && !body[at..end].trim().is_empty() {
        out.push(Seg::Md(at..end));
    }
    Some(out)
}

fn folded() -> Case {
    Case::Folded(rune_kit::search::Fold::for_language(opencode_i18n::locale().tag()))
}

pub fn find(body: &str, query: &str) -> Vec<Vec<Range<usize>>> {
    let case = folded();
    let Some(segs) = split(body, false) else { return markdown::find(body, query, case) };
    let mut out = Vec::new();
    for seg in segs {
        match seg {
            Seg::Md(r) => out.extend(markdown::find(&body[r.clone()], query, case).into_iter().map(|m| shift(m, r.start))),
            Seg::Ui { src_at, nodes, .. } => {
                for (at, piece) in inline::pieces(body, src_at, &nodes) {
                    out.extend(inline::find(piece, query).into_iter().map(|m| shift(m, at)));
                }
            }
        }
    }
    out
}

fn shift(m: Vec<Range<usize>>, by: usize) -> Vec<Range<usize>> {
    m.into_iter().map(|r| r.start + by..r.end + by).collect()
}

pub type Hits<'a> = Option<(&'a [Vec<Range<usize>>], Option<usize>)>;

pub(crate) fn hits_in(hits: Hits<'_>, r: &Range<usize>) -> Vec<(usize, Vec<Range<usize>>, bool)> {
    let Some((ranges, active)) = hits else { return Vec::new() };
    ranges
        .iter()
        .enumerate()
        .filter(|(_, m)| !m.is_empty() && m.iter().all(|x| x.start >= r.start && x.end <= r.end))
        .map(|(i, m)| (i, m.iter().map(|x| x.start - r.start..x.end - r.start).collect(), active == Some(i)))
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub fn reply<S: TimelineHost>(s: &S, p: &Pal, row_key: &str, src: &str, fade: f32, streaming: bool, hits: Hits<'_>, chips: &[(String, String)], links: Option<std::rc::Rc<std::collections::HashSet<String>>>) -> Option<El> {
    if !s.code_block_lang("ui") {
        return None;
    }
    let segs = split(src, streaming)?;
    let width = width(s);
    let mut root: Option<El> = None;
    let mut below = 0.0f32;
    let count = segs.len();
    for (i, seg) in segs.into_iter().enumerate() {
        let (el, (top, bottom)) = match seg {
            Seg::Md(r) => {
                let marks = hits_in(hits, &r).into_iter().map(|(i, m, on)| (m, markdown_mark(p, i, on))).collect();
                let seg_scope = format!("{row_key}-md-{}", r.start);
                let el = crate::style::markdown_styled_wrap::<S, _>(p, &src[r.clone()], fade, streaming && i + 1 == count, markdown_style(p, p.text, width), marks, crate::copied::current(s), Some(crate::images::md_media(s)), chips, None, links.clone(), crate::style::CodeWrap::of(s, &seg_scope));
                let el = if i == 0 { el } else { el.key(format!("md-{}", r.start)) };
                (el, md_edges(&src[r]))
            }
            Seg::Ui { at, src_at, line, nodes, code, open } => {
                let marks: Vec<inline::Mark> = hits_in(hits, &at).into_iter().map(|(i, m, on)| (i, shift(m, at.start), on)).collect();
                let lines: Vec<(usize, u64)> = nodes_lines(&nodes);
                let ver = (lines, src_at, width.to_bits(), fade.to_bits(), p.dark, (p.theme, p.generation), &marks);
                let version = {
                    use std::hash::{Hash, Hasher};
                    let mut h = std::hash::DefaultHasher::new();
                    ver.hash(&mut h);
                    h.finish()
                };
                let outline = rune::memo(format!("outline-{line}"), ver, || inline::outline::<S>(p, src, src_at, &nodes, width, fade, marks.clone()));
                let outline = s.code_block(p, "ui", &format!("outline-{line}"), &src[code], streaming && open, version, outline).unwrap_or_else(|| markdown_styled::<S, _>(p, &src[at.clone()], fade, false, markdown_style(p, p.text, width), Vec::<(Vec<Range<usize>>, rune_kit::Highlight)>::new(), crate::copied::current(s), None, chips, None, links.clone()));
                (col().key(format!("ui-{line}")).w_full().animate_layout().child(outline), UI_EDGES)
            }
        };
        root = Some(match root {
            None => el,
            Some(r) => r.child(el.mt(top.max(below))),
        });
        below = bottom;
    }
    Some(root.unwrap_or_else(|| col().w_full()))
}

pub fn standalone<S: TimelineHost>(p: &Pal, source: &str, width: f32, streaming: bool) -> Option<El> {
    let body = format!("```ui\n{source}\n```\n");
    split(&body, streaming)?.into_iter().find_map(|s| match s {
        Seg::Ui { src_at, nodes, .. } => Some(inline::outline::<S>(p, &body, src_at, &nodes, width, 0.0, Vec::new())),
        Seg::Md(_) => None,
    })
}

pub fn nodes_lines(nodes: &[Node]) -> Vec<(usize, u64)> {
    let mut out = Vec::new();
    let mut stack: Vec<&Node> = nodes.iter().rev().collect();
    while let Some(n) = stack.pop() {
        out.push((n.line, n.hash));
        stack.extend(n.kids.iter().rev());
    }
    out
}

fn md_edges(src: &str) -> (f32, f32) {
    let edge = |b: Option<&Block>| match b {
        Some(Block::Heading(1, _)) => (28.0, 12.0),
        Some(Block::Heading(2, _)) => (24.0, 10.0),
        Some(Block::Heading(..)) => (20.0, 8.0),
        Some(Block::Code(_) | Block::Diff(_) | Block::Mermaid(_)) => (12.0, 24.0),
        Some(Block::List { .. }) => (8.0, 12.0),
        Some(Block::Quote(_)) => (16.0, 16.0),
        Some(Block::Rule) => (32.0, 32.0),
        Some(Block::Table(_)) => (12.0, 16.0),
        Some(Block::Image { .. }) => (24.0, 24.0),
        Some(Block::Para(_)) | None => (0.0, 12.0),
    };
    let blocks = markdown::parse_cached(src);
    (edge(blocks.first()).0, edge(blocks.last()).1)
}

pub fn width<S: TimelineHost>(s: &S) -> f32 {
    let Some(id) = s.active_session_id() else { return crate::style::content_w() };
    rune::memo::layout_with(&format!("scroll-{id}"), |r| (r[2] - crate::style::sides()).clamp(0.0, crate::style::content_w())).unwrap_or(crate::style::content_w())
}

pub fn theme(p: &Pal) -> PartsTheme {
    PartsTheme {
        text: p.text,
        muted: p.muted,
        faint: p.faint,
        ring: p.ring,
        bg: p.bg_base,
        bubble: p.layer2,
        done: p.diff_add,
        risk: p.diff_del,
        proposal: p.warning,
        working: p.info,
        accent: p.accent,
    }
}