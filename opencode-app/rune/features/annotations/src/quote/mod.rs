
use std::cell::{Cell, RefCell};
use std::collections::HashSet;

use opencode_kit::client::Server;
use opencode_kit::model::{PromptComment, Quote};
use rune::{Cx, El, SelectionChange, TextEdit, TextStyle, Transition, Tx, Waker, icon, row, text};
use rune_knobs::Knobs;
use session_view::composer::composer_fill;
use session_view::palette::Pal;

pub const MAX_LEN: usize = 20_000;
const SHORT_LINES: f32 = 3.0;
const GAP: f32 = 8.0;

const BUTTON: TextStyle = TextStyle::new(13.0, 530.0).lh(20.0).tracking(-0.04);
const TOO_LONG: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);

pub use session_view::user_parts::OUTLINE_QUOTE;

pub mod cards;
pub mod comment;
pub mod editor;
pub mod machine;
pub mod place;

pub use editor::{FollowUp, SendResult, send_result};
use machine::Ident;

pub trait QuoteHost: opencode_kernel::AppEnv {
    fn quotes(&self) -> &Quotes;
    fn quotes_mut(&mut self) -> &mut Quotes;

    fn quote_session(&self) -> Option<&str>;

    fn quote_session_busy(&self) -> bool {
        false
    }

    fn quote_follow_up(&self) -> FollowUp {
        FollowUp::Queue
    }

    fn can_send_quote(&self) -> bool {
        self.quote_session().is_some()
    }

    fn can_send_comment(&self) -> bool {
        self.quote_session().is_some() && self.can_send_quote()
    }

    fn send_quote(&mut self, key: u64, tx: &mut Tx) -> Option<Option<String>> {
        let _ = (key, tx);
        None
    }

    fn send_comment(&mut self, key: u64, tx: &mut Tx) -> Option<Option<String>> {
        let _ = (key, tx);
        None
    }

    fn quote_send_result(&self, id: &str) -> Option<SendResult> {
        let _ = id;
        None
    }

    fn delete_failed_quote_prompt(&mut self, id: &str) {
        let _ = id;
    }

    fn narrow(&self) -> bool {
        false
    }

    fn knobs(&self) -> &Knobs;

    fn auto_focus_composer(&self, tx: &Tx) -> bool {
        !session_view::style::touch_controls() || tx.by_keys()
    }

    fn set_composer_focused(&mut self, focused: bool) {
        let _ = focused;
    }

    fn live_server(&self) -> Option<Server> {
        None
    }

    fn active_directory(&self) -> String {
        String::new()
    }

    fn search_local_paths(&self, query: &str, limit: usize) -> Vec<String> {
        let _ = (query, limit);
        Vec::new()
    }

    fn active_line_comment_card(&self) -> Option<u64> {
        None
    }

    fn open_line_comment_card(&mut self, key: u64, tx: &mut Tx) {
        let _ = (key, tx);
    }

    fn remove_line_comment_card(&mut self, key: u64) {
        self.quotes_mut().remove(key);
    }

    fn open_note_card(&mut self, origin: &str, href: &str, tx: &mut Tx) {
        let _ = (origin, href, tx);
    }
}

#[derive(Default)]
pub struct Quotes {
    pub items: Vec<Pending>,
    next: u64,
    pub comment: machine::Comment,
    pub toolbar: machine::Toolbar,
    seq: rune::machine::Seq,
    selection: Option<Heard>,
    pub more: HashSet<String>,
    pub(crate) spare: TextEdit,
    pub(crate) comment_seq: rune::machine::Seq,
    pub(crate) opening: Cell<f32>,
    pub(crate) placing: Cell<place::Placing>,
    pub(crate) placed: RefCell<Option<comment::Anchor>>,
    pub(crate) mention_fetch: rune::Latest<(rune::machine::Attempt, Option<Vec<String>>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub key: u64,
    pub comment: PromptComment,
    pub source: Vec<rune::TextMark>,
}

impl Pending {
    pub fn quote(&self) -> Option<&Quote> {
        self.comment.quote()
    }
}

#[derive(Clone)]
struct Heard {
    session: String,
    text: String,
    backward: bool,
    ident: Ident,
    source: Vec<rune::TextMark>,
}

impl Quotes {
    pub fn set_waker(&mut self, waker: Waker) {
        self.mention_fetch.set_waker(waker);
    }

    pub fn offered(&self) -> bool {
        self.offer().is_some()
    }

    fn offer(&self) -> Option<&machine::Offer> {
        match &self.toolbar.phase {
            machine::Phase::Shown(offer) => Some(offer),
            _ => None,
        }
    }

    fn step(&mut self, event: machine::Event<'_>, tx: &mut Tx) {
        for effect in machine::step(&mut self.seq, &mut self.toolbar, event) {
            match effect {
                machine::Effect::WakeAt(due) => tx.wake_at(due),
                machine::Effect::Read => {}
            }
        }
    }

    pub fn push(&mut self, comment: impl Into<PromptComment>) -> u64 {
        self.push_from(comment.into(), Vec::new())
    }

    pub fn push_from(&mut self, comment: PromptComment, source: Vec<rune::TextMark>) -> u64 {
        self.next += 1;
        self.items.push(Pending { key: self.next, comment, source });
        self.next
    }

    pub fn remove(&mut self, key: u64) {
        self.items.retain(|q| q.key != key);
        if self.comment.key() == Some(key) {
            self.comment = machine::Comment::Closed;
        }
    }

    pub fn take(&mut self) -> Vec<PromptComment> {
        self.comment = machine::Comment::Closed;
        std::mem::take(&mut self.items).into_iter().map(|q| q.comment).collect()
    }

    pub fn quotes(&self) -> Vec<PromptComment> {
        self.items.iter().map(|q| q.comment.clone()).collect()
    }

    pub fn any(&self) -> bool {
        !self.items.is_empty()
    }

    pub fn revision(&self) -> (usize, u64, Option<u64>) {
        (self.items.len(), self.next, self.comment.key())
    }
}

pub fn setup(host: &mut dyn QuoteHost, waker: Waker) {
    host.quotes_mut().set_waker(waker);
}

pub fn selection_changed(host: &mut dyn QuoteHost, change: &SelectionChange, tx: &mut Tx) {
    let now = tx.clock();
    let Some(sel) = change.selection() else {
        let q = host.quotes();
        if q.toolbar == machine::Toolbar::default() && q.selection.is_none() {
            tx.live_only();
            return;
        }
        let q = host.quotes_mut();
        q.selection = None;
        return q.step(machine::Event::Changed { cleared: true, dragging: false, now }, tx);
    };
    if change.dragging() {
        let q = host.quotes_mut();
        if !q.offered() && !matches!(q.toolbar.phase, machine::Phase::Dismissed(_)) {
            tx.live_only();
        }
        q.selection = None;
        return q.step(machine::Event::Changed { cleared: false, dragging: true, now }, tx);
    }
    let Some(session) = host.quote_session().map(str::to_owned) else {
        let q = host.quotes_mut();
        q.selection = None;
        return q.step(machine::Event::Reset, tx);
    };
    let ident = sel.texts().iter().filter(|t| t.is_selected()).map(|t| (t.path().to_owned(), t.range())).collect();
    let source = sel.texts().iter().filter(|t| t.is_selected()).map(|t| t.mark()).collect();
    let q = host.quotes_mut();
    q.selection = Some(Heard { session, text: sel.text().to_owned(), backward: sel.backward(), ident, source });
    q.step(machine::Event::Changed { cleared: false, dragging: false, now }, tx);
}

pub fn poll(host: &mut dyn QuoteHost, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    let session = host.quotes().toolbar.settle.and_then(|_| host.quote_session().map(str::to_owned));
    if host.quotes().offer().is_some_and(|o| Some(o.session.as_str()) != host.quote_session()) {
        host.quotes_mut().step(machine::Event::Reset, tx);
        changed = true;
    }
    changed |= editor::poll(host, tx);
    if host.quotes().toolbar.settle.is_some_and(|w| now + 1e-3 >= w.due) {
        let q = host.quotes_mut();
        let read = machine::step(&mut q.seq, &mut q.toolbar, machine::Event::Due { now });
        if read.into_iter().any(|e| e == machine::Effect::Read) {
            read_selection(host, session.as_deref(), tx);
            changed = true;
        }
    }
    changed
}

fn read_selection(host: &mut dyn QuoteHost, session: Option<&str>, tx: &mut Tx) {
    let Some(heard) = host.quotes().selection.clone() else {
        return host.quotes_mut().step(machine::Event::Read { offer: None, ident: &Vec::new() }, tx);
    };
    let (text, truncated) = quote_text(&heard.text);
    let offer = (session == Some(heard.session.as_str()) && !text.is_empty())
        .then(|| machine::Offer { session: heard.session.clone(), text, truncated, backward: heard.backward });
    host.quotes_mut().step(machine::Event::Read { offer, ident: &heard.ident }, tx);
}

pub fn quote_text(selected: &str) -> (String, bool) {
    let truncated = selected.chars().count() > MAX_LEN;
    let cut: String = if truncated { selected.chars().take(MAX_LEN).collect() } else { selected.to_owned() };
    let mut out = String::with_capacity(cut.len());
    let mut blanks = 0;
    for (i, line) in cut.split('\n').map(str::trim_end).enumerate() {
        blanks = if line.is_empty() { blanks + 1 } else { 0 };
        if blanks > 1 {
            continue;
        }
        if i > 0 {
            out.push('\n');
        }
        out.push_str(line);
    }
    (out.trim().to_owned(), truncated)
}

pub fn dismiss(host: &mut dyn QuoteHost, tx: &mut Tx) -> bool {
    if !host.quotes().offered() {
        return false;
    }
    let ident = host.quotes().selection.as_ref().map(|h| h.ident.clone());
    host.quotes_mut().step(machine::Event::Escape { ident }, tx);
    true
}

pub fn marks(host: &dyn QuoteHost) -> Vec<rune::TextMark> {
    let q = host.quotes();
    let key = q.comment.key().filter(|_| host.quote_session().is_some());
    key.and_then(|k| q.items.iter().find(|item| item.key == k)).map(|item| item.source.clone()).unwrap_or_default()
}

pub fn typed(host: &mut dyn QuoteHost, tx: &mut Tx) {
    if host.quotes().offered() || host.quotes().selection.is_some() {
        let q = host.quotes_mut();
        q.selection = None;
        q.step(machine::Event::Reset, tx);
        tx.clear_text_selection();
    }
}

pub fn add(host: &mut dyn QuoteHost, comment: bool, tx: &mut Tx) {
    let Some(text) = host.quotes().offer().filter(|o| !o.truncated).map(|o| o.text.clone()) else { return };
    add_text(host, text, None, comment, None, tx);
}

pub fn selected_in(host: &dyn QuoteHost, message: &str) -> Option<String> {
    let heard = host.quotes().selection.as_ref()?;
    heard
        .ident
        .iter()
        .any(|(path, _)| path.contains(message))
        .then(|| heard.text.clone())
        .filter(|t| !t.trim().is_empty())
}

pub fn can_quote(host: &dyn QuoteHost, selected: &str) -> bool {
    host.quote_session().is_some() && !quote_text(selected).1
}

pub fn quote_selected(host: &mut dyn QuoteHost, selected: &str, tx: &mut Tx) {
    let (text, truncated) = quote_text(selected);
    if host.quote_session().is_none() || truncated || text.is_empty() {
        return;
    }
    add_text(host, text, None, false, None, tx);
}

pub fn quote_selected_from(host: &mut dyn QuoteHost, selected: &str, source: serde_json::Value, comment: bool, anchor: Option<comment::Anchor>, tx: &mut Tx) {
    let (text, truncated) = quote_text(selected);
    if host.quote_session().is_none() || truncated || text.is_empty() {
        return;
    }
    add_text(host, text, Some(source), comment, anchor, tx);
}

fn add_text(host: &mut dyn QuoteHost, text: String, from: Option<serde_json::Value>, comment: bool, beside: Option<comment::Anchor>, tx: &mut Tx) {
    let outside = from.is_some();
    let quote = Quote { text, comment: None, source: from };
    tx.clear_text_selection();
    tx.instant();
    let (key, anchor) = {
        let q = host.quotes_mut();
        let source = q.selection.take().filter(|_| !outside).map(|h| h.source).unwrap_or_default();
        q.step(machine::Event::Reset, tx);
        let key = q.push_from(quote.into(), source);
        let anchor = if outside { beside.filter(|_| comment) } else { comment.then(|| q.placed.borrow_mut().take()).flatten() };
        (key, anchor)
    };
    if comment {
        editor::open(host, key, anchor);
    } else if host.auto_focus_composer(tx) {
        host.set_composer_focused(true);
    }
}

struct ToolbarMeasure {
    origin: [f32; 2],
    rects: Vec<[f32; 4]>,
    view: [f32; 4],
    size: Option<(f32, f32)>,
    first_path: Option<String>,
    first_origin: Option<[f32; 4]>,
    hover_none: bool,
}

struct ToolbarPlacement {
    x: f32,
    y: f32,
    opacity: f32,
    truncated: bool,
}

fn place_toolbar(host: &dyn QuoteHost, m: ToolbarMeasure) -> Option<ToolbarPlacement> {
    let q = host.quotes();
    let offer = q.offer()?;
    let [ox, oy] = m.origin;
    let shell = |r: [f32; 4]| [r[0] - ox, r[1] - oy, r[2], r[3]];
    let rects: Vec<[f32; 4]> = m.rects.into_iter().map(shell).collect();
    let view = shell(m.view);
    let (b_top, b_bottom, b_left, b_right) = (view[1], view[1] + view[3], view[0], view[0] + view[2]);
    let unseen = || {
        m.size.is_none().then_some(ToolbarPlacement {
            x: 0.0,
            y: 0.0,
            opacity: 0.0,
            truncated: offer.truncated,
        })
    };
    let (Some(&first), Some(&last)) = (rects.first(), rects.last()) else { return unseen() };
    let (top, bottom) = (first[1], last[1] + last[3]);
    let visible: Vec<&[f32; 4]> = rects.iter().filter(|r| r[1] + r[3] > b_top.max(top) && r[1] < b_bottom.min(bottom)).collect();
    if visible.is_empty() {
        return unseen();
    }
    let left = visible.iter().map(|r| r[0]).fold(f32::INFINITY, f32::min);
    let right = visible.iter().map(|r| r[0] + r[2]).fold(f32::NEG_INFINITY, f32::max);
    let short = bottom - top < first[3] * (SHORT_LINES + 0.5);
    let (w, h) = m.size.unwrap_or((0.0, 0.0));
    let above = top - h - GAP;
    let below = bottom + GAP;
    let fits_above = above >= b_top + GAP && top <= b_bottom;
    let fits_below = below + h <= b_bottom - GAP && bottom >= b_top;
    let sides = if short || offer.backward { [(fits_above, above), (fits_below, below)] } else { [(fits_below, below), (fits_above, above)] };
    let y = sides.iter().find(|(fits, _)| *fits).map_or(b_bottom - h - GAP, |(_, y)| *y);
    if let (Some(path), Some(origin)) = (m.first_path, m.first_origin.map(shell)) {
        let rel_rects = rects.iter().map(|r| [r[0] - origin[0], r[1] - origin[1], r[2], r[3]]).collect();
        *q.placed.borrow_mut() = Some(comment::Anchor {
            bounds: comment::Bounds::Timeline(offer.session.clone()),
            path,
            rects: rel_rects,
            short,
            backward: offer.backward,
        });
    }
    let x = ((left + right - w) / 2.0).max(b_left + GAP).min(b_right - w - GAP);
    let (x, y) = if m.hover_none { ((b_left + b_right - w) / 2.0, b_bottom - h - GAP) } else { (x, y) };
    Some(ToolbarPlacement {
        x,
        y,
        opacity: if m.size.is_some() { 1.0 } else { 0.0 },
        truncated: offer.truncated,
    })
}

pub fn toolbar<H: QuoteHost + 'static>(s: &H, p: &Pal, cx: &mut Cx<H>) -> Option<El> {
    let offer = s.quotes().offer()?;
    let origin = cx.layout_with("zoomed", |r| [r[0], r[1]]).unwrap_or([0.0, 0.0]);
    let rects = cx.selection_rects();
    let view = cx.window_layout(&format!("scroll-{}", offer.session))?;
    let size = cx.layout_size("quote-toolbar").map(|[w, h]| (w, h));
    let first_path = s
        .quotes()
        .selection
        .as_ref()
        .and_then(|h| h.ident.first().map(|(path, _)| path.rsplit('/').next().unwrap_or(path).to_owned()));
    let first_origin = first_path.as_deref().and_then(|path| cx.window_layout(path));
    let placed = place_toolbar(
        s,
        ToolbarMeasure {
            origin,
            rects,
            view,
            size,
            first_path,
            first_origin,
            hover_none: cx.hover_none(),
        },
    )?;
    Some(
        bar_with::<H>(p, placed.truncated, |s: &mut H, tx: &mut Tx| add(s, !tx.mods().alt, tx))
            .absolute(placed.x, placed.y)
            .unmirrored()
            .paint_contained_self()
            .opacity(placed.opacity),
    )
}

fn bar_button_shell(p: &Pal) -> El {
    row()
        .key("quote-add")
        .role("button")
        .label_static(opencode_i18n::t!("session.quote.add"))
        .help(opencode_i18n::t!("session.quote.addWithoutComment"))
        .help_keys([opencode_ui::keymap::modifier_label(rune::ChordMod::Alt)])
        .h(24.0)
        .px(9.0)
        .gap(6.0)
        .center_y()
        .radius(4.0)
        .child(icon(&OUTLINE_QUOTE, 16.0).color(p.text))
        .child(text(opencode_i18n::t!("session.quote.add")).font(BUTTON).color(p.text))
}

fn bar_frame_shell(p: &Pal, truncated: bool, button: El) -> El {
    row()
        .key("quote-toolbar")
        .role("toolbar")
        .label_static(opencode_i18n::t!("session.quote.actions"))
        .padding(2.0)
        .gap(2.0)
        .center_y()
        .radius(8.0)
        .fill(composer_fill(p))
        .box_shadow(Pal::ring_out(p.ring))
        .shadow(2.0, 4.0, p.shadow_far)
        .shadow(1.0, 2.0, p.shadow)
        .transition(Transition::none())
        .motion(rune::Spring::NONE)
        .opacity_motion(rune::Anim::INSTANT)
        .keeps_text_selection()
        .children(truncated.then(|| text(opencode_i18n::t!("session.quote.tooLong")).font(TOO_LONG).color(p.muted).px(8.0)))
        .child(button)
}

pub fn bar_with<S: 'static>(p: &Pal, truncated: bool, on: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let mut button = bar_button_shell(p);
    button = if truncated {
        button.opacity(0.5)
    } else {
        button.hover(p.hover).press(p.pressed).on_press_tx(on)
    };
    bar_frame_shell(p, truncated, button)
}