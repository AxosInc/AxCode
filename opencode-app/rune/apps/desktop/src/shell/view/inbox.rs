use super::*;
use std::rc::Rc;

use crate::inbox_model::{Entry, InboxStatus, age};
use crate::inbox_order::{Folds, Group, Order};
use crate::popup::{self, Item, Menu};
use crate::restore::{InboxUi, WorkingPlacement};
use crate::tabs::pins::{self, PinRef};
use opencode_i18n::t;


const TITLE: TextStyle = TextStyle::new(13.0, 500.0).lh(16.0).tracking(-0.04);
const LINE: TextStyle = TextStyle::new(13.0, 440.0).lh(16.0).tracking(-0.04);
const HEADER: TextStyle = TextStyle::new(13.0, 500.0).lh(16.0);
const AGE: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0).tracking(-0.04).features("\"tnum\"");
const BUTTON: TextStyle = TextStyle::new(13.0, 440.0).lh(20.0).tracking(-0.04).features("\"tnum\"");
const TURN: Curve = Curve::tween(0.15, Easing::cubic(0.4, 0.0, 0.2, 1.0));

pub(crate) fn inbox(s: &App, p: &Pal, inset: (f32, f32)) -> El {
    if s.sidebar_inbox.loading() {
        return col().key("sidebar-inbox").role("list").label_static(t!("settings.general.row.interfaceMode.inbox")).w_full().grow(1.0).shrink().min_h(0.0).child(
            row().key("inbox-loading").w_full().padding(8.0).justify_center().child(rune_kit::Loader::new().build(crate::palette::kit(p))),
        );
    }
    let order = s.inbox_order();
    let ui = s.kernel.slots.get(&crate::restore::RESTORE).inbox;
    let drafts = Rc::new(draft_ids(s));
    let items = Rc::new(items(&order, ui, drafts.len()));
    let n = items.len();
    let pb = if matches!(items.last(), Some(Line::Card { .. } | Line::Draft { .. } | Line::More | Line::Toggle(_))) { 14.0 } else { 4.0 };
    let version = (order.generation, ui, drafts.as_slice().to_vec());
    let (keys, built, pal) = (items.clone(), items.clone(), *p);
    let (key_order, built_order) = (order.clone(), order.clone());
    let (key_drafts, built_drafts) = (drafts.clone(), drafts.clone());
    let epoch = epoch(&items, &order);
    let built_epoch = epoch.clone();
    let list = col()
        .key("content")
        .w_full()
        .pb(pb)
        .growth(rune::GrowthSpec::default())
        .virtual_rows(
            n,
            CARD_H + 2.0,
            move |_: &App, i| keys[i].key(&key_order, &key_drafts, &epoch).into(),
            move |s: &App, i| {
                let item = &built[i];
                el().w_full().pt(space_above(&built, i)).child(item.build(s, &pal, &built_order, &built_drafts, &built_epoch))
            },
        )
        .virtual_rows_version(version);
    col()
        .key("sidebar-inbox")
        .role("list")
        .label_static(t!("settings.general.row.interfaceMode.inbox"))
        .focus_group()
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .on_key(|s: &mut App, ev: &rune::KeyEvent, tx: &mut Tx| {
            if ev.mods != rune::Mods::default() || !matches!(ev.key, rune::Key::Home | rune::Key::End) {
                return false;
            }
            let Some((row, key)) = end_key(s, ev.key == rune::Key::End) else { return false };
            tx.scroll_into_view(row);
            s.sidebar_inbox.focus_next = Some((key, true));
            tx.wake_after(std::time::Duration::ZERO);
            true
        })
        .on_layout_tx(|s: &mut App, r: [f32; 4], tx: &mut Tx| {
            if (s.sidebar_inbox.height - r[3]).abs() > 0.5 {
                s.sidebar_inbox.height = r[3];
            } else {
                tx.live_only();
            }
        })
        .on_secondary_press(|s: &mut App, press: rune::PointerPress, tx: &mut Tx| open_list_menu(s, press, tx))
        .child(scroller(p, "inbox-scroll", list).grow(1.0))
        .children((ui.working_placement == WorkingPlacement::Shelf && !order.group(Group::Working).is_empty()).then(|| working(s, p, &order, inset)))
}

fn open_list_menu(s: &mut App, at: rune::PointerPress, tx: &mut Tx) {
    let placed = s.kernel.slots.get(&crate::restore::RESTORE).inbox.working_placement;
    let option = |at: WorkingPlacement, label: &str| Item::new(at.name(), label).radio(placed == at);
    let places = Menu::new(t!("sidebar.inbox.working.placement"))
        .item(option(WorkingPlacement::Shelf, t!("sidebar.inbox.working.shelf")))
        .item(option(WorkingPlacement::Inline, t!("sidebar.inbox.working.inline")));
    let menu = Menu::new(t!("settings.general.row.interfaceMode.inbox")).submenu("working", t!("sidebar.inbox.working.placement"), places);
    tx.instant();
    popup::open(s, menu, at, tx, |s: &mut App, picked, tx| {
        let at = match picked {
            Some("shelf") => WorkingPlacement::Shelf,
            Some("inline") => WorkingPlacement::Inline,
            _ => return,
        };
        tx.instant();
        s.place_inbox_working(at);
    });
}

const CARD_H: f32 = 54.0;

#[derive(Clone, Copy, Debug)]
enum Line {
    Header(Group),
    Drafts,
    Draft { at: usize, pos: usize, size: usize },
    Card { g: Group, at: usize, pos: usize, size: usize },
    More,
    Empty,
    Toggle(Group),
}

fn items(order: &Order, ui: InboxUi, drafts: usize) -> Vec<Line> {
    let mut out = Vec::new();
    if drafts > 0 {
        out.push(Line::Drafts);
        out.extend((0..drafts).map(|at| Line::Draft { at, pos: at + 1, size: drafts }));
    }
    let card = |out: &mut Vec<Line>, g: Group, shows: &[usize]| {
        let size = shows.len();
        out.extend(shows.iter().enumerate().map(|(k, &at)| Line::Card { g, at, pos: k + 1, size }));
    };
    let folds = Folds::from(ui);
    card(&mut out, Group::Current, &order.shows(Group::Current, folds));
    let needs = order.shows(Group::Needs, folds);
    if !needs.is_empty() {
        out.push(Line::Header(Group::Needs));
        card(&mut out, Group::Needs, &needs);
    }
    let recent = order.shows(Group::Recent, folds);
    if !recent.is_empty() {
        out.push(Line::Header(Group::Recent));
        card(&mut out, Group::Recent, &recent);
        if order.more {
            out.push(Line::More);
        }
    }
    if ui.working_placement == WorkingPlacement::Inline && !order.group(Group::Working).is_empty() {
        out.push(Line::Toggle(Group::Working));
        let shown = order.shows(Group::Working, folds);
        if !shown.is_empty() {
            card(&mut out, Group::Working, &shown);
        }
    }
    if !order.group(Group::Archived).is_empty() {
        out.push(Line::Toggle(Group::Archived));
        card(&mut out, Group::Archived, &order.shows(Group::Archived, folds));
    }
    if order.is_empty() && drafts == 0 {
        out.push(Line::Empty);
    }
    out
}
fn epoch(items: &[Line], order: &Order) -> String {
    items.iter().find_map(|l| match l {
        Line::Card { g: Group::Current, at, .. } => Some(order.rows[*at].id.clone()),
        _ => None,
    }).unwrap_or_default()
}

fn end_key(s: &App, last: bool) -> Option<(String, String)> {
    let order = s.inbox_order();
    let drafts = draft_ids(s);
    let ui = s.kernel.slots.get(&crate::restore::RESTORE).inbox;
    let items = items(&order, ui, drafts.len());
    let epoch = epoch(&items, &order);
    let reach = |l: &Line| match l {
        Line::Card { at, .. } => Some(order.rows[*at].key.clone()),
        Line::Draft { .. } => Some(l.element_key(&order, &drafts)),
        Line::More => Some("inbox-more".to_owned()),
        Line::Header(_) | Line::Drafts | Line::Empty | Line::Toggle(_) => None,
    }
    .map(|key| (l.key(&order, &drafts, &epoch), key));
    let shelf: Vec<&crate::inbox_order::Shown> = if ui.working_placement == WorkingPlacement::Shelf {
        order.shows(Group::Working, Folds::from(ui)).into_iter().map(|at| &order.rows[at]).collect()
    } else {
        Vec::new()
    };
    let shelved = |r: &&crate::inbox_order::Shown| (r.key.clone(), r.key.clone());
    if last {
        shelf.last().map(shelved).or_else(|| items.iter().rev().find_map(reach))
    } else {
        items.iter().find_map(reach).or_else(|| shelf.first().map(shelved))
    }
}
pub(crate) fn reveal(s: &App, key: &str, tx: &mut Tx) {
    let order = s.inbox_order();
    let drafts = draft_ids(s);
    let ui = s.kernel.slots.get(&crate::restore::RESTORE).inbox;
    let items = items(&order, ui, drafts.len());
    let epoch = epoch(&items, &order);
    let card = format!("ib-{key}");
    let row = items
        .iter()
        .find(|l| match l {
            Line::Card { at, .. } => order.rows[*at].key == card,
            Line::Draft { at, .. } => drafts[*at] == key,
            _ => false,
        })
        .map(|l| l.key(&order, &drafts, &epoch));
    tx.scroll_into_view(row.unwrap_or(card));
}

fn space_above(items: &[Line], i: usize) -> f32 {
    let Some(prev) = i.checked_sub(1).map(|j| items[j]) else { return 0.0 };
    match (prev, items[i]) {
        (Line::Card { .. } | Line::More | Line::Draft { .. } | Line::Toggle(_), Line::Header(_) | Line::Toggle(_)) => 12.0,
        (Line::Draft { .. }, Line::Card { .. }) => 12.0,
        (Line::Card { g: above, .. }, Line::Card { g, .. }) if above != g => 12.0,
        (Line::Header(_) | Line::Drafts | Line::Toggle(_), _) | (_, Line::More) => 8.0,
        _ => 2.0,
    }
}

impl Line {
    fn key(&self, order: &Order, drafts: &[String], epoch: &str) -> String {
        if epoch.is_empty() {
            return format!("line-{}", self.element_key(order, drafts));
        }
        format!("line-{}@{epoch}", self.element_key(order, drafts))
    }

    fn element_key(&self, order: &Order, drafts: &[String]) -> String {
        match self {
            Line::Header(g) | Line::Toggle(g) => format!("inbox-{}-header", group_id(*g)),
            Line::Drafts => "inbox-drafts-header".into(),
            Line::Draft { at, .. } => format!("ib-{}", drafts[*at]),
            Line::Card { at, .. } => order.rows[*at].key.clone(),
            Line::More => "inbox-more".into(),
            Line::Empty => "inbox-empty".into(),
        }
    }

    fn build(&self, s: &App, p: &Pal, order: &Order, drafts: &[String], current_epoch: &str) -> El {
        match *self {
            Line::Header(g) => header(p, group_id(g), group_label(g)),
            Line::Drafts => header(p, "drafts", t!("sidebar.inbox.section.drafts")),
            Line::Draft { at, pos, size } => match s.tab(&drafts[at]) {
                Some(tab) => draft_card(s, p, tab).position_in_set(pos, size),
                None => el().key(self.element_key(order, drafts)).h(CARD_H),
            },
            Line::Toggle(Group::Archived) => {
                let open = s.kernel.slots.get(&crate::restore::RESTORE).inbox.archived_expanded;
                toggle_header(s, p, Group::Archived, open, false).on_press_tx(|s: &mut App, tx: &mut Tx| {
                    if !tx.by_keys() { s.sidebar_inbox.focus.note_pointer(); }
                    tx.instant();
                    s.toggle_inbox_archived();
                })
            }
            Line::Toggle(_) => working_header(s, p, s.kernel.slots.get(&crate::restore::RESTORE).inbox.working_expanded),
            Line::Card { g, at, pos, size } => match s.inbox_entry_of(&order.rows[at]) {
                Some(e) => card(s, p, &e, false, g, current_epoch).position_in_set(pos, size),
                None => el().key(self.element_key(order, drafts)).h(CARD_H),
            },
            Line::More => {
                let label = if s.kernel.slots.get(&crate::restore::RESTORE).inbox.recent_expanded { t!("sidebar.inbox.showLess") } else { t!("sidebar.inbox.showMore") };
                ghost_button(p, "inbox-more", label).on_press_tx(|s: &mut App, tx: &mut Tx| {
                    if !tx.by_keys() { s.sidebar_inbox.focus.note_pointer(); }
                    tx.instant();
                    let opening = !s.kernel.slots.get(&crate::restore::RESTORE).inbox.recent_expanded;
                    s.toggle_inbox_recent();
                    let order = s.inbox_order();
                    let first = order.pinned + crate::inbox_model::RECENT_LIMIT;
                    let brought = order.group(Group::Recent).len().saturating_sub(first);
                    let near = brought as f32 * (CARD_H + 2.0) <= 1.5 * s.sidebar_inbox.height;
                    if opening && !near && let Some(row) = order.group(Group::Recent).get(first) {
                        tx.focus(row.key.clone(), s.sidebar_inbox.focus.ring());
                    }
                })
            }
            Line::Empty => col().key("inbox-empty").w_full().px(6.0).py(8.0).child(text(t!("sidebar.inbox.empty")).font(TextStyle::new(13.0, 440.0).lh(16.0)).color(p.faint).wrap().w_full()),
        }
    }
}

fn group_id(g: Group) -> &'static str {
    match g {
        Group::Current => "current",
        Group::Needs => "needs",
        Group::Recent => "recent",
        Group::Working => "working",
        Group::Archived => "archived",
    }
}

fn group_label(g: Group) -> &'static str {
    match g {
        Group::Needs => t!("sidebar.inbox.section.needsAttention"),
        Group::Working => t!("sidebar.inbox.section.working"),
        Group::Archived => t!("sidebar.inbox.section.archived"),
        Group::Current | Group::Recent => t!("sidebar.inbox.section.recent"),
    }
}

fn scroller(p: &Pal, key: &str, content: El) -> El {
    session_view::scroller::scroller(key).build::<App>(p, col().w_full().shrink().min_h(0.0), content)
}

fn working(s: &App, p: &Pal, order: &Order, inset: (f32, f32)) -> El {
    let ui = s.kernel.slots.get(&crate::restore::RESTORE).inbox;
    let open = ui.working_expanded;
    let shown = order.shows(Group::Working, Folds::from(ui));
    let mut shelf = col()
        .key("inbox-working")
        .role("group")
        .label_static(t!("sidebar.inbox.section.working"))
        .w_full()
        .gap(8.0)
        .pt(7.0)
        .child(el().key("inbox-working-rule").absolute(1.0 - inset.0, 0.0).w(*s.sidebar_w - 2.0 + 8.0).h(1.0).fill(p.border_muted))
        .child(working_header(s, p, open));
    if s.sidebar_inbox.height > 0.0 {
        shelf = shelf.max_h(s.sidebar_inbox.height * 0.4);
    }
    if !shown.is_empty() {
        let rows = col()
            .key("content")
            .w_full()
            .gap(2.0)
            .children(shown.into_iter().filter_map(|at| s.inbox_entry_of(&order.rows[at])).map(|e| card(s, p, &e, true, Group::Working, "")));
        shelf = shelf.child(scroller(p, "inbox-working-rows", rows));
    }
    shelf
}

fn header(p: &Pal, id: &str, label: &str) -> El {
    row().key(format!("inbox-{id}-header")).h(24.0).w_full().px(8.0).gap(6.0).center_y().child(text(label).font(HEADER).color(p.muted).truncate())
}

fn working_header(s: &App, p: &Pal, open: bool) -> El {
    toggle_header(s, p, Group::Working, open, !open).on_press_tx(|s: &mut App, tx: &mut Tx| {
        if !tx.by_keys() { s.sidebar_inbox.focus.note_pointer(); }
        tx.instant();
        s.toggle_inbox_working();
    })
}

fn toggle_header(s: &App, p: &Pal, g: Group, open: bool, shimmer: bool) -> El {
    let label = if shimmer {
        session_view::working::shimmer(s, p, group_label(g), HEADER, 0.0)
    } else {
        text(group_label(g)).key("label").font(HEADER).color(p.muted).group_color(p.text)
    };
    row()
        .key(format!("inbox-{}-header", group_id(g)))
        .role("button")
        .label_static(group_label(g))
        .expanded(open)
        .h(24.0)
        .w_full()
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(6.0)
        .focus_inset(p)
        .hover_group()
        .child(label)
        .child(
            icon(&ic::FILL_TRIANGLE_DOWN, 14.0)
                .key("chevron")
                .color(p.muted)
                .group_color(p.text)
                .rotate(if open { 0.0 } else { -std::f32::consts::FRAC_PI_2 }).mirror_in_rtl()
                .rotate_motion(TURN),
        )
}

fn ghost_button(p: &Pal, key: &str, label: &str) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .h(28.0)
        .w_full()
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(6.0)
        .focus_inset(p)
        .hover(p.hover)
        .press(p.pressed)
        .child(text(label).font(BUTTON).color(p.muted))
}

fn card(s: &App, p: &Pal, e: &Entry<'_>, in_shelf: bool, group: Group, card_epoch: &str) -> El {
    let info = e.session;
    let selected = s.inbox_selected(e);
    let project = e.project;
    let name = project_or_dir(project, &info.directory);
    let title = crate::tabs::tab_title(&info.title);
    let mut place = row()
        .key("place")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(8.0)
        .center_y()
        .clip_soft(0.0)
        .child(text(name.clone()).font(LINE).color(p.muted).shrink().min_w(0.0).truncate().dir(rune::Direction::Auto));
    if e.worktree {
        place = place.child(icon(&ic::OUTLINE_WORKTREE, 16.0).key("worktree").color(p.icon_muted).help(info.directory.clone()).help_side(rune::Side::Right));
    }
    if let Some(branch) = e.branch {
        place = place.child(icon(&ic::BRANCH, 16.0).key("branch").color(p.icon_muted).help(branch.to_owned()).help_side(rune::Side::Right));
    }
    let server = crate::servers::runtime::tag(e.server).map(|name| {
        el().key("server").absolute(0.0, 0.0).size(16.0, 16.0).center().label(name.clone()).help(name).help_side(rune::Side::Right).child(icon(&SERVER, 16.0).color(p.icon_muted))
    });
    let mut end = row().key("end").gap(6.0).center_y();
    match e.status {
        InboxStatus::Ready => {}
        InboxStatus::Working => end = end.child(activity_ring(p)),
        status => {
            let fill = match status {
                InboxStatus::Approval | InboxStatus::Input => p.warning,
                InboxStatus::Failed => p.danger,
                _ => p.bg_accent,
            };
            end = end.child(el().key("dot").size(7.0, 7.0).radius(3.5).fill(fill));
        }
    }
    if let Some(label) = age(e.status, e.since, *s.now_ms) {
        end = end.child(text(label).key("age").font(AGE).color(p.faint));
    }
    let key = e.key();
    let (id, menu_id) = (key.clone(), key.clone());
    let archived = info.archived.is_some();
    let pin = pins::state(s).doc.is_pinned(&PinRef::new(e.server.clone(), info.id.clone())).then(|| icon(&PIN, 16.0).key("pin").color(p.icon_muted).label_static(t!("sidebar.recent.pinned")));
    let card_key = format!("ib-{key}");
    let follow_key = card_key.clone();
    let card_epoch = card_epoch.to_owned();
    let mut card = col()
        .key(card_key)
        .role("button")
        .label(title.clone())
        .w_full()
        .h(54.0)
        .padding(8.0)
        .gap(6.0)
        .radius(6.0)
        .focus_inset(p)
        .focusable(true)
        .focus_selected(selected)
        .on_focus_change(move |s: &mut App, focused: bool, tx: &mut Tx| {
            if s.tab_layout() != crate::layout_state::TabLayout::Inbox {
                tx.live_only();
                return;
            }
            if focused {
                let order = crate::session::inbox::focus::visible_card_keys(s);
                let _ = crate::session::inbox::focus::step(
                    &mut s.sidebar_inbox.focus,
                    crate::session::inbox::focus::FocusEvent::Focused {
                        key: follow_key.clone(),
                        group,
                        in_shelf,
                        epoch: card_epoch.clone(),
                        order,
                        ring: tx.focus_visible(),
                    },
                );
                tx.live_only();
                return;
            }
            let suppressed = s.composer.focused || s.settings_open() || s.popup.is_open() || tx.focused() == Some("prompt");
            let ui = s.kernel.slots.get(&crate::restore::RESTORE).inbox;
            let order = s.inbox_order();
            let folds = Folds::from(ui);
            let (now_group, now_in_shelf) = crate::session::inbox::focus::card_location(&order, folds, ui.working_placement, &follow_key);
            let now_drafts = draft_ids(s);
            let now_items = items(&order, ui, now_drafts.len());
            let now_epoch = epoch(&now_items, &order);
            let now_order = crate::session::inbox::focus::visible_card_keys_from(&order, ui, &now_drafts);
            let effects = crate::session::inbox::focus::step(
                &mut s.sidebar_inbox.focus,
                crate::session::inbox::focus::FocusEvent::Blurred {
                    key: &follow_key,
                    now_group,
                    now_in_shelf,
                    now_epoch: &now_epoch,
                    now_order: &now_order,
                    suppressed,
                },
            );
            if effects.is_empty() {
                tx.live_only();
                return;
            }
            for effect in effects {
                let crate::session::inbox::focus::FocusEffect::Focus { key, ring, scroll } = effect;
                if scroll {
                    if let Some(entry_key) = key.strip_prefix("ib-") {
                        reveal(s, entry_key, tx);
                    }
                    s.sidebar_inbox.focus_next = Some((key.clone(), ring));
                    tx.wake_after(std::time::Duration::ZERO);
                }
                tx.focus(key, ring);
            }
        })
        .on_press_tx(move |s: &mut App, tx: &mut Tx| {
            if !tx.by_keys() { s.sidebar_inbox.focus.note_pointer(); }
            s.open_inbox_session(&id, tx);
        })
        .on_secondary_press(move |s: &mut App, press: rune::PointerPress, tx: &mut Tx| {
            s.sidebar_inbox.focus.note_pointer();
            open_menu(s, &menu_id, archived, press, tx);
        })
        .child(
            row()
                .key("head")
                .w_full()
                .h(16.0)
                .gap(8.0)
                .center_y()
                .child(el().key("avatar").size(16.0, 16.0).center().child(crate::icons::badge(s, p, project, &name)))
                .child(text(title).font(TITLE).color(p.text).grow(1.0).shrink().min_w(0.0).truncate().dir(rune::Direction::Auto))
                .children(pin),
        )
        .child(row().key("sub").w_full().h(16.0).pl(24.0).gap(8.0).center_y().children(server).child(place).child(end));
    if matches!(&*s.route, Route::Session { id: r, server } if server == e.server && s.root_of(r) == info.id) {
        card = card.matched(format!("{}-{key}", super::tab_strip::ACTIVE)).matched_crop();
        if let Some(spring) = s.switch_spring() {
            card = card.motion(spring);
        }
    }
    if selected {
        card = card.fill(p.pressed);
    } else {
        card = card.hover(p.hover);
    }
    if archived && !selected && !e.waiting() {
        card = card.opacity(0.5);
    }
    card
}

fn open_menu(s: &mut App, key: &str, archived: bool, at: rune::PointerPress, tx: &mut Tx) {
    crate::session_menu::hydrate(s);
    let (server, id) = s.inbox_target(key);
    let pin = PinRef::new(server.clone(), id.clone());
    let pinned = pins::state(s).doc.is_pinned(&pin);
    let target = crate::session_menu::Target::on(&server, &id, crate::session_menu::Spot::Row);
    let read = crate::servers::runtime::with_server(s, &server, |s| crate::session_menu::lines(s, &target).into_iter().find_map(|line| match line {
        crate::session_menu::Line::Item(i) if matches!(i.id, "read" | "unread") => Some(Item::new(i.id, i.title)),
        _ => None,
    })).flatten();
    let regenerating = s.kernel.slots.get(&crate::session_menu::MENUS).generating(&server, &id);
    let subagent = crate::servers::runtime::with_server(s, &server, |s| s.session(&id).is_some_and(|i| i.parent.is_some())).unwrap_or(false);
    let copy_sub = crate::servers::runtime::with_server(s, &server, |s| crate::session_menu::copy::submenu(s, &server, &id)).flatten();
    let mut menu = Menu::new(t!("command.category.session"))
        .item(Item::new("rename", t!("common.rename")).enabled(!regenerating))
        .item(Item::new("regenerate-title", t!("common.regenerateTitle")).enabled(!subagent && !regenerating))
        .item(Item::new("pin", if pinned { t!("sidebar.recent.unpin") } else { t!("sidebar.recent.pin") }))
        .items(read)
        .separator();
    if let Some(crate::session_menu::Line::Sub { id: sub_id, title, menu: sub }) = copy_sub {
        menu = menu.submenu(sub_id, title, sub);
    }
    let menu = menu
        .item(Item::new("export", format!("{}\u{2026}", t!("common.export"))).enabled(!s.exporting(&server, &id)))
        .separator()
        .item(if archived { Item::new("unarchive", t!("sidebar.inbox.unarchive")) } else { Item::new("archive", t!("common.archive")) })
        .item(Item::new("delete", format!("{}…", t!("common.delete"))));
    let key = key.to_owned();
    tx.instant();
    popup::open(s, menu, at, tx, move |s: &mut App, picked, tx| {
        tx.instant();
        match picked {
            Some("pin") => pins::update(s, |doc| if pinned { doc.unpin(&pin) } else { doc.pin(pin) }),
            Some("rename") => s.open_rename_dialog(&target),
            Some(action @ ("regenerate-title" | "export" | "read" | "unread")) => crate::session_menu::run(s, &target, action, tx),
            Some(action) if action.starts_with("copy:") => crate::session_menu::run(s, &target, action, tx),
            Some("archive") => s.on_inbox_row(&key, |s, id| s.archive_session(id, tx)),
            Some("unarchive") => s.on_inbox_row(&key, |s, id| s.unarchive_session(id)),
            Some("delete") => {
                let (server, id) = s.inbox_target(&key);
                s.ask_delete_on(&server, &id);
            }
            _ => {}
        }
    });
}

pub(crate) fn draft_ids(s: &App) -> Vec<String> {
    s.tabs
        .iter()
        .rev()
        .filter(|t| t.is_draft() && s.tab_visible(t) && (matches!(&*s.route, Route::Draft(id) if *id == t.id) || s.draft_has_content(&t.id)))
        .map(|t| t.id.clone())
        .collect()
}

fn draft_card(s: &App, p: &Pal, tab: &crate::tabs::Tab) -> El {
    let selected = matches!(&*s.route, Route::Draft(id) if *id == tab.id);
    let project = (tab.server == crate::servers::runtime::current()).then(|| s.project_at(&tab.directory)).flatten();
    let name = project_or_dir(project, &tab.directory);
    let words = s.draft_text(&tab.id).unwrap_or_default();
    let title = words.trim().lines().next().filter(|l| !l.trim().is_empty()).map_or_else(|| t!("command.session.new").to_owned(), |l| l.trim().to_owned());
    let (open, menu) = (tab.uid(), tab.uid());
    let card = col()
        .key(format!("ib-{}", tab.id))
        .role("button")
        .label(title.clone())
        .w_full()
        .h(CARD_H)
        .padding(8.0)
        .gap(6.0)
        .radius(6.0)
        .focus_inset(p)
        .focusable(true)
        .focus_selected(selected)
        .on_press_tx(move |s: &mut App, tx: &mut Tx| s.select_tab(&open, tx))
        .on_secondary_press(move |s: &mut App, press: rune::PointerPress, tx: &mut Tx| {
            let uid = menu.clone();
            tx.instant();
            popup::open(s, Menu::new(t!("sidebar.inbox.section.drafts")).item(Item::new("discard", t!("sidebar.inbox.discardDraft"))), press, tx, move |s: &mut App, picked, tx| {
                if picked == Some("discard") {
                    tx.instant();
                    s.close_tab(&uid, tx);
                }
            });
        })
        .child(
            row()
                .key("head")
                .w_full()
                .h(16.0)
                .gap(8.0)
                .center_y()
                .child(el().key("avatar").size(16.0, 16.0).center().child(crate::icons::badge(s, p, project, &name)))
                .child(text(title).font(TITLE).color(p.text).grow(1.0).shrink().min_w(0.0).truncate().dir(rune::Direction::Auto)),
        )
        .child(row().key("sub").w_full().h(16.0).pl(24.0).center_y().child(text(name).font(LINE).color(p.muted).shrink().min_w(0.0).truncate().dir(rune::Direction::Auto)));
    if selected { card.fill(p.pressed) } else { card.hover(p.hover) }
}

static PIN: Icon = Icon {
    name: "pin",
    view: 16.0,
    body: r#"<path d="M9.5 2.5L13.5 6.5M10.5 3.5L7.5 6.5H5.5L9.5 10.5V8.5L12.5 5.5M7.5 8.5L2.5 13.5" stroke-linecap="round" stroke-linejoin="round" stroke="currentColor"/>"#,
};

static SERVER: Icon = Icon {
    name: "server",
    view: 20.0,
    body: r#"<rect x="3.35547" y="1.92969" width="13.2857" height="16.1429" stroke="currentColor"/><rect x="3.35547" y="11.9297" width="13.2857" height="6.14286" stroke="currentColor"/><rect x="12.8555" y="14.2852" width="1.42857" height="1.42857" fill="currentColor"/><rect x="10" y="14.2852" width="1.42857" height="1.42857" fill="currentColor"/>"#,
};

mod archived_peek_scene {
    use crate::App;
    use crate::layout_state::TabLayout;
    use opencode_kit::model::SessionInfo;

    fn open_archived_peek(s: &mut App) {
        crate::scenes::open_scene(s);
        s.finish_stream();
        s.settings.tab_layout = TabLayout::Inbox;
        *s.layout = crate::layout_state::Shell::at_rest(TabLayout::Inbox);
        let ui = &mut s.kernel.slots.get_mut(&crate::restore::RESTORE).inbox;
        ui.working_expanded = true;
        ui.archived_expanded = false;
        let here = crate::servers::runtime::active(s).clone();
        let t0 = *s.now_ms;
        let dir = s.projects.first().map(|p| p.directory.clone()).unwrap_or_else(|| "/work/demo".into());
        let make = |id: &str, title: &str, updated: i64, archived: Option<i64>| SessionInfo {
            id: id.into(),
            title: title.into(),
            directory: dir.clone(),
            updated,
            idle: Some(updated),
            viewed: Some(updated),
            archived,
            ..SessionInfo::default()
        };
        *s.sessions = vec![make("ses_peek_active", "Active session", t0, None)];
        s.sidebar_inbox.archives.entry(here.clone()).or_default().list = vec![
            make("ses_peek_archived_other", "Other archived session", t0 - 150, Some(t0 + 20)),
            make("ses_peek_archived_selected", "Selected archived session", t0 - 50, Some(t0 + 10)),
        ];
        *s.route = crate::Route::Session { id: "ses_peek_archived_selected".into(), server: here };
        s.sidebar_inbox.heard_sessions();
        crate::inbox_model::settle_now(s, &mut rune::Tx::default());
    }

    rune_register::register!(crate::scenes::SCENE_LIST: crate::scenes::Scene = [
        ("archived-peek", open_archived_peek),
    ]);
}