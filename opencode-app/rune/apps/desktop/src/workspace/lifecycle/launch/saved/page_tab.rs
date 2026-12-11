
use rune::Tracked;

use crate::{App, Route};

#[derive(Debug, Default)]
pub enum PageTab {
    #[default]
    Unsaid,
    Said { session: String },
    Held { session: String, root: String },
}

pub(crate) fn said(s: &mut App, session: Option<String>) {
    s.launch.page_tab = session.map_or(PageTab::Unsaid, |session| PageTab::Said { session });
}

pub(crate) fn note(s: &mut App) {
    let PageTab::Said { session } = std::mem::take(&mut s.launch.page_tab) else { return };
    let Route::Session { server, id } = &*s.route else { return };
    if *id != session || s.tabs.iter().any(|t| !t.is_draft() && t.server == *server && t.id == *id) {
        return;
    }
    let Some(root) = s.gestures.home_return_tab.as_deref().and_then(|uid| s.tab(uid)).filter(|t| !t.is_draft() && t.server == *server).map(|t| t.id.clone()) else { return };
    s.launch.page_tab = PageTab::Held { session, root };
}

pub(crate) fn left(s: &mut App) {
    let PageTab::Held { session, .. } = &Tracked::untracked(&s.launch).page_tab else { return };
    if !s.route.is_session(session) {
        s.launch.page_tab = PageTab::Unsaid;
    }
}

pub(crate) fn root_of<'a>(s: &'a App, sid: &'a str) -> &'a str {
    match &Tracked::untracked(&s.launch).page_tab {
        PageTab::Held { session, root } if session == sid && s.missing_ancestor(sid).is_some() => root.as_str(),
        _ => s.root_of(sid),
    }
}

pub(crate) fn routed_child(s: &App) -> Option<(String, String)> {
    let Route::Session { server, id } = &*s.route else { return None };
    let root = s.panel_root(id);
    if root == id {
        return None;
    }
    s.tabs.iter().find(|t| !t.is_draft() && t.server == *server && t.id == root).map(|t| (t.uid(), id.clone()))
}