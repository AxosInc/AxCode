
use rune::{El, Icon, Tx, col, el, icon, row};
use rune_kit::diff::Side;
use opencode_ui::palette::Pal;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LineRange {
    pub start: u32,
    pub end: u32,
    pub side: Option<Side>,
    pub end_side: Option<Side>,
}

impl LineRange {
    pub fn line(n: u32, side: Option<Side>) -> LineRange {
        LineRange { start: n, end: n, side, end_side: None }
    }

    pub fn ordered(self) -> (u32, u32) {
        (self.start.min(self.end), self.start.max(self.end))
    }

    pub fn anchor_side(self) -> Side {
        self.end_side.or(self.side).unwrap_or(Side::New)
    }

    pub fn anchor_line(self) -> u32 {
        self.start.max(self.end)
    }

    pub fn same(self, other: LineRange) -> bool {
        self.start == other.start
            && self.end == other.end
            && self.side == other.side
            && self.end_side.or(self.side) == other.end_side.or(other.side)
    }

    pub fn contains(self, line: u32, side: Option<Side>) -> bool {
        let (start, end) = self.ordered();
        if line < start || line > end {
            return false;
        }
        let Some(side) = side else { return true };
        let (first, last) = (self.side, self.end_side.or(self.side));
        match (first, last) {
            (None, None) => true,
            (Some(f), None) | (None, Some(f)) => f == side,
            (Some(f), Some(l)) if f == l => f == side,
            (Some(f), Some(l)) => {
                if line == start {
                    f == side
                } else if line == end {
                    l == side
                } else {
                    true
                }
            }
        }
    }

    pub fn label(self) -> String {
        match self.ordered() {
            (a, b) if a == b => opencode_i18n::t!("ui.sessionReview.selection.line", line = a),
            (a, b) => opencode_i18n::t!("ui.sessionReview.selection.lines", start = a, end = b),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Handoff {
    Selected(Option<LineRange>),
    Ended(Option<LineRange>),
    Unselected(LineRange),
}

pub trait LineNotes<S> {
    fn text_selection(&self, s: &mut S, viewer: &str, dragging: bool, selected: Option<(&str, LineRange, bool)>, tx: &mut Tx);
    fn version(&self, s: &S, path: &str) -> u64;
    fn commented(&self, s: &S, path: &str, side: Side, line: u32) -> bool;
    fn annotations(&self, s: &S, p: &Pal, path: &str, side: Side, line: u32) -> Vec<El>;
    fn handoff(&self, s: &mut S, path: &str, h: Handoff, tx: &mut Tx);
    fn plus(&self, s: &mut S, path: &str, side: Option<Side>, line: u32, tx: &mut Tx);
    fn plus_quiet(&self, s: &S) -> bool;
    fn pointer_moved(&self, s: &mut S, tx: &mut Tx);
}

pub fn observe<S: 'static>(
    rows: El,
    viewer: String,
    notes: std::rc::Rc<dyn LineNotes<S>>,
    file: impl for<'a> Fn(&'a S, usize) -> Option<&'a str> + 'static,
) -> El {
    rows.on_selection_change(move |s: &mut S, change, tx| {
        let selected = change.selection().filter(|_| !change.dragging()).and_then(|sel| {
            let mut texts = sel.texts().iter().filter(|t| t.is_selected());
            let first = texts.next()?;
            let last = texts.next_back().unwrap_or(first);
            let (f, side, start) = decode(first.key()?)?;
            let (end_file, end_side, end) = decode(last.key()?)?;
            if f != end_file {
                return None;
            }
            let path = file(s, f)?.to_owned();
            Some((path, LineRange { start, end, side, end_side: end_side.filter(|_| side != end_side) }, sel.backward()))
        });
        notes.text_selection(s, &viewer, change.dragging(), selected.as_ref().map(|(p, r, b)| (p.as_str(), *r, *b)), tx);
    })
}

pub fn text_key(file: usize, side: Option<Side>, line: u32) -> String {
    let side = match side {
        None => "file",
        Some(Side::Old) => "old",
        Some(Side::New) => "new",
    };
    format!("source:{file}:{side}:{line}")
}

fn decode(key: &str) -> Option<(usize, Option<Side>, u32)> {
    let mut parts = key.strip_prefix("source:")?.split(':');
    let file = parts.next()?.parse().ok()?;
    let side = match parts.next()? {
        "file" => None,
        "old" => Some(Side::Old),
        "new" => Some(Side::New),
        _ => return None,
    };
    Some((file, side, parts.next()?.parse().ok()?))
}

pub fn comment_bg(p: &Pal) -> rune::Color {
    opencode_ui::palette::over(p.code_bg, p.bg_accent, 0.06)
}

pub fn annotation_row(p: &Pal, gutter_w: f32, items: Vec<El>) -> El {
    row()
        .key("annotation")
        .w_full()
        .items_stretch()
        .fill(comment_bg(p))
        .child(el().key("buffer").w(gutter_w).self_stretch())
        .child(annotation_slots(items))
}

pub fn annotation_slots(items: Vec<El>) -> El {
    col()
        .key("slots")
        .grow(1.0)
        .min_w(0.0)
        .children(items.into_iter().enumerate().map(|(i, item)| col().key(format!("slot-{i}")).w_full().padding(12.0).child(item)))
}

static PLUS: Icon = Icon {
    name: "line-comment-plus",
    view: 12.0,
    body: r#"<path d="M6 2V10M2 6H10" stroke="currentColor" stroke-width="1.5"/>"#,
};

fn plus_button_shell(p: &Pal, cell_w: f32, label: &str) -> El {
    let button = el()
        .key("comment-plus")
        .role("button")
        .label(label.to_owned())
        .tab_index(-1)
        .absolute(cell_w + 10.0, 2.0)
        .size(20.0, 20.0)
        .radius(6.0)
        .center()
        .fill(p.interactive);
    shadow_xs(p.dark)
        .into_iter()
        .rev()
        .fold(button, El::box_shadow)
        .group_opacity(0.0, 1.0)
        .child(icon(&PLUS, 12.0).color(rune::Color::WHITE))
}

pub fn plus_button<S: 'static>(p: &Pal, cell_w: f32, label: &str, on: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    plus_button_shell(p, cell_w, label).on_press_tx(move |s: &mut S, tx: &mut Tx| {
        tx.instant();
        on(s, tx);
    })
}

fn shadow_xs(dark: bool) -> [rune::Shadow; 3] {
    let s = |y: f32, blur: f32, spread: f32, a: f32| rune::Shadow {
        y,
        blur,
        spread,
        color: rune::Color::BLACK.alpha(a),
        ..rune::Shadow::default()
    };
    let (a, b, c) = if dark { (0x0f_u8, 0x14_u8, 0x1a_u8) } else { (0x0a, 0x06, 0x0d) };
    [s(1.0, 2.0, -0.5, f32::from(a) / 255.0), s(0.5, 1.5, 0.0, f32::from(b) / 255.0), s(1.0, 3.0, 0.0, f32::from(c) / 255.0)]
}

pub fn diff_range(sel: rune_kit::diff::LineRange) -> LineRange {
    let end_side = (sel.end.side != sel.start.side).then_some(sel.end.side);
    LineRange { start: sel.start.line, end: sel.end.line, side: Some(sel.start.side), end_side }
}

pub(crate) fn hand_off<S>(
    notes: &dyn LineNotes<S>,
    s: &mut S,
    path: &str,
    before: Option<rune_kit::diff::LineRange>,
    after: Option<rune_kit::diff::LineRange>,
    ended: Option<Option<rune_kit::diff::LineRange>>,
    tx: &mut Tx,
) {
    let after_range = after.map(diff_range);
    if let Some(Some(line)) = ended {
        return notes.handoff(s, path, Handoff::Unselected(diff_range(line)), tx);
    }
    if before.map(diff_range) != after_range {
        notes.handoff(s, path, Handoff::Selected(after_range), tx);
    }
    if ended.is_some() {
        notes.handoff(s, path, Handoff::Ended(after_range), tx);
    }
}