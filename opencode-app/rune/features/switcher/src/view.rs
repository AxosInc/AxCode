
use std::hash::{DefaultHasher, Hash, Hasher};

use opencode_i18n::t;
use opencode_kit::model::{Project, SessionInfo};
use opencode_kit::servers::ServerKey;
use opencode_search::fulltext::{Kind as FullTextKind, Snippet};
use opencode_ui::focus::FocusExt as _;
use opencode_ui::keymap::{LABEL as KEYMAP_LABEL, caps as keymap_caps, chips as keymap_chips};
use opencode_ui::widgets::DialogSize;
use rune::{Color, Cx, Direction, El, PointerEvent, Span, Spring, TextStyle, Transition, Tx, col, el, icon, row, text};
use rune_theme_opencode::{file_icons, icons as ic};
use opencode_ui::palette::{Elevate as _, Pal};
use opencode_ui::style::{UI, UI_SMALL, activity_ring, field, touch_controls};

use crate::entries::{Action, Entry, active, empty, entries};
use crate::shown::Empty;
use crate::{FullTextRow, SwitcherHost, SwitcherMode, ui_direction};

const HEAD_H: f32 = 6.0 + 28.0 + 9.0;
const ROW_H: f32 = 32.0;
const SECTION_HEADER_H: f32 = 30.0;
const SECTION_PB: f32 = 4.0;
const STACKED_H: f32 = 40.0;

fn entry_height(stacked: bool) -> f32 {
    if touch_controls() {
        44.0
    } else if stacked {
        STACKED_H
    } else {
        ROW_H
    }
}

const SNIPPET_H: f32 = SNIPPET_PAD + LINE_H + SNIPPET_GAP + LINE_H + SNIPPET_PAD;
const SNIPPET_PAD: f32 = 7.0;
const SNIPPET_GAP: f32 = 2.0;
const LINE_H: f32 = 16.0;
const LEAD_W: f32 = 16.0 + 8.0;

fn height(s: &dyn SwitcherHost, e: &Entry, q: &str, fulltext: &[FullTextRow]) -> f32 {
    if snippet(e, q, fulltext).is_some() { SNIPPET_H.max(entry_height(false)) } else { entry_height(stacked(s, e)) }
}

fn snippet<'a>(e: &Entry, q: &str, fulltext: &'a [FullTextRow]) -> Option<&'a FullTextRow> {
    let Action::Session(id) = &e.action else { return None };
    let found = fulltext.iter().find(|r| r.session == *id)?;
    let fold = opencode_search::SearchFold::for_query(q.trim());
    (!fold.fold(&e.title).contains(&fold.fold(q.trim()))).then_some(found)
}

fn stacked(s: &dyn SwitcherHost, e: &Entry) -> bool {
    let w = s.narrow_width();
    w > 0.0 && w <= 640.0 && !e.description.is_empty() && !matches!(e.action, Action::File(_))
}

const GAP: f32 = 2.0;
const EMPTY_H: f32 = 120.0;
const META: TextStyle = TextStyle::new(11.0, 440.0).lh(16.0).tracking(0.05).features("\"tnum\"");

pub fn highlighted(s: &str, q: &str, style: TextStyle, color: Color, accent: Color) -> El {
    let t = text(s.to_owned()).font(style).color(color).truncate_fade();
    match match_span(s, q, accent) {
        Some(span) => t.spans(vec![span]),
        None => t,
    }
}

fn match_span(s: &str, q: &str, accent: Color) -> Option<Span> {
    let lower = s.to_lowercase();
    let needle = q.trim().to_lowercase();
    match lower.find(&needle) {
        Some(at) if !needle.is_empty() && lower.len() == s.len() => Some(Span::new(at, at + needle.len()).color(accent)),
        _ => None,
    }
}

fn width_in(s: &str, spans: &[Span], style: TextStyle, dir: Direction) -> f32 {
    rune::text::measure_with(s, spans, style, None, rune::text::RichLayoutOptions::new().direction(dir)).0
}

pub fn view<H: SwitcherHost + 'static>(s: &H, p: &Pal, cx: &Cx<H>) -> [El; 2] {
    let [win_w, win_h] = cx.layout_size("window").or_else(|| cx.layout_size("zoomed")).unwrap_or([1280.0, 820.0]);
    let size = DialogSize::Large;
    let w = size.width(win_w);
    let scrim = el().key("switcher-scrim").absolute(0.0, 0.0).w_full().h_full().fill(p.scrim).transition(Transition::none());
    [scrim, dialog(s, p, w, size.height(win_h)).absolute((win_w - w) / 2.0, size.top(win_h))]
}

pub fn dialog<H: SwitcherHost + 'static>(s: &H, p: &Pal, w: f32, max_h: f32) -> El {
    let host: &dyn SwitcherHost = s;
    let q = host.switcher().query();
    let rows = entries(host);
    let lit_key = active(host, &rows);
    let fulltext = host.palette_fulltext_rows();
    if let Some(Action::Session(id)) = lit_key.as_deref().and_then(|key| rows.iter().find(|e| e.key == key)).map(|e| &e.action) {
        crate::prefetch(host, id);
    }
    let placeholder = dialog_placeholder(host);
    let input = search_input_shell(host, p, placeholder, lit_key.as_deref())
        .on_edit(|s: &mut H| &mut s.switcher_mut().search)
        .on_input_change(|s: &mut H, _: &mut Tx| s.switcher_mut().query_changed())
        .on_input_key(|s: &mut H, ev, tx| crate::nav_or_shortcut(s, ev, tx));
    let search = search_row_shell(p, input);

    let mut results = col().key("switcher-results").w_full().px(6.0).pb(6.0);
    let mut content_h = 0.0_f32;
    let window = host.switcher().band.window(max_h - HEAD_H - entry_height(false) + ROW_H);
    let mode = host.switcher().mode;
    let mut i = 0;
    while i < rows.len() {
        let group = rows[i].group;
        let end = rows[i..].iter().position(|e| e.group != group).map_or(rows.len(), |n| i + n);
        let last = end == rows.len();
        let bare = i == 0 && last && matches!(mode, SwitcherMode::Commands | SwitcherMode::Sessions | SwitcherMode::Archived);
        let mut section = section_shell(p, group, bare, last);
        let size = end - i;
        let mut top = content_h + if bare { 4.0 } else { SECTION_HEADER_H + GAP };
        let mut skipped = (0usize, 0.0_f32);
        for (n, e) in rows[i..end].iter().enumerate() {
            let h = height(host, e, q, &fulltext);
            let lit = lit_key.as_deref() == Some(e.key.as_str());
            if lit || (top < window.end && top + h > window.start) {
                if skipped.0 > 0 {
                    section = section.child(gap_for(group, n, skipped));
                    skipped = (0, 0.0);
                }
                section = section.child(memo_row(s, p, e, lit, q, w, (n + 1, size), &fulltext));
            } else {
                skipped = (skipped.0 + 1, skipped.1 + h);
            }
            top += h + GAP;
        }
        if skipped.0 > 0 {
            section = section.child(gap_for(group, size, skipped));
        }
        content_h = top - GAP + if last { 0.0 } else { SECTION_PB };
        results = results.child(section);
        i = end;
    }
    host.switcher().band.built(&window);
    let (results, content_h) = finish_results(host, p, results, rows.is_empty(), content_h);
    let header = HEAD_H + entry_height(false) - ROW_H;
    let scroll_h = content_h.min(max_h - header).max(0.0);
    let scroll = opencode_ui::scroller::scroller("switcher-scroll")
        .bar(opencode_ui::scroller::Bar::MenuScroll)
        .build::<H>(p, scroll_box(host, scroll_h), results);
    build_dialog_card(p, placeholder, w, header + scroll_h, search, scroll).modal(true, |s: &mut H| crate::close(s, true))
}

fn dialog_placeholder(s: &dyn SwitcherHost) -> &'static str {
    match s.switcher().mode {
        SwitcherMode::Sessions | SwitcherMode::Archived => t!("home.sessions.search.placeholder"),
        SwitcherMode::QuickOpen => t!("palette.quickOpen.placeholder"),
        SwitcherMode::Commands => t!("command.commands.search"),
        _ if s.is_home() => t!("palette.search.placeholder.home"),
        _ => t!("palette.search.placeholder"),
    }
}

fn search_input_shell(s: &dyn SwitcherHost, p: &Pal, placeholder: &'static str, active: Option<&str>) -> El {
    let input = field(&s.switcher().search, UI)
        .key("switcher-input")
        .single_line()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .color(p.text)
        .placeholder(placeholder, p.text.alpha(p.text.a * 0.5))
        .caret(p.text, p.selection)
        .selection_style(p.field_selection)
        .label(placeholder);
    match active {
        Some(k) => input.active_descendant(format!("sw-{k}")),
        None => input,
    }
}

fn search_row_shell(p: &Pal, input: El) -> El {
    row()
        .key("switcher-field")
        .h(entry_height(false) - 4.0)
        .pl(6.0)
        .pr(6.0)
        .gap(6.0)
        .center_y()
        .child(icon(&ic::MAGNIFYING_GLASS, 16.0).color(p.icon_muted))
        .child(input)
}

fn section_shell(p: &Pal, group: &'static str, bare: bool, last: bool) -> El {
    col()
        .key(format!("sw-section-{group}"))
        .w_full()
        .pt(if bare { 4.0 } else { 0.0 })
        .gap(GAP)
        .pb(if last { 0.0 } else { SECTION_PB })
        .role("group")
        .label(group)
        .children((!bare).then(|| {
            row()
                .key("header")
                .w_full()
                .h(SECTION_HEADER_H)
                .pt(10.0)
                .pb(2.0)
                .px(8.0)
                .fill(p.bg_base)
                .sticky_top(0.0)
                .a11y_hidden()
                .child(text(group).font(TextStyle::new(12.0, 440.0).lh(18.0).tracking(0.05)).color(p.faint))
        }))
}

fn finish_results(s: &dyn SwitcherHost, p: &Pal, mut results: El, is_empty: bool, mut content_h: f32) -> (El, f32) {
    let partial = s.palette_indexing_history();
    if is_empty && !partial {
        match empty(s) {
            waiting @ (Empty::Blank | Empty::Loading) => {
                let said = (waiting == Empty::Loading).then(|| text(t!("common.loading")).font(UI).color(p.muted));
                results = results.child(row().key("switcher-loading").w_full().h(ROW_H).px(6.0).center_y().children(said));
                content_h = ROW_H + 6.0;
            }
            done => {
                let said = if done == Empty::Failed { t!("common.requestFailed") } else { t!("palette.empty") };
                results = col().key("switcher-results").w_full().child(col().key("switcher-empty").w_full().h(EMPTY_H).center().child(text(said).font(UI).color(p.muted)));
                content_h = EMPTY_H;
            }
        }
    } else {
        content_h += 6.0;
    }
    if partial {
        results = results.child(
            row()
                .key("switcher-indexing")
                .role("status")
                .w_full()
                .h(ROW_H)
                .px(6.0)
                .center_y()
                .child(text(t!("rune.search.partial")).font(UI_SMALL).color(p.muted)),
        );
        content_h += ROW_H;
    }
    (results, content_h)
}

fn scroll_box(s: &dyn SwitcherHost, scroll_h: f32) -> El {
    col()
        .role("listbox")
        .w_full()
        .h(scroll_h)
        .scroll_fade(rune::ScrollFade::strength(24.0).linear().below_sticky())
        .on_scroll_offset(s.switcher().band.watch(s.waker()))
}

fn build_dialog_card(p: &Pal, placeholder: &'static str, w: f32, total_h: f32, search: El, scroll: El) -> El {
    col()
        .key("switcher")
        .role("dialog")
        .label(placeholder)
        .w(w)
        .h(total_h)
        .radius(12.0)
        .fill(p.bg_base)
        .elevate(p.overlay)
        .clip_soft(0.0)
        .transition(Transition::none())
        .motion(Spring::NONE)
        .child(col().key("switcher-search").w_full().pt(6.0).px(6.0).child(search))
        .child(rune::hairline(p.border).key("switcher-divider").w_full().mt(6.0).mb(2.0))
        .child(scroll)
}

fn gap_for(group: &str, n: usize, (count, h): (usize, f32)) -> El {
    el().key(format!("sw-gap-{group}-{n}")).w_full().h(h + (count - 1) as f32 * GAP).a11y_hidden()
}

#[allow(clippy::too_many_arguments)]
fn memo_row<H: SwitcherHost + 'static>(s: &H, p: &Pal, e: &Entry, lit: bool, q: &str, w: f32, place: (usize, usize), fulltext: &[FullTextRow]) -> El {
    let hash = memo_hash(s, p, e, lit, q, w, place, fulltext);
    rune::memo(format!("palette-row-{}", e.key), hash, || entry_row(s, p, e, lit, q, w, fulltext).position_in_set(place.0, place.1))
}

#[allow(clippy::too_many_arguments)]
fn memo_hash(s: &dyn SwitcherHost, p: &Pal, e: &Entry, lit: bool, q: &str, w: f32, place: (usize, usize), fulltext: &[FullTextRow]) -> u64 {
    let mut v = DefaultHasher::new();
    (e, w.to_bits(), lit, place, stacked(s, e), touch_controls()).hash(&mut v);
    let mark = |t: &str| match_span(t, q, Color::TRANSPARENT).map(|m| (m.start, m.end));
    match &e.action {
        Action::File(path) => (mark(&format!("{}/", opencode_kit::path::parent(path))), mark(opencode_kit::path::basename(path))).hash(&mut v),
        _ => (mark(&e.title), mark(&e.description)).hash(&mut v),
    }
    let found_snippet = snippet(e, q, fulltext);
    found_snippet.is_some().hash(&mut v);
    let sw = s.switcher();
    (sw.mode as u8, p.theme, p.generation, p.dark, p.forced, opencode_i18n::locale().id(), e.hint.map(|b| b.keycaps())).hash(&mut v);
    let own = s.active_server();
    let session = match &e.action {
        Action::Session(id) => Some((&own, id, None)),
        Action::RemoteSession { server, id } => Some((server, id, sw.remotes.iter().find(|r| r.server == *server))),
        _ => None,
    };
    if let Action::Project { server, .. } = &e.action {
        s.avatar_memo_version().hash(&mut v);
        if let Some(proj) = project_of(s, server, &e.project) {
            (&proj.name, &proj.directory, &proj.icon.color, proj.icon.source(&proj.id)).hash(&mut v);
        }
    }
    if let Some((server, id, remote)) = session {
        let marks = s.session_marks(id);
        (server, marks.busy, marks.attention, marks.unread, s.is_session_open(id), e.updated.map(|t| relative_time(s.now_ms(), t))).hash(&mut v);
        s.avatar_memo_version().hash(&mut v);
        if let Some(remote) = remote {
            remote.session(id).map(SessionInfo::unread).hash(&mut v);
            if let Some(proj) = remote.project(&e.project) {
                (&proj.name, &proj.directory, &proj.icon.color, proj.icon.source(&proj.id)).hash(&mut v);
            }
        }
        if matches!(sw.mode, SwitcherMode::Sessions | SwitcherMode::Archived | SwitcherMode::QuickOpen) {
            s.is_session_hidden(server, id).hash(&mut v);
        }
        if let Some(r) = found_snippet {
            (r.kind, &r.snippet.text, &r.snippet.marks, r.snippet.cut_before, r.snippet.cut_after, r.more).hash(&mut v);
        }
    }
    v.finish()
}

fn entry_row<H: SwitcherHost + 'static>(s: &H, p: &Pal, e: &Entry, active: bool, q: &str, w: f32, fulltext: &[FullTextRow]) -> El {
    let action = e.action.clone();
    let keyed = e.action.clone();
    let hover = e.key.clone();
    let unhide = unhide_button(s, p, e);
    let r = entry_row_shell(s, p, e, active, q, w, fulltext, unhide)
        .on_key(move |s: &mut H, ev, tx: &mut Tx| crate::row_key(s, &keyed, ev, tx))
        .on_pointer_move_local(move |s: &mut H, ev: PointerEvent, tx: &mut Tx| crate::row_pointer_move(s, &hover, ev, tx))
        .on_press_tx(move |s: &mut H, tx: &mut Tx| crate::run_action(s, action.clone(), tx));
    if let Action::Session(id) = &e.action {
        let id = id.clone();
        r.on_drag(move |s: &mut H, d, _: &mut Tx| crate::row_drag(s, &id, d.phase))
    } else {
        r
    }
}

#[allow(clippy::too_many_arguments)]
fn entry_row_shell(s: &dyn SwitcherHost, p: &Pal, e: &Entry, active: bool, q: &str, w: f32, fulltext: &[FullTextRow], unhide: Option<(El, f32)>) -> El {
    let sw = s.switcher();
    let (lead, trailing) = match &e.action {
        Action::Session(id) => session_parts(s, p, e, id, s.project(&e.project), None),
        Action::RemoteSession { server, id } => {
            let remote = sw.remotes.iter().find(|r| r.server == *server);
            session_parts(s, p, e, id, remote.and_then(|r| r.project(&e.project)), remote.and_then(|r| r.session(id)))
        }
        Action::Project { server, .. } => (Some(s.session_avatar(p, project_of(s, server, &e.project), &e.title, false, false)), None),
        Action::Command(_) => (None, command_keys(p, e)),
        Action::File(_) | Action::Setting(_) => (None, None),
    };
    let found_snippet = snippet(e, q, fulltext);
    let unhide_w = unhide.as_ref().map_or(0.0, |(_, uw)| uw + 8.0);
    let indent = if lead.is_some() { LEAD_W } else { 0.0 };
    let main = match &e.action {
        Action::File(path) => file_main(p, path, q),
        _ => {
            let trailing_w = trailing.as_ref().map_or(0.0, |(_, tw)| tw + 8.0) + unhide_w;
            let text_w = w - 12.0 - 14.0 - trailing_w - indent;
            let archived = e.archived;
            let words = match (found_snippet.is_some(), stacked(s, e)) {
                (false, true) => Words::Stacked,
                (true, true) => Words::Title,
                _ => Words::Beside,
            };
            let words = row_text(p, e, q, text_w, archived, words);
            row().key("main").grow(1.0).shrink().min_w(0.0).gap(8.0).center_y().children(lead).child(words)
        }
    };
    let ends = |line: El| line.children(trailing.map(|(el, _)| el)).children(unhide.map(|(el, _)| el));
    let Some(found) = found_snippet else {
        return ends(option_shell(p, e, active, row().h(height(s, e, q, fulltext)).gap(8.0).center_y()).child(main));
    };
    let title_line = ends(row().key("line").w_full().h(LINE_H).gap(8.0).center_y().child(main));
    let context = snippet_line(p, found).pl(indent).pr(unhide_w);
    option_shell(p, e, active, col().h(SNIPPET_H).pt(SNIPPET_PAD).gap(SNIPPET_GAP))
        .description(found.snippet.text.clone())
        .child(title_line)
        .child(context)
}

fn option_shell(p: &Pal, e: &Entry, active: bool, shell: El) -> El {
    shell
        .key(format!("sw-{}", e.key))
        .role("option")
        .label(e.title.clone())
        .focus_selected(active)
        .w_full()
        .pl(8.0)
        .pr(6.0)
        .radius(6.0)
        .fill(if active { p.hover } else { Color::TRANSPARENT })
        .border(if active && p.forced { 2.0 } else { 0.0 }, p.text)
        .focusable(true)
        .focus_fill(if active { Color::TRANSPARENT } else { p.hover })
        .no_focus_ring()
        .transition(Transition::none())
        .motion(Spring::NONE)
}

fn project_of<'a>(s: &'a dyn SwitcherHost, server: &ServerKey, id: &str) -> Option<&'a Project> {
    if *server == s.active_server() {
        return s.project(id);
    }
    s.switcher().remotes.iter().find(|r| r.server == *server).and_then(|r| r.project(id))
}

fn unhide_target(s: &dyn SwitcherHost, e: &Entry) -> Option<(ServerKey, String)> {
    if !matches!(s.switcher().mode, SwitcherMode::Sessions | SwitcherMode::Archived | SwitcherMode::QuickOpen) {
        return None;
    }
    let (server, id) = match &e.action {
        Action::Session(id) => (s.active_server(), id.clone()),
        Action::RemoteSession { server, id } => (server.clone(), id.clone()),
        _ => return None,
    };
    s.is_session_hidden(&server, &id).then_some((server, id))
}

fn unhide_button_shell(p: &Pal) -> (El, f32) {
    let label = t!("sidebar.recent.unhide");
    let w = rune::text::measure(label, &[], UI, None).0 + 16.0;
    let button = row()
        .key("unhide")
        .role("button")
        .label(label.to_owned())
        .w(w)
        .h(24.0)
        .px(8.0)
        .center_y()
        .radius(6.0)
        .focus_inset(p)
        .hover(p.hover)
        .press(p.pressed)
        .child(text(label.to_owned()).font(UI).color(p.muted));
    (button, w)
}

fn unhide_button<H: SwitcherHost + 'static>(s: &H, p: &Pal, e: &Entry) -> Option<(El, f32)> {
    let (server, id) = unhide_target(s, e)?;
    let (shell, w) = unhide_button_shell(p);
    let button = shell.on_press_tx(move |s: &mut H, tx: &mut Tx| crate::unhide_and_close(s, &server, &id, tx));
    Some((button, w))
}

pub fn snippet_line(p: &Pal, r: &FullTextRow) -> El {
    snippet_line_parts(p, r.kind, &r.snippet, r.more)
}

pub fn snippet_line_parts(p: &Pal, kind: FullTextKind, snippet: &Snippet, more: usize) -> El {
    let (body, spans) = context_text(snippet);
    let spans: Vec<Span> = spans.into_iter().map(|(start, end)| Span::new(start, end).color(p.accent)).collect();
    let mut line = row().key("snippet").w_full().min_w(0.0).h(LINE_H).gap(6.0).center_y();
    if kind == FullTextKind::Draft {
        line = line.child(text(t!("rune.search.draft")).key("kind").font(UI_SMALL).color(p.muted));
    }
    line = line.child(text(body).key("context").font(UI_SMALL).color(p.faint).spans(spans).truncate_fade().grow(1.0).shrink().min_w(0.0).dir(Direction::Auto));
    if more > 0 {
        line = line.child(text(format!("+{more}")).key("more").ml(2.0).font(META).color(p.muted));
    }
    line
}

fn context_text(snippet: &Snippet) -> (String, Vec<(usize, usize)>) {
    let dots = ['.', '\u{2026}', ' '];
    let mut words = snippet.text.as_str();
    if snippet.cut_after {
        words = words.trim_end_matches(dots);
    }
    let skip = if snippet.cut_before { words.len() - words.trim_start_matches(dots).len() } else { 0 };
    let words = &words[skip..];
    let lead = if snippet.cut_before { "\u{2026}" } else { "" };
    let tail = if snippet.cut_after { "\u{2026}" } else { "" };
    let marks = snippet
        .marks
        .iter()
        .filter_map(|m| {
            let (start, end) = (m.start.max(skip) - skip, m.end.min(skip + words.len()).saturating_sub(skip));
            (start < end).then(|| (start + lead.len(), end + lead.len()))
        })
        .collect();
    (format!("{lead}{words}{tail}"), marks)
}

#[derive(Clone, Copy, PartialEq)]
enum Words {
    Beside,
    Stacked,
    Title,
}

fn row_text(p: &Pal, e: &Entry, q: &str, w: f32, archived: bool, words: Words) -> El {
    let fade = |c: Color| if archived { c.alpha(c.a * 0.7) } else { c };
    let title = highlighted(&e.title, q, UI, fade(p.text), p.accent).truncate().dir(Direction::Auto);
    let described = if matches!(e.action, Action::Project { .. }) { Direction::Ltr } else { Direction::Auto };
    if words == Words::Stacked {
        return col()
            .key("words")
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .gap(1.0)
            .child(title.shrink().min_w(0.0))
            .child(highlighted(&e.description, q, UI, fade(p.faint), p.accent).truncate().shrink().min_w(0.0).dir(described));
    }
    let bare = words == Words::Title;
    let mut words = row().key("words").grow(1.0).shrink().min_w(0.0).gap(6.0).center_y();
    if e.description.is_empty() || bare {
        return words.child(title.shrink().min_w(0.0));
    }
    words = words.child(row().key("title").max_w((w * 0.6).max(0.0)).center_y().child(title.shrink().min_w(0.0)));
    words.child(highlighted(&e.description, q, UI, fade(p.faint), p.accent).truncate().grow(1.0).shrink().min_w(0.0).dir(described))
}

fn session_parts(s: &dyn SwitcherHost, p: &Pal, e: &Entry, id: &str, project: Option<&Project>, remote: Option<&SessionInfo>) -> (Option<El>, Option<(El, f32)>) {
    let marks = s.session_marks(id);
    let unread = match remote {
        Some(info) => info.unread(),
        None => !marks.busy && (marks.attention || (marks.unread && !s.is_session_open(id))),
    };
    let avatar = s.session_avatar(p, project, &e.description, e.open, unread);
    if marks.busy {
        let ring = row().key("meta").size(14.0, 16.0).center().child(activity_ring(p));
        return (Some(avatar), Some((ring, 14.0)));
    }
    let meta = e.updated.map(|at| {
        let ago = relative_time(s.now_ms(), at);
        let w = width_in(&ago, &[], META, ui_direction());
        let full = opencode_i18n::date::format(opencode_i18n::date::Style::MonthDayYearTime, opencode_ui::style::moment(rune::LocalTime::at(at)));
        (text(ago).key("meta").font(META).color(p.muted).help(full), w)
    });
    (Some(avatar), meta)
}

pub fn relative_time(now: i64, then: i64) -> String {
    let (s, m, h, d) = {
        let s = (now - then).div_euclid(1000);
        (s, s.div_euclid(60), s.div_euclid(3600), s.div_euclid(86_400))
    };
    match () {
        _ if s < 60 => t!("common.time.justNow").into(),
        _ if m < 60 => t!("common.time.minutesAgo.short", count = m),
        _ if h < 24 => t!("common.time.hoursAgo.short", count = h),
        _ if d < 7 => t!("common.time.daysAgo.short", count = d),
        _ => {
            let (at, today) = (rune::LocalTime::at(then), rune::LocalTime::at(now));
            let style = if at.year == today.year { opencode_i18n::date::Style::MonthDay } else { opencode_i18n::date::Style::MonthDayYear };
            opencode_i18n::date::format(style, opencode_ui::style::moment(at))
        }
    }
}

fn command_keys(p: &Pal, e: &Entry) -> Option<(El, f32)> {
    let chord = match e.action {
        Action::Command(id) => opencode_ui::keymap::sequence::first(id),
        _ => None,
    };
    let caps = match (chord, e.hint, e.chord) {
        (Some(strokes), _, _) => opencode_ui::keymap::sequence::caps(&strokes),
        (_, Some(bind), _) if !bind.keycaps().is_empty() => bind.keycaps(),
        (_, _, Some(chord)) => keymap_caps(chord),
        _ => return None,
    };
    let w = caps.iter().map(|c| width_in(&c.to_uppercase(), &[], KEYMAP_LABEL, Direction::Ltr).max(6.0) + 8.0).sum::<f32>() + 2.0 * (caps.len() as f32 - 1.0);
    Some((keymap_chips(p, caps).key("hint"), w))
}

fn file_main(p: &Pal, path: &str, q: &str) -> El {
    let (dir, name) = (opencode_kit::path::parent(path), opencode_kit::path::basename(path));
    let dir = format!("{dir}/");
    row()
        .key("main")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(8.0)
        .center_y()
        .child(icon(file_icons::file(name), 16.0).key("icon").color(p.text))
        .child(
            row()
                .key("path")
                .shrink()
                .min_w(0.0)
                .center_y()
                .dir(Direction::Ltr)
                .child(highlighted(&dir, q, UI, p.muted, p.accent).truncate().shrink().min_w(0.0))
                .child(highlighted(name, q, UI, p.text, p.accent).min_w(width_in(name, &match_span(name, q, p.accent).into_iter().collect::<Vec<_>>(), UI, Direction::Ltr))),
        )
}