
use opencode_kit::model::Project;
use project_icon::{Finish, Look, Palette, Style};
use rune::{Cx, El, el};
use rune_knobs::{Group, Knob};

use crate::App;
use crate::palette::Pal;

mod stories;

pub const FINISH: Knob = Knob::choice("Icon finish", &Finish::NAMES, 2).about("How project icons catch the light").hints(&[
    "Glossy top band, deep body, shadow",
    "iOS's soft highlight and fading edge",
    "Desktop's flat tile, as before",
]);

pub const GROUP: Group = Group::new("Project icons", "sidebar", &[FINISH]);

rune_register::register!(crate::knobs::GROUP_LIST: Group = [GROUP]);

pub fn finish(s: &App) -> Finish {
    Finish::ALL.get(s.diag.knobs.get(&FINISH).round() as usize).copied().unwrap_or_default()
}

pub fn palette(p: &Pal) -> Palette {
    Palette { dark: p.dark, avatars: p.avatars, fg: p.avatar_fg, tile: p.layer3, ring: p.ring }
}

pub fn prepare(s: &App, cx: &Cx<App>) {
    s.appearance_state.icons.set_scale(cx.env().scale);
    s.appearance_state.icons.set_look(Look::style(Style::Desktop));
    s.appearance_state.icons.set_finish(finish(s));
}

pub fn badge(s: &App, p: &Pal, project: Option<&Project>, name: &str) -> El {
    let pal = palette(p);
    match project {
        Some(x) => s.appearance_state.icons.view(&pal, x, 16.0),
        None => s.appearance_state.icons.view(&pal, project_icon::Project::named(name), 16.0),
    }
}

pub fn tab_badge(s: &App, p: &Pal, project: Option<&Project>, name: &str, shortcut: Option<usize>, show_hints: bool) -> El {
    let pal = palette(p);
    let label = shortcut.map(|n| n.to_string());
    match project {
        Some(x) => s.appearance_state.icons.view_with_label(&pal, x, 16.0, label.as_deref(), show_hints),
        None => s.appearance_state.icons.view_with_label(&pal, project_icon::Project::named(name), 16.0, label.as_deref(), show_hints),
    }
}

pub fn session_avatar(s: &App, p: &Pal, project: Option<&Project>, name: &str, open: bool, unread: bool) -> El {
    let face = if unread {
        let project = project.map(Into::into).unwrap_or_else(|| project_icon::Project::named(name));
        s.appearance_state.icons.unread_face(&palette(p), project)
    } else { badge(s, p, project, name) };
    let mut avatar = el().key("badge").size(16.0, 16.0).child(face);
    if open {
        avatar = avatar.child(el().key("open").absolute(-6.0, 2.0).size(2.0, 12.0).radius(2.0).fill(p.q.layer4));
    }
    if unread {
        avatar = avatar.child(el().key("unread").absolute(13.0, -3.0).size(6.0, 6.0).radius(3.0).fill(p.bg_accent).unmirrored());
    }
    avatar
}