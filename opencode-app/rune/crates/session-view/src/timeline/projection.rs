
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{BuildHasher, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use opencode_kit::model::{self, Message, NoticeKind, Part, Transcript};

use super::span::{self, Inputs};
use super::{RowSpec, dividers, rhythm};
use crate::TimelineHost;

const SPAN: usize = 1500;
const FIRST: usize = 300;

#[derive(Default)]
pub struct Projection {
    spans: Vec<Rc<Vec<RowSpec>>>,
    starts: Vec<usize>,
    len: usize,
    seams: Vec<(usize, RowSpec)>,
    pub generation: u64,
}

impl Projection {
    fn new(spans: Vec<Rc<Vec<RowSpec>>>, t: &Transcript, same: Option<u64>, older: bool) -> Projection {
        let mut starts = Vec::with_capacity(spans.len());
        let mut len = 0;
        for s in &spans {
            starts.push(len);
            len += s.len();
        }
        let generation = same.unwrap_or_else(|| {
            let g = GENERATION.get() + 1;
            GENERATION.set(g);
            g
        });
        let mut p = Projection { spans, starts, len, seams: Vec::new(), generation };
        p.seams = p.space_seams(t);
        if older && let Some(mut first) = p.get(0).cloned() {
            if let Some(top) = rhythm::top_of(&mut first.content) {
                *top = 0.0;
            }
            dividers::wait(&mut first.content);
            match p.seams.first_mut().filter(|(at, _)| *at == 0) {
                Some(seam) => seam.1 = first,
                None => p.seams.insert(0, (0, first)),
            }
        }
        p
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn get(&self, i: usize) -> Option<&RowSpec> {
        if let Ok(k) = self.seams.binary_search_by_key(&i, |(at, _)| *at) {
            return Some(&self.seams[k].1);
        }
        self.base(i)
    }

    pub fn iter(&self) -> impl Iterator<Item = &RowSpec> {
        (0..self.len).filter_map(|i| self.get(i))
    }

    fn base(&self, i: usize) -> Option<&RowSpec> {
        let k = self.starts.partition_point(|&s| s <= i).checked_sub(1)?;
        self.spans[k].get(i - self.starts[k])
    }

    fn space_seams(&self, t: &Transcript) -> Vec<(usize, RowSpec)> {
        let mut out: Vec<(usize, RowSpec)> = Vec::new();
        for &seam in self.starts.iter().skip(1).filter(|&&s| s > 0 && s < self.len) {
            let from = seam.saturating_sub(2);
            let to = (seam + 2).min(self.len);
            let mut window: Vec<RowSpec> = (from..to).filter_map(|i| self.base(i).cloned()).collect();
            let at = seam - 1 - from..seam + 1 - from;
            dividers::stack_at(t, &mut window, at.clone());
            rhythm::space_at(t, &mut window, at.clone());
            if out.last().is_some_and(|(i, _)| *i == seam - 1) {
                out.pop();
            }
            out.extend(at.map(|j| (from + j, window[j].clone())));
        }
        out
    }
}

#[derive(PartialEq)]
struct Global {
    extras: u64,
    detail: crate::detail::Detail,
    turn_diffs: bool,
    full_codemode: bool,
    flatten_code_mode: bool,
    fold_user: bool,
    viewport: u32,
    revert: Option<String>,
    sources: bool,
    scale: u32,
}

#[derive(PartialEq)]
struct Tail {
    older: bool,
    busy: bool,
    stopped: bool,
    actions: Option<usize>,
    queued: Option<String>,
    inbox: u64,
}

struct Kept {
    range: Range<usize>,
    stamp: u64,
    rows: Rc<Vec<RowSpec>>,
}

struct Session {
    global: Global,
    version: u64,
    tail: Tail,
    spans: Vec<Kept>,
    newest: (Range<usize>, Rc<Vec<RowSpec>>),
    top: Option<String>,
    rows: Rc<Projection>,
    fill: Fill,
}

#[derive(Default)]
enum Fill {
    #[default]
    Idle,
    Climbing { top: usize, spans: Vec<Kept> },
}

impl Session {
    fn top(&self) -> usize {
        self.spans.first().map_or(self.newest.0.start, |s| s.range.start)
    }
}

const KEPT: usize = 4;

thread_local! {
    static SESSIONS: RefCell<HashMap<String, Session>> = RefCell::new(HashMap::new());
    static GENERATION: Cell<u64> = const { Cell::new(0) };
    static WANTED: Cell<u64> = const { Cell::new(0) };
}

pub fn rows<S: TimelineHost>(s: &S, t: &Transcript) -> Rc<Projection> {
    let whole = |s: &S| Rc::new(Projection::new(vec![Rc::new(super::project(s, t))], t, None, s.more_above(&t.session)));
    let Some(version) = s.transcript_version(&t.session) else { return whole(s) };
    let fold_user = s.fold_user_messages();
    if fold_user && s.expanded().iter().any(|k| k.starts_with("user-expanded:")) {
        SESSIONS.with_borrow_mut(|m| m.remove(&t.session));
        return whole(s);
    }
    let inp = Inputs::read(s, t);
    let global = Global {
        extras: model::prompt_extras_generation(),
        detail: inp.detail,
        turn_diffs: inp.turn_diffs,
        full_codemode: inp.full_codemode,
        flatten_code_mode: inp.flatten_code_mode,
        fold_user,
        viewport: crate::fold::place(s, &t.session)("").viewport.to_bits(),
        revert: inp.revert.map(str::to_owned),
        sources: s.knobs().get(&crate::knobs::SOURCES_ENABLED) > 0.5,
        scale: crate::scroller::device_scale().to_bits(),
    };
    let tail = tail_of(s, t, &inp);
    let partial = s.ends().at_end(&t.session);
    let kept = SESSIONS.with_borrow_mut(|m| m.remove(&t.session));
    let session = match kept {
        Some(k) if k.global == global && k.version == version && k.tail == tail => k,
        Some(k) if k.global == global => update(s, t, &inp, k, version, tail).unwrap_or_else(|g| first(s, t, &inp, g, version, tail_of(s, t, &inp), false)),
        Some(_) => first(s, t, &inp, global, version, tail, false),
        None => first(s, t, &inp, global, version, tail, partial),
    };
    let rows = session.rows.clone();
    SESSIONS.with_borrow_mut(|m| {
        if m.len() >= KEPT {
            m.clear();
        }
        m.insert(t.session.clone(), session);
    });
    rows
}

fn tail_of<S: TimelineHost>(s: &S, t: &Transcript, inp: &Inputs) -> Tail {
    Tail {
        older: inp.older,
        busy: inp.busy,
        stopped: inp.stopped,
        actions: inp.actions,
        queued: inp.queued.map(str::to_owned),
        inbox: inbox_hash(s, &t.session),
    }
}

#[allow(clippy::too_many_arguments)]
fn first<S: TimelineHost>(s: &S, t: &Transcript, inp: &Inputs, global: Global, version: u64, tail: Tail, partial: bool) -> Session {
    let messages = &t.messages[..inp.shown];
    let start = newest_start(messages, 0);
    let newest = (start..inp.shown, Rc::new(span::project(s, t, inp, start..inp.shown, true)));
    let mut spans = Vec::new();
    let mut top = start;
    while top > 0 && (!partial || inp.shown - top < FIRST) {
        let range = older(messages, top, if partial { FIRST } else { SPAN });
        top = range.start;
        spans.push(Kept { stamp: 0, rows: Rc::new(span::project(s, t, inp, range.clone(), false)), range });
    }
    spans.reverse();
    stamp_all(t, inp, &mut spans);
    let top = messages.get(top).map(|m| m.id().to_owned());
    assemble(t, inp, Session { global, version, tail, spans, newest, top, rows: Rc::default(), fill: Fill::Idle })
}

fn update<S: TimelineHost>(s: &S, t: &Transcript, inp: &Inputs, mut k: Session, version: u64, tail: Tail) -> Result<Session, Global> {
    let messages = &t.messages[..inp.shown];
    if k.version != version {
        let top = k.top();
        let moved = match &k.top {
            Some(id) => (top..messages.len()).find(|&i| messages[i].id() == id).map(|i| i - top),
            None => Some(0),
        };
        let Some(by) = moved else { return Err(k.global) };
        if by > 0 {
            k.fill = Fill::Idle;
            for sp in &mut k.spans {
                sp.range = sp.range.start + by..sp.range.end + by;
                sp.rows = Rc::new(sp.rows.iter().map(|r| shifted(r, by)).collect());
            }
            k.newest.0 = k.newest.0.start + by..k.newest.0.end + by;
            if top == 0 {
                let end = k.spans.first().map_or(k.newest.0.start, |sp| sp.range.start);
                if !span::boundary(messages, end) {
                    return Err(k.global);
                }
                let mut page = vec![Kept { stamp: 0, rows: Rc::new(span::project(s, t, inp, 0..end, false)), range: 0..end }];
                stamp_all(t, inp, &mut page);
                page.append(&mut k.spans);
                k.spans = page;
            }
        }
        if k.spans.iter().any(|sp| sp.range.end > messages.len() || !span::boundary(messages, sp.range.end) || (sp.range.start > 0 && !span::boundary(messages, sp.range.start))) {
            return Err(k.global);
        }
        let from = if by > 0 { 0 } else { s.transcript_changed_from(&t.session, k.version).unwrap_or(0) };
        let mut stamps: Vec<u64> = k.spans.iter().map(|sp| sp.stamp).collect();
        let ranges: Vec<Range<usize>> = k.spans.iter().map(|s| s.range.clone()).collect();
        stamps_of(t, inp, &ranges, from, &mut stamps);
        for (sp, stamp) in k.spans.iter_mut().zip(stamps) {
            if sp.stamp != stamp {
                sp.rows = Rc::new(span::project(s, t, inp, sp.range.clone(), false));
                sp.stamp = stamp;
            }
        }
        k.top = messages.get(k.top()).map(|m| m.id().to_owned());
    }
    if k.tail.older != tail.older && let Some(sp) = k.spans.first_mut().filter(|sp| sp.range.start == 0) {
        sp.rows = Rc::new(span::project(s, t, inp, sp.range.clone(), false));
        stamp_all(t, inp, &mut k.spans[..1]);
    }
    let mut from = k.spans.last().map_or(k.newest.0.start, |sp| sp.range.end);
    if from > messages.len() || (from > 0 && !span::boundary(messages, from)) {
        return Err(k.global);
    }
    let start = newest_start(messages, from);
    let mut added = Vec::new();
    while from < start {
        let end = (from + 1..=start).find(|&c| c == start || (c - from >= SPAN && span::boundary(messages, c))).unwrap_or(start);
        added.push(Kept { stamp: 0, rows: Rc::new(span::project(s, t, inp, from..end, false)), range: from..end });
        from = end;
    }
    stamp_all(t, inp, &mut added);
    k.spans.extend(added);
    k.newest = (start..inp.shown, Rc::new(span::project(s, t, inp, start..inp.shown, true)));
    k.version = version;
    k.tail = tail;
    if k.spans.is_empty() {
        k.top = messages.get(start).map(|m| m.id().to_owned());
    }
    Ok(assemble(t, inp, k))
}

fn shifted(r: &RowSpec, by: usize) -> RowSpec {
    use super::RowContent::*;
    let mut r = r.clone();
    match &mut r.content {
        User { message, .. } | Error { message, .. } | Compaction { message, .. } | TurnText { message, .. } => *message += by,
        TurnTail { reply, anchor, .. } | TurnFooter { reply, anchor, .. } => {
            if let Some(r) = reply { *r += by; }
            *anchor += by;
        }
        Notice { message, alongside, from, .. } => {
            *message += by;
            if let Some(j) = alongside { *j += by; }
            if let Some(j) = from { *j += by; }
        }
        Turn { start, end, .. } | ToolImages { start, end, .. } => {
            *start += by;
            *end += by;
        }
        TurnDiff { idle, .. } => *idle += by,
        Pending { .. } | PendingFooter | PendingNotice(..) | CompactionQueued(_) | TurnDivider(_) | UserImages { .. } => {}
    }
    r
}

fn fill<S: TimelineHost>(s: &S, t: &Transcript, inp: &Inputs, mut k: Session) -> (Session, bool) {
    let messages = &t.messages[..inp.shown];
    let (mut top, mut climbed) = match std::mem::take(&mut k.fill) {
        Fill::Climbing { top, spans } if top <= k.top() => (top, spans),
        _ => (k.top(), Vec::new()),
    };
    if top > 0 {
        let range = older(messages, top, SPAN);
        top = range.start;
        let mut sp = vec![Kept { stamp: 0, rows: Rc::new(span::project(s, t, inp, range.clone(), false)), range }];
        stamp_all(t, inp, &mut sp);
        climbed.extend(sp);
    }
    if top > 0 {
        k.fill = Fill::Climbing { top, spans: climbed };
        return (k, false);
    }
    climbed.reverse();
    climbed.append(&mut k.spans);
    k.spans = climbed;
    k.top = messages.get(k.top()).map(|m| m.id().to_owned());
    (assemble(t, inp, k), true)
}

fn assemble(t: &Transcript, inp: &Inputs, mut k: Session) -> Session {
    let spans: Vec<Rc<Vec<RowSpec>>> = k.spans.iter().map(|sp| sp.rows.clone()).chain(std::iter::once(k.newest.1.clone())).collect();
    let old = &k.rows.spans;
    let same = (old.len() == spans.len()
        && old.iter().zip(&spans).rev().skip(1).all(|(a, b)| Rc::ptr_eq(a, b))
        && old.last().zip(spans.last()).is_some_and(|(a, b)| a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.key == y.key)))
        .then_some(k.rows.generation);
    k.rows = Rc::new(Projection::new(spans, t, same, inp.older || k.top() > 0));
    k
}

fn newest_start(messages: &[Message], from: usize) -> usize {
    (from + 1..messages.len()).rev().find(|&c| span::boundary(messages, c)).unwrap_or(from)
}

fn older(messages: &[Message], top: usize, size: usize) -> Range<usize> {
    let want = top.saturating_sub(size);
    let start = (1..=want).rev().find(|&c| span::boundary(messages, c)).unwrap_or(0);
    start..top
}
fn stamp_all(t: &Transcript, inp: &Inputs, spans: &mut [Kept]) {
    let ranges: Vec<Range<usize>> = spans.iter().map(|s| s.range.clone()).collect();
    let mut stamps = vec![0; ranges.len()];
    stamps_of(t, inp, &ranges, 0, &mut stamps);
    for (sp, stamp) in spans.iter_mut().zip(stamps) {
        sp.stamp = stamp;
    }
}

fn hasher() -> impl Hasher {
    std::hash::BuildHasherDefault::<rustc_hash::FxHasher>::default().build_hasher()
}

fn stamps_of(t: &Transcript, inp: &Inputs, ranges: &[Range<usize>], from: usize, out: &mut [u64]) {
    let messages = &t.messages[..inp.shown];
    for (k, r) in ranges.iter().enumerate() {
        let end = if r.end < messages.len() { super::delivery::end(&[], messages, r.end) } else { r.end };
        if end <= from {
            continue;
        }
        let mut h = hasher();
        (span::run_at(messages, r.start), (r.start == 0).then_some(inp.older)).hash(&mut h);
        for m in &messages[r.start..end.min(messages.len())] {
            shape(m, &inp.detail, inp.full_codemode, inp.flatten_code_mode).hash(&mut h);
        }
        out[k] = h.finish();
    }
}

fn shape(m: &Message, detail: &crate::detail::Detail, script_diffs: bool, flatten_cm: bool) -> u64 {
    let execute_block = script_diffs && !flatten_cm;
    let mut h = hasher();
    let step = |h: &mut _, a: &model::Assistant| {
        (&a.id, a.completed.is_some(), a.error.is_some(), a.retry.is_some(), a.failure.as_ref().map(|f| super::interrupted(&f.kind)), &a.changed, a.parts.len()).hash(h);
        for p in &a.parts {
            match p {
                Part::Text { text } => (0u8, text.len(), text.trim().is_empty()).hash(h),
                Part::Reasoning { text, .. } => (1u8, text.trim().is_empty()).hash(h),
                Part::Tool { id, name, status, input, metadata, files, .. } => {
                    (2u8, id, name, std::mem::discriminant(status), crate::detail::failed(name, status, metadata), metadata["jobID"].as_str(), crate::images::shows(files)).hash(h);
                    if name == "execute" {
                        crate::turns::codemode::execute_flattened_signature(id, status, metadata, files, script_diffs, execute_block).hash(h);
                    }
                    if script_diffs && detail.placement(crate::detail::Category::Edit) != crate::detail::Placement::Hidden {
                        crate::activity::rules::script_changes(name, status, metadata).count().hash(h);
                    }
                    (crate::tools::path(input), metadata["loaded"].as_array().map(Vec::len), input["name"].as_str()).hash(h);
                }
            }
        }
    };
    match m {
        Message::User { id, text } => (0u8, id, text.trim().is_empty()).hash(&mut h),
        Message::Assistant(a) => {
            1u8.hash(&mut h);
            step(&mut h, a);
        }
        Message::Note { id, step: s, .. } => {
            (2u8, id).hash(&mut h);
            step(&mut h, s);
        }
        Message::Notice(n) => (3u8, &n.id, std::mem::discriminant(&n.kind), crate::detail::notice_placement(n, detail), crate::turn_errors::is_divider(n)).hash(&mut h),
        Message::Compaction(c) => (4u8, &c.id, crate::compaction::pieces(c).iter().map(|p| p.key("")).collect::<Vec<_>>()).hash(&mut h),
    }
    h.finish()
}

fn inbox_hash<S: TimelineHost>(s: &S, session: &str) -> u64 {
    let mut h = hasher();
    if let Some(i) = s.inbox_for(session) {
        for item in &i.items {
            (&item.id, &item.text, std::mem::discriminant(&item.delivery), item.files.len()).hash(&mut h);
        }
        i.compaction.hash(&mut h);
        for n in i.waiting_notices() {
            (&n.id, matches!(n.kind, NoticeKind::Job { .. })).hash(&mut h);
        }
    }
    h.finish()
}

pub fn wanted() -> u64 {
    WANTED.get()
}

pub fn poll<S: TimelineHost>(s: &S, tx: &mut rune::Tx) -> bool {
    let Some(id) = s.active_session_id() else { return false };
    let version = s.transcript_version(id);
    let due = SESSIONS.with_borrow(|m| m.get(id).is_some_and(|k| k.top() > 0 && Some(k.version) == version));
    if !due {
        return false;
    }
    let filled = s.with_transcript(id, |t| {
        let Some(k) = SESSIONS.with_borrow_mut(|m| m.remove(id)) else { return false };
        let inp = Inputs::read(s, t);
        let (k, landed) = fill(s, t, &inp, k);
        SESSIONS.with_borrow_mut(|m| m.insert(id.to_owned(), k));
        landed
    });
    tx.wake_after(std::time::Duration::ZERO);
    if filled != Some(true) {
        return false;
    }
    WANTED.set(WANTED.get() + 1);
    true
}