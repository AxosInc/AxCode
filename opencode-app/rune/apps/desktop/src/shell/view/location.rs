
use crate::popup::MenuButton as _;
use opencode_ui::focus::FocusExt;
use rune::{El, TextStyle, Tx, row, text};
use rune_theme_opencode::icons as ic;

use crate::App;
use crate::palette::Pal;

pub const TRIGGER: &str = "location-trigger";

const LABEL: TextStyle = TextStyle::new(13.0, 440.0).lh(16.0).tracking(-0.04);

pub use super::location_card::Location;

pub fn trigger(s: &App, p: &Pal, project: Option<&opencode_kit::model::Project>, name: &str, worktree: Option<&str>, collapse: u8) -> El {
    let open = s.popup.open_at(TRIGGER);
    let ink = if open { p.text } else { p.muted };
    let label = match worktree {
        Some(w) => format!("{name} / {w}"),
        None => name.to_owned(),
    };
    let mut t = row()
        .key(TRIGGER)
        .role("button")
        .label(label.clone())
        .expanded(open)
        .h(28.0)
        .px(6.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .focus_default(p)
        .shrink()
        .min_w(0.0)
        .hover_group()
        .hover_motion(crate::view::INSTANT, crate::view::INSTANT)
        .menu_button(TRIGGER, |s: &mut App, tx: &mut Tx| super::location_card::open_card(s, tx))
        .child(crate::icons::badge(s, p, project, name));
    if collapse < 2 {
        t = t.child(text(name.to_owned()).key("location-project").font(LABEL).color(ink).group_color(p.text).single_line().dir(rune::Direction::Auto));
    }
    if let Some(w) = worktree {
        t = t
            .child(text("/").font(TextStyle::new(13.0, 440.0).lh(16.0)).color(p.icon_faint).mx(-0.5))
            .child(rune::icon(&ic::OUTLINE_WORKTREE, 16.0).color(p.icon_muted));
        if collapse < 1 {
            t = t.child(text(w.to_owned()).key("location-worktree").font(LABEL).color(ink).group_color(p.text).single_line().dir(rune::Direction::Auto));
        }
    }
    if open {
        t.fill(p.hover)
    } else {
        let t = if collapse > 0 { t.help(label) } else { t };
        t.hover(p.hover).press(p.pressed)
    }
}

pub fn worktree_name(s: &App, project: Option<&opencode_kit::model::Project>, dir: &str) -> Option<String> {
    let project = project?;
    if project.id == "global" || opencode_kit::path::same(opencode_kit::path::trim(&project.directory), opencode_kit::path::trim(dir)) {
        return None;
    }
    s.project_worktrees(&project.id, &project.directory)
        .into_iter()
        .filter(|w| opencode_kit::path::contains(w, dir))
        .max_by_key(|w| opencode_kit::path::trim(w).len())
        .map(|w| opencode_kit::path::basename(&w).to_owned())
}