
use std::cell::Cell;

use opencode_kit::model::project_git;
use opencode_kit::path;

use super::*;
use opencode_i18n::t;

const ONBOARDING: &str = "workspace-onboarding";

thread_local! {
    static USED: Cell<Option<bool>> = const { Cell::new(None) };
}

pub(in crate::shell::view) fn location(s: &App, p: &Pal, width: f32) -> El {
    let dir = s.draft_dir();
    let project = s.draft_project();
    let name = project_or_dir(project, dir);
    let button = trigger(p, "project", t!("session.new.project.trigger.tooltip"))
        .help(t!("session.new.project.trigger.tooltip"))
        .help_keys(crate::keymap::Bind::SelectProject.keycaps())
        .hover(p.hover)
        .press(p.pressed)
        .on_press_tx(|s: &mut App, tx: &mut Tx| {
            tx.instant();
            s.open_project_switcher();
        })
        .child(crate::icons::badge(s, p, project, &name))
        .child(text(name.clone()).font(UI).color(p.muted).group_color(p.text).truncate_fade())
        .child(icon(&ic::CHEVRON_DOWN, 16.0).color(p.icon_muted));
    let server = crate::servers::runtime::active(s);
    let branch = s.sidebar_inbox.branches.get(server, dir);
    let settled = s.sidebar_inbox.branches.settled(server, dir);
    let branch = project.filter(|p| project_git(&p.id) || branch.is_some()).map(|project| {
        if s.draft_creates() {
            return crate::new_worktree::trigger(s, p, branch.unwrap_or_else(|| t!("session.location.noBranch")));
        }
        let label = s.draft_base().or(branch).or_else(|| (settled && !crate::headless()).then(|| t!("session.location.noBranch")));
        let skeleton = label.is_none() && s.sidebar_inbox.branches.skeleton(server, dir);
        let a11y = label.unwrap_or_else(|| t!("session.location.worktree"));
        let id = project.id.clone();
        let onboarding = !used() && !crate::headless();
        let help = if !onboarding { t!("session.location.worktree").to_owned() } else {
            format!("{}\n{}\n{}", t!("workspace.onboarding.title"), t!("workspace.onboarding.description"), t!("session.location.worktree"))
        };
        trigger(p, "location-branch", a11y).busy(skeleton).max_w(220.0).help(help).help_keys(crate::keymap::Bind::LocationSelect.keycaps())
            .hover(p.hover)
            .press(p.pressed)
            .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                s.open_project_worktrees(&id, tx);
            })
            .child(icon(&ic::BRANCH, 16.0).color(p.icon_muted))
            .children(label.map(|l| text(l.to_owned()).dir(rune::Direction::Auto).font(UI).color(p.muted).group_color(p.text).truncate_fade()))
            .children(skeleton.then(|| el().key("branch-skeleton").size(48.0, 8.0).radius(4.0).fill(p.layer2).a11y_hidden()))
            .children(onboarding.then(|| el().key("workspace-onboarding-dot").size(6.0, 6.0).radius(3.0).fill(p.accent)))
    });
    let pickers = row()
        .key("location-pickers")
        .shrink()
        .min_w(0.0)
        .py(6.0)
        .center_y()
        .child(button)
        .children(branch);
    row()
        .key("location")
        .w_full()
        .min_h(36.0)
        .pl(8.0)
        .pr(6.0)
        .gap(12.0)
        .center_y()
        .child(pickers)
        .children((width > 560.0).then(|| folder(p, dir)))
}

fn trigger(p: &Pal, key: &str, label: &str) -> El {
    row().key(key).role("button").label(label.to_owned()).focus_default(p).hover_group_focus().h(28.0).pl(6.0).pr(8.0).gap(6.0).center_y().radius(4.0).shrink().min_w(0.0)
}

fn folder(p: &Pal, dir: &str) -> El {
    let room = rune::memo::layout_with("location-path", |r| r[2] - 6.0).unwrap_or(0.0);
    let row_w = rune::memo::layout_with("location", |r| r[2]).unwrap_or(f32::INFINITY);
    let (shown, minimum) = fit_path(dir, room.max(0.0));
    let path = row()
        .key("location-path-ltr")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .justify_end()
        .center_y()
        .dir(rune::Direction::Ltr)
        .child(text(shown).font(UI).color(p.faint).truncate_head());
    row()
        .key("location-path")
        .grow(1.0)
        .shrink()
        .min_w((0.5 * row_w).min(minimum.ceil() + 6.0))
        .pr(6.0)
        .justify_end()
        .center_y()
        .child(path)
}

fn fit_path(value: &str, width: f32) -> (String, f32) {
    let sep = if value.contains('/') { "/" } else { "\\" };
    let parts: Vec<&str> = value.split(sep).collect();
    let w = |t: &str| super::narrow::text_w(t, UI);
    let first = if parts.first() == Some(&"") { 2 } else { 1 };
    let n = parts.len();
    let candidates: Vec<String> = (0..n.saturating_sub(2 + first))
        .map(|i| parts[..n - 3 - i].iter().copied().chain(["…"]).chain(parts[n - 2..].iter().copied()).collect::<Vec<_>>().join(sep))
        .collect();
    let minimum = candidates.last().cloned().unwrap_or_else(|| value.to_owned());
    let fits = |t: &str| w(t) <= width;
    let shown = if width <= 0.0 || fits(value) { value.to_owned() } else { candidates.iter().find(|c| fits(c)).cloned().unwrap_or_else(|| minimum.clone()) };
    (shown, w(&minimum))
}

fn used() -> bool {
    USED.get().unwrap_or_else(|| {
        let used = crate::storage::json("opencode.global.dat", ONBOARDING).is_some_and(|v| v["used"].as_bool() == Some(true));
        USED.set(Some(used));
        used
    })
}

pub(crate) fn picked(s: &App, dir: &str) {
    let Some(project) = s.project_at(dir) else { return };
    if !s.project_worktrees(&project.id, &project.directory).iter().any(|w| path::trim(w) == path::trim(dir)) {
        return;
    }
    mark_used(s);
}

pub(crate) fn mark_used(s: &App) {
    if used() {
        return;
    }
    USED.set(Some(true));
    if s.persists() {
        crate::storage::set("opencode.global.dat", ONBOARDING, r#"{"used":true}"#.into());
    }
}