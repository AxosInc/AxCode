use crate::popup::MenuButton as _;
#[cfg(not(target_arch = "wasm32"))]
use opencode_feature_infinite::InfiniteHost as _;
use std::cell::Cell;

use super::header_fit::{HeaderFit, Measured};
use super::narrow::text_w;
use super::*;
use crate::session_menu::{Spot, Target};
use opencode_i18n::t;

const SLASH: TextStyle = TextStyle::new(13.0, 440.0).lh(16.0);
const CRUMB: TextStyle = TextStyle::new(13.0, 530.0).lh(16.0).tracking(-0.04);
const TITLE_GAP: f32 = 2.0;

pub(crate) const ANCHOR: &str = "session-header-anchor";

thread_local! {
    static FIT: Cell<HeaderFit> = const { Cell::new(HeaderFit::Full) };
}

fn ancestors<'a>(s: &'a App, info: &'a SessionInfo) -> Vec<&'a SessionInfo> {
    let mut trail = Vec::new();
    let mut seen = vec![info.id.as_str()];
    let mut id = info.parent.as_deref();
    while let Some(pid) = id {
        if seen.contains(&pid) {
            break;
        }
        seen.push(pid);
        let Some(parent) = s.session(pid) else { break };
        trail.push(parent);
        id = parent.parent.as_deref();
    }
    trail.reverse();
    trail
}

pub(super) fn header(s: &App, p: &Pal, info: Option<&SessionInfo>, t: Option<&Transcript>) -> El {
    let c = super::chrome::chrome();
    let inputs = (
        (p.theme, p.generation, p.dark),
        opencode_i18n::locale().id(),
        (c.sidebar_header(), c.lights_end.to_bits(), s.narrow()),
        session_view::style::touch_controls(),
        crate::icons::finish(s),
        opencode_kit::model::project_sandboxes_version(),
        s.kernel.slots.version(&crate::new_worktree::NEW_WORKTREE),
        crate::servers::version(),
        info.map(|i| {
            let dir = s.queue.starts.directory(&i.id).unwrap_or(&i.directory);
            let trail: Vec<_> = ancestors(s, i).into_iter().map(|a| (a.id.clone(), a.title.clone())).collect();
            let generating = s.kernel.slots.get(&crate::session_menu::MENUS).generating(crate::servers::runtime::active(s), &i.id);
            (i.id.clone(), i.parent.clone(), i.title.clone(), dir.to_owned(), i.project.clone(), trail, crate::plugin_host::services::session_version(s, &i.id), generating)
        }),
        crate::plugin_host::surfaces_version(s),
        crate::plugin_host::ui::tooltip::slot_version_any(s, &["slot:session.header:"]),
        (
            s.infinite().token_stats.all_time.total,
            s.infinite().token_stats.ip_tokens.total,
            s.infinite().current_ip.clone(),
        ),
    );
    rune::region_with("session-header", inputs, || header_in(s, p, info, t, ""))
}

pub(crate) fn header_in(s: &App, p: &Pal, info: Option<&SessionInfo>, _t: Option<&Transcript>, scope: &str) -> El {
    let reserve_side = !s.side_open() && s.fixture_run.stage.is_none();
    let dir = info.map(|i| s.queue.starts.directory(&i.id).unwrap_or(&i.directory));
    let project = info.and_then(|i| s.project_for_session_in(i, dir.unwrap_or(&i.directory)));
    let proj = dir.map(|d| super::project_or_dir(project, d)).unwrap_or_default();
    let trail = info.map(|i| ancestors(s, i)).unwrap_or_default();
    let worktree = info.filter(|i| i.parent.is_none()).and(dir).and_then(|d| super::location::worktree_name(s, project, d));
    let fit = fit(s, info, &proj, worktree.as_deref(), scope);
    let compact = fit.compact();

    let mut location = row().key("header-location").gap(0.0).center_y();
    let mut title_box = row().key("header-title").gap(TITLE_GAP).center_y().grow(1.0).min_w(0.0);
    if let Some(info) = info {
        location = location.child(super::location::trigger(s, p, project, &proj, worktree.as_deref(), fit.collapse()));
        location = location.child(slash(p, 1.25, if trail.is_empty() { 3.16 } else { 1.16 }));
        if !trail.is_empty() {
            location = location.shrink().min_w(0.0);
            let last = trail.len() - 1;
            for (idx, ancestor) in trail.into_iter().enumerate() {
                let pid = ancestor.id.clone();
                let key = if idx == last { "parent-crumb".to_owned() } else { format!("ancestor-crumb-{idx}") };
                location = location.child(
                    row()
                        .key(key)
                        .role("button")
                        .label(t!("rune.session.header.openParent", title = title_of(ancestor)))
                        .help(title_of(ancestor))
                        .h(28.0)
                        .px(6.0)
                        .max_w(200.0)
                        .radius(6.0)
                        .shrink()
                        .min_w(0.0)
                        .center_y()
                        .hover(p.hover)
                        .focus_fill(p.hover)
                        .no_focus_ring()
                        .hover_group_focus()
                        .hover_motion(INSTANT, INSTANT)
                        .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                            tx.instant();
                            s.open(&pid, tx);
                        })
                        .child(text(title_of(ancestor)).font(CRUMB).color(p.faint).group_color(p.muted).truncate().shrink().dir(rune::Direction::Auto)),
                );
                location = location.child(slash(p, 1.25, if idx < last { 1.16 } else { 3.16 }));
            }
        }
        if info.parent.is_some() && s.subtree_running(&info.id) {
            title_box = title_box.child(row().key("working").size(16.0, 16.0).ml(4.0).mr(2.0).center().child(activity_ring_sized(p, 16.0)));
        }
        title_box = title_box.children(header_title(s, p, info));
    }
    let crumbs = row().key("crumbs").gap(0.0).center_y().grow(1.0).min_w(0.0).child(location).child(title_box);
    let sid = info.map(|i| i.id.as_str()).unwrap_or("");
    let slots = if info.is_some() { crate::plugin_host::slot_with(s, p, "session.header", sid, true, compact) } else { Vec::new() };
    let actions = row()
        .key("header-actions")
        .ml(6.0)
        .gap(8.0)
        .center_y()
        .children(crate::session_state::status(s, p))
        .children(crate::find::bar(s, p).map(|bar| bar.shrink().min_w(0.0)))
        .children((!crate::headless() && s.fixture_run.stage.is_none()).then(|| crate::surfaces::infinite::header_tokens(s, p, compact)))
        .children(slots)
        .children(s.fixture_run.stage.is_none().then(|| {
            el().key("header-side-slot")
                .ml(-8.0)
                .w(if reserve_side { 36.0 } else { 0.0 })
                .h(28.0)
                .motion(crate::panels::view::SIDE_SPRING)
        }));
    let inset_end = if s.tab_layout().has_sidebar() { 10.0 } else { 12.0 };
    row()
        .key(header_key(scope))
        .h(48.0)
        .pl(10.0)
        .pr(inset_end)
        .center_y()
        .window_drag()
        .motion(crate::panels::view::SIDE_SPRING)
        .child(collapsed_slot(s))
        .child(crumbs)
        .child(actions)
        .children(scope.is_empty().then(|| el().key(ANCHOR).size(0.0, 28.0).pin(None, Some(10.0), Some(inset_end), None)))
}

fn slash(p: &Pal, before: f32, after: f32) -> El {
    text("/").font(SLASH).color(p.icon_faint).ml(before).mr(after)
}

fn fit(s: &App, info: Option<&SessionInfo>, proj: &str, worktree: Option<&str>, scope: &str) -> HeaderFit {
    let Some(info) = info else { return HeaderFit::Full };
    let width = |key: &str| rune::memo::layout_with(&scoped(scope, key), |r| r[2]);
    let Some(location) = width("header-location") else { return HeaderFit::Full };
    let actions = rune::memo::layout_with("header-actions", |r| r[2]).unwrap_or(0.0);
    let limit = if info.parent.is_some() { (rune::memo::layout_with(&header_key(scope), |r| r[2]).unwrap_or(0.0) - 22.0) * 0.6 } else { f32::INFINITY };
    let label = TextStyle::new(13.0, 440.0).lh(16.0).tracking(-0.04);
    let base = Measured {
        location,
        title_box: 0.0,
        title: title_width(s, info),
        project: text_w(proj, label) + 8.0,
        worktree: worktree.map(|w| text_w(w, label) + 8.0),
        limit,
        actions,
    };
    let state = if scope.is_empty() { FIT.get() } else { HeaderFit::Full }.settled(actions);
    let Some(next) = rune::memo::layout_with(&scoped(scope, "header-title"), move |r| state.measured(Measured { title_box: r[2], ..base })) else {
        return HeaderFit::Full;
    };
    if scope.is_empty() {
        FIT.set(next);
    }
    next
}

fn title_width(s: &App, info: &SessionInfo) -> f32 {
    let title = text_w(&title_of(info), CRUMB) + 8.0;
    let root = info.parent.is_none();
    let more = if root { 28.0 } else { 0.0 };
    let working = if !root && s.subtree_running(&info.id) { 16.0 + 4.0 + 2.0 } else { 0.0 };
    let count = 2 + usize::from(root) + usize::from(working > 0.0);
    title + more + working + (count - 1) as f32 * TITLE_GAP
}

pub(super) fn scoped(scope: &str, key: &str) -> String {
    if scope.is_empty() { key.to_owned() } else { format!("{scope}-{key}") }
}

fn header_key(scope: &str) -> String {
    if scope.is_empty() { "session-header".to_owned() } else { scoped(scope, "header") }
}

fn header_title(s: &App, p: &Pal, info: &SessionInfo) -> Vec<El> {
    if info.parent.is_some() {
        return vec![text(title_of(info)).key("title").role("heading").level(1).font(CRUMB).color(p.text).truncate_fade().px(4.0).py(6.0).shrink().min_w(0.0).dir(rune::Direction::Auto)];
    }
    let target = Target::on(crate::servers::runtime::active(s), &info.id, Spot::Header);
    let marked = s.kernel.slots.get(&crate::session_menu::MENUS).on.as_ref() == Some(&target);
    let dots_target = target.clone();
    let title = match crate::session_menu_view::field(s, p, &target, CRUMB) {
        Some(field) => row().key("title").h(28.0).px(4.0).center_y().min_w(0.0).shrink().child(field.focus_return("title-button")),
        None => {
            let begin = target.clone();
            let b = row().key("title-button").role("button").dir(rune::Direction::Auto).label(title_of(info)).h(28.0).px(4.0).center_y().min_w(0.0).shrink().radius(6.0).focus_default(p).hover(p.hover).press(p.pressed).hover_motion(INSTANT, INSTANT)
                .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                    tx.instant();
                    s.begin_rename(&begin);
                })
                .child(if s.kernel.slots.get(&crate::session_menu::MENUS).generating(crate::servers::runtime::active(s), &info.id) {
                    session_view::working::shimmer(s, p, &title_of(info), CRUMB, 0.0).key("title-generating")
                } else {
                    crate::title_change::title(&s.diag.knobs, &format!("title-{}", info.id), title_of(info), CRUMB, p.text)
                });
            let t = row().key("title").dir(rune::Direction::Auto).role("heading").level(1).label(title_of(info)).min_w(0.0).shrink().child(b);
            crate::session_menu::on(t, target)
        }
    };
    let dots = el().key("header-more").role("button").label_static(t!("common.moreOptions")).expanded(marked).size(28.0, 28.0).radius(6.0).center().focus_default(p).hover_motion(INSTANT, INSTANT)
        .menu_button("header-more", move |s: &mut App, tx: &mut Tx| crate::session_menu::open(s, dots_target.clone(), "header-more", tx))
        .child(icon(&ic::OUTLINE_DOTS, 16.0).color(if marked { p.icon } else { p.icon_muted }));
    let dots = if marked { dots.fill(p.pressed) } else { dots.hover(p.hover).press(p.pressed) };
    vec![title, dots]
}