
use std::collections::HashSet;

use rune::Tx;

use crate::closing::Event as ClosingEvent;
use crate::host::PanelsHost;
use crate::keys::run_closing;
use crate::tabs::{
    ClosedSideTab, SessionTabs, close_session_tab, move_session_tab, open_session_tab, place_session_tabs,
    preview_session_tab, push_closed_tab, session_tab_pane, split_panel_key, take_closed_tab,
};
use crate::{ClosedTabInfo, SessionPane};

use super::{
    BackgroundOpenEvent, CloseTabGuardEvent, NewTabEntry, NewTabFocus, SavedKeyboardFocus, SideMenu, Visibility,
    WidthHoldEvent, all_panels, find_panel, panes_shown, release_strip_width_holds, resolve_side_region,
    session_side_mut, shown_new_tab, side_open, side_stored_open,
};

pub fn begin_keeping_keyboard(host: &mut dyn PanelsHost) {
    let composer_focused = host.composer_focused();
    let side = host.side_mut();
    let saved = SavedKeyboardFocus {
        composer_focused,
        side_focus: side.focus.mode(),
        active_pane_focus: side.active_pane_focus,
    };
    side.background_open.step(BackgroundOpenEvent::Begin(saved));
}

pub fn end_keeping_keyboard(host: &mut dyn PanelsHost) {
    let saved = {
        let side = host.side_mut();
        let Some(saved) = side.background_open.step(BackgroundOpenEvent::End) else {
            return;
        };
        side.focus.restore(saved.side_focus);
        side.active_pane_focus = saved.active_pane_focus;
        saved
    };
    host.set_composer_focused(saved.composer_focused);
}

pub fn keeping_keyboard<H: PanelsHost, R>(host: &mut H, open: impl FnOnce(&mut H) -> R) -> R {
    begin_keeping_keyboard(host);
    let out = open(host);
    end_keeping_keyboard(host);
    out
}

pub fn finish_show_pane_tab(host: &dyn PanelsHost, was: (bool, bool), tx: &mut Tx) {
    if panes_shown(host) == was {
        tx.instant();
        return;
    }
    tx.animated();
    super::flight::step(host, super::flight::PaneFlightEvent::Opened);
}

pub fn show_pane_tab<H: PanelsHost>(host: &mut H, tx: &mut Tx, show: impl FnOnce(&mut H)) {
    let was = panes_shown(host);
    show(host);
    finish_show_pane_tab(host, was, tx);
}

fn view_session(host: &dyn PanelsHost, strip: &str) -> String {
    match host.active_session_id() {
        Some(routed) if host.panel_session_id() == Some(strip) => routed.to_owned(),
        _ => strip.to_owned(),
    }
}

pub fn adopt_child_strip(host: &mut dyn PanelsHost, child: &str) -> bool {
    let root = host.panel_root(child).to_owned();
    if root == child || host.side().sessions.get(child).is_none_or(|own| own.tab_state.tabs.all.is_empty()) {
        return false;
    }
    let side = host.side_mut();
    let own = side.sessions.get_mut(child).map(|own| std::mem::take(&mut own.tab_state.tabs)).unwrap_or_default();
    let tabs = &mut side.sessions.entry(root).or_default().tab_state.tabs;
    for key in own.all {
        if !tabs.all.contains(&key) {
            if let Some(pane) = own.panes.get(&key) {
                tabs.panes.insert(key.clone(), *pane);
            }
            tabs.all.push(key);
        }
    }
    true
}

fn set_side_open(side: &mut super::SideState, shared: bool, sid: &str, open: bool) {
    if shared {
        side.shared_open = Some(open);
        if open {
            side.shared_mounted.insert(sid.to_owned());
        }
    } else {
        side.sessions.entry(sid.to_owned()).or_default().visibility.step(open);
    }
}

pub fn open_side_new_tab(host: &mut dyn PanelsHost, pane: SessionPane) -> String {
    host.wake_panel_launchers();
    let Some(sid) = host.panel_session_id().map(str::to_owned) else {
        return String::new();
    };
    let over = resolve_side_region(host).and_then(|reg| {
        let empty = SessionTabs::default();
        let stored = host.side().sessions.get(&sid).map_or(&empty, |s| &s.tab_state.tabs);
        reg.pane_active(pane, stored)
    });
    let shared = host.shared_side_panel();
    let id = {
        let side = host.side_mut();
        let token = side.next_new_serial;
        let id = format!("new:{token}");
        side.next_new_serial += 1;
        side.adding.push(NewTabEntry {
            id: id.clone(),
            pane,
            session_id: sid.clone(),
            over,
        });
        side.chosen_new_tab.insert(pane, id.clone());
        side.width_holds[pane as usize].step(WidthHoldEvent::Release);
        side.new_tab_focus = NewTabFocus::Requested { pane, token };
        side.focus.focus();
        side.active_pane_focus = pane;
        side.close_guard.step(CloseTabGuardEvent::RegionOpened);
        if pane == SessionPane::Bottom {
            side.sessions.entry(sid).or_default().bottom_open = true;
        } else {
            set_side_open(side, shared, &sid, true);
        }
        id
    };
    host.set_composer_focused(false);
    id
}

pub fn dismiss_side_new_tab(host: &mut dyn PanelsHost, new_id: &str) {
    let Some(sid) = host.panel_session_id().map(str::to_owned) else { return };
    host.side_mut().adding.retain(|n| n.id != new_id);
    let strip_empty = resolve_side_region(host).is_none_or(|r| r.strip.is_empty());
    let any_new = host.side().adding.iter().any(|n| n.session_id == sid);
    if strip_empty && !any_new {
        let shared = host.shared_side_panel();
        let side = host.side_mut();
        set_side_open(side, shared, &sid, false);
        side.focus.blur();
    }
}

pub fn toggle_side_region(host: &mut dyn PanelsHost, tx: &mut Tx) {
    host.wake_panel_launchers();
    let Some(sid) = host.panel_session_id().map(str::to_owned) else { return };
    host.side_mut().menu = SideMenu::Closed;
    let was_open = side_stored_open(host);
    let shared = host.shared_side_panel();
    if was_open {
        if tx.focused() == Some("side-toggle") {
            tx.focus_when_shown("side-toggle", tx.focus_visible());
        } else if host.side().focus.is_focused() {
            tx.return_focus("prompt", tx.focus_visible());
        }
        {
            let side = host.side_mut();
            set_side_open(side, shared, &sid, false);
            side.focus.blur();
            side.new_tab_focus = NewTabFocus::Idle;
        }
        host.blur_panel_fields();
        return;
    }

    {
        let side = host.side_mut();
        let token = side.next_new_serial;
        side.next_new_serial += 1;
        set_side_open(side, shared, &sid, true);
        side.focus.focus();
        side.active_pane_focus = SessionPane::Side;
        side.new_tab_focus = NewTabFocus::Requested { pane: SessionPane::Side, token };
        side.close_guard.step(CloseTabGuardEvent::RegionOpened);
    }
    tx.focus_when_shown("side-panel", tx.focus_visible());

    if sync_empty_side(host) {
        host.set_composer_focused(false);
        return;
    }
    let entered = resolve_side_region(host).and_then(|r| {
        let act_key = r.active.as_deref()?;
        let entry = r.entry(act_key)?;
        Some((entry.provider, entry.tab.id.clone()))
    });
    if let Some((provider, tab_id)) = entered {
        let view = view_session(host, &sid);
        provider.enter(host, &view, &tab_id);
    }
}

pub fn routed_unlisted(host: &dyn PanelsHost) -> bool {
    host.is_live() && host.active_session_id().is_some_and(|id| host.session_directory(id).is_none_or(str::is_empty))
}

pub fn sync_empty_side(host: &mut dyn PanelsHost) -> bool {
    let Some(id) = host.panel_session_id().map(str::to_owned) else { return false };
    let stored_empty = host.side().sessions.get(&id).is_none_or(|st| st.tab_state.tabs.all.is_empty());
    let candidate = side_stored_open(host) && stored_empty;
    if candidate && host.side().empty_span.within(&id) {
        return false;
    }
    let open_empty = candidate && resolve_side_region(host).is_none_or(|r| r.strip.is_empty());
    if !host.side().empty_span.moves(&id, open_empty) || !host.side_mut().empty_span.step(&id, open_empty) {
        return false;
    }
    let woke = host.wake_panel_launchers();
    if shown_new_tab(host, &id, SessionPane::Side, None).is_some() {
        return woke;
    }
    let side = host.side_mut();
    let new = NewTabEntry {
        id: format!("new:{}", side.next_new_serial),
        pane: SessionPane::Side,
        session_id: id,
        over: None,
    };
    side.next_new_serial += 1;
    side.chosen_new_tab.insert(SessionPane::Side, new.id.clone());
    side.adding.push(new);
    true
}

pub fn toggle_bottom_region(host: &mut dyn PanelsHost) {
    let Some(sid) = host.panel_session_id().map(str::to_owned) else { return };
    let side = host.side_mut();
    let st = side.sessions.entry(sid).or_default();
    st.bottom_open = !st.bottom_open;
    if st.bottom_open {
        side.focus.focus();
        side.active_pane_focus = SessionPane::Bottom;
        side.close_guard.step(CloseTabGuardEvent::RegionOpened);
    } else {
        side.focus.blur();
    }
}

pub fn open_side_tab_for_session(
    host: &mut dyn PanelsHost,
    session_id: &str,
    key: &str,
    target_pane: Option<SessionPane>,
    preview: bool,
    first: bool,
) {
    let strip = host.panel_root(session_id).to_owned();
    let session_id = strip.as_str();
    if let Some((plugin, _)) = split_panel_key(key) {
        host.ensure_panel_plugin(plugin);
    }
    let was = host
        .side()
        .sessions
        .get(session_id)
        .map_or((Visibility::Unseen, false), |st| (st.visibility, st.bottom_open));
    let transient_launchers: HashSet<String> = resolve_side_region(host)
        .map(|r| {
            r.entries
                .iter()
                .filter(|e| e.tab.transient)
                .map(|e| e.key.clone())
                .collect()
        })
        .unwrap_or_default();

    let default_pane = split_panel_key(key)
        .and_then(|(pl, _)| all_panels(host).into_iter().find(|p| p.plugin == pl))
        .map(|p| p.default_pane);
    let pane_choice = target_pane.or(default_pane);

    let was_shared = host.side().shared_open;
    let shared = host.shared_side_panel();
    let is_active = host.panel_session_id() == Some(session_id);
    {
        let side = host.side_mut();
        let actual_pane = {
            let st = side.sessions.entry(session_id.to_owned()).or_default();
            st.tab_state = if preview {
                preview_session_tab(&st.tab_state, key, &transient_launchers, pane_choice)
            } else {
                open_session_tab(&st.tab_state, key, &transient_launchers, first, pane_choice)
            };
            session_tab_pane(&st.tab_state.tabs, key)
        };
        if actual_pane == SessionPane::Bottom {
            side.sessions.entry(session_id.to_owned()).or_default().bottom_open = true;
        } else if is_active || !shared {
            set_side_open(side, shared, session_id, true);
        }
        side.width_holds[actual_pane as usize].step(WidthHoldEvent::Release);
        side.adding.retain(|n| !(n.session_id == session_id && n.pane == actual_pane));
        if matches!(side.new_tab_focus, NewTabFocus::Requested { pane, .. } if pane == actual_pane) {
            side.new_tab_focus = NewTabFocus::Idle;
        }
        side.focus.focus();
        side.active_pane_focus = actual_pane;
        if is_active && !side.background_open.is_active() {
            side.close_guard.step(CloseTabGuardEvent::RegionOpened);
        }
    }

    let view = view_session(host, session_id);
    if let Some((plugin, tab_id)) = split_panel_key(key)
        && let Some(prov) = find_panel(host, plugin)
    {
        prov.focus(host, &view, tab_id, false);
    }
    if !host.side().background_open.is_active() && host.place_narrow(&view, key, was) && shared {
        host.side_mut().shared_open = was_shared;
    }
}

pub fn hide_side_tab(host: &mut dyn PanelsHost, key: &str, tx: &mut Tx) {
    let Some(sid) = host.panel_session_id().map(str::to_owned) else { return };
    let is_bottom = host
        .side()
        .sessions
        .get(&sid)
        .is_some_and(|st| session_tab_pane(&st.tab_state.tabs, key) == SessionPane::Bottom);
    if is_bottom {
        let side = host.side_mut();
        side.sessions.entry(sid).or_default().bottom_open = false;
        side.focus.blur();
        return;
    }
    if side_stored_open(host) {
        toggle_side_region(host, tx);
    }
}

pub fn show_side_tab(host: &mut dyn PanelsHost, session_id: &str, key: &str, target: Option<SessionPane>) {
    let strip = host.panel_root(session_id).to_owned();
    let session_id = strip.as_str();
    if let Some((plugin, _)) = split_panel_key(key) {
        host.ensure_panel_plugin(plugin);
    }
    let was = host
        .side()
        .sessions
        .get(session_id)
        .map_or((Visibility::Unseen, false), |st| (st.visibility, st.bottom_open));
    let fallback = split_panel_key(key)
        .and_then(|(pl, _)| all_panels(host).into_iter().find(|p| p.plugin == pl))
        .map(|p| p.home_pane(host));
    let prefix = split_panel_key(key).map(|(pl, _)| format!("{pl}:")).unwrap_or_default();

    let was_shared = host.side().shared_open;
    let shared = host.shared_side_panel();
    let is_active = host.panel_session_id() == Some(session_id);
    {
        let side = host.side_mut();
        let pane = {
            let st = side.sessions.entry(session_id.to_owned()).or_default();
            let sibling = st.tab_state.tabs.all.iter().any(|k| k.starts_with(&prefix));
            let mut next = st.tab_state.tabs.clone();
            if !next.all.iter().any(|k| k == key) {
                next.all.push(key.to_owned());
            }
            next.active = Some(key.to_owned());
            let target = target.or(if sibling { None } else { fallback });
            st.tab_state.tabs = place_session_tabs(&st.tab_state.tabs, next, target);
            session_tab_pane(&st.tab_state.tabs, key)
        };
        if pane == SessionPane::Bottom {
            side.sessions.entry(session_id.to_owned()).or_default().bottom_open = true;
        } else if is_active || !shared {
            set_side_open(side, shared, session_id, true);
        }
        side.adding.retain(|n| !(n.session_id == session_id && n.pane == pane));
        if is_active && !side.background_open.is_active() {
            side.close_guard.step(CloseTabGuardEvent::RegionOpened);
        }
    }

    let view = view_session(host, session_id);
    if let Some((plugin, tab_id)) = split_panel_key(key)
        && let Some(prov) = find_panel(host, plugin)
    {
        prov.focus(host, &view, tab_id, false);
    }
    if !host.side().background_open.is_active() && host.place_narrow(&view, key, was) && shared {
        host.side_mut().shared_open = was_shared;
    }
}

pub fn open_side_tab(
    host: &mut dyn PanelsHost,
    key: &str,
    target_pane: Option<SessionPane>,
    preview: bool,
    first: bool,
    _tx: &mut Tx,
) {
    let Some(sid) = host.active_session_id().map(str::to_owned) else { return };
    open_side_tab_for_session(host, &sid, key, target_pane, preview, first);
}

pub fn select_side_tab(host: &mut dyn PanelsHost, key: &str, tx: &mut Tx) {
    let Some(sid) = host.panel_session_id().map(str::to_owned) else { return };
    tx.instant();
    host.side_mut().menu.close_tab_menu();
    host.blur_panel_fields();
    host.on_side_tab_selected(key);
    let pane = {
        let side = host.side_mut();
        let st = side.sessions.entry(sid.clone()).or_default();
        let p = session_tab_pane(&st.tab_state.tabs, key);
        st.tab_state.tabs.active = Some(key.to_owned());
        st.tab_state.tabs.selected.insert(p, key.to_owned());
        side.adding.retain(|n| !(n.session_id == sid && n.pane == p));
        if matches!(side.new_tab_focus, NewTabFocus::Requested { pane, .. } if pane == p) {
            side.new_tab_focus = NewTabFocus::Idle;
        }
        side.focus.focus();
        side.active_pane_focus = p;
        side.close_guard.step(CloseTabGuardEvent::RegionOpened);
        p
    };
    tx.scroll_into_view_in(
        format!("side-tab-scroll-{}", pane.name()),
        format!("side-tab-{}", crate::view::safe_id(key)),
    );

    if let Some((plugin, tab_id)) = split_panel_key(key)
        && let Some(prov) = find_panel(host, plugin)
    {
        let view = view_session(host, &sid);
        prov.focus(host, &view, tab_id, false);
    }
}

pub fn move_side_tab(host: &mut dyn PanelsHost, key: &str, pane: SessionPane, before: Option<&str>, tx: &mut Tx) {
    let Some(sid) = host.panel_session_id().map(str::to_owned) else { return };
    tx.instant();
    let shared = host.shared_side_panel();
    release_strip_width_holds(host);
    let side = host.side_mut();
    side.close_guard.step(CloseTabGuardEvent::RegionOpened);
    {
        let st = side.sessions.entry(sid.clone()).or_default();
        st.tab_state.tabs = move_session_tab(&st.tab_state.tabs, key, pane, before);
        if pane == SessionPane::Bottom {
            st.bottom_open = true;
            return;
        }
    }
    set_side_open(side, shared, &sid, true);
}

pub fn promote_preview_tab(host: &mut dyn PanelsHost, key: &str) {
    let Some(sid) = host.panel_session_id().map(str::to_owned) else { return };
    if host
        .side()
        .sessions
        .get(&sid)
        .is_none_or(|st| st.tab_state.preview.as_deref() != Some(key))
    {
        return;
    }
    session_side_mut(host, &sid).tab_state.preview = None;
}

pub fn close_side_tab(host: &mut dyn PanelsHost, key: &str, tx: &mut Tx) {
    let Some(sid) = host.panel_session_id().map(str::to_owned) else { return };
    let view = view_session(host, &sid);
    host.side_mut().menu.close_tab_menu();
    let reg = resolve_side_region(host);
    let entry = reg.as_ref().and_then(|r| r.entry(key)).cloned();
    if entry.as_ref().is_some_and(|e| !e.tab.can_close()) {
        return;
    }

    let now_ms = host.now_ms();
    let closed_record = entry.as_ref().and_then(|e| {
        let info = e.provider.closed_info(host, &view, &e.tab);
        match info {
            ClosedTabInfo::Deny => None,
            ClosedTabInfo::Default if e.provider.transient || e.tab.transient => None,
            ClosedTabInfo::Default => Some(ClosedSideTab {
                key: key.to_owned(),
                title: e.tab.title.clone(),
                icon_name: None,
                file: e.tab.file.clone(),
                detail: None,
                data: None,
                closed_ms: now_ms,
            }),
            ClosedTabInfo::Allow(custom) => Some(ClosedSideTab {
                key: key.to_owned(),
                title: custom.title.unwrap_or_else(|| e.tab.title.clone()),
                icon_name: custom.icon_name,
                file: e.tab.file.clone(),
                detail: custom.detail,
                data: custom.data,
                closed_ms: now_ms,
            }),
        }
    });

    let was_pane = {
        let st = session_side_mut(host, &sid);
        if let Some(rec) = closed_record {
            push_closed_tab(&mut st.closed, rec);
        }
        let p = session_tab_pane(&st.tab_state.tabs, key);
        st.tab_state = close_session_tab(&st.tab_state, key);
        p
    };

    if let Some(e) = &entry {
        host.on_side_tab_closing(&view, key);
        e.provider.close(host, &view, &e.tab.id, tx);
    }

    let next_reg = resolve_side_region(host);
    let strip_empty = next_reg.as_ref().is_none_or(|r| r.strip.is_empty());
    let side_new = host.side().adding.iter().any(|n| n.session_id == sid && n.pane != SessionPane::Bottom);
    let any_bottom = next_reg.as_ref().is_some_and(|r| r.strip.iter().any(|e| e.pane == SessionPane::Bottom));
    if was_pane == SessionPane::Bottom && !any_bottom {
        let side = host.side_mut();
        side.sessions.entry(sid.clone()).or_default().bottom_open = false;
        side.adding.retain(|n| !(n.session_id == sid && n.pane == SessionPane::Bottom));
        side.focus.blur();
    }
    if strip_empty && !side_new && side_stored_open(host) {
        let at = host.clock();
        let shared = host.shared_side_panel();
        let effects = {
            let side = host.side_mut();
            set_side_open(side, shared, &sid, false);
            side.focus.blur();
            entry
                .filter(|_| was_pane != SessionPane::Bottom)
                .map(|entry| side.closing.step(ClosingEvent::LastTabClosed { session_id: sid, entry: Box::new(entry), at }))
        };
        if let Some(effects) = effects {
            run_closing(effects, tx);
        }
        return;
    }
    if was_pane == SessionPane::Bottom {
        return;
    }
    tx.instant();
    let next_focus = next_reg
        .as_ref()
        .and_then(|r| r.active.as_deref())
        .and_then(|k| split_panel_key(k).map(|(pl, tid)| (pl.to_owned(), tid.to_owned())));
    if let Some((pl, tid)) = next_focus
        && let Some(prov) = find_panel(host, &pl)
    {
        prov.focus(host, &view, &tid, false);
    }
}

pub fn reopen_closed_side_tab(host: &mut dyn PanelsHost, key: Option<&str>, tx: &mut Tx) -> bool {
    let Some(sid) = host.panel_session_id().map(str::to_owned) else {
        return false;
    };
    if host.side().sessions.get(&sid).is_none_or(|st| st.closed.is_empty()) {
        return false;
    }
    let Some(closed) = take_closed_tab(&mut session_side_mut(host, &sid).closed, key) else {
        return false;
    };
    release_strip_width_holds(host);
    host.side_mut().close_guard.step(CloseTabGuardEvent::RegionOpened);
    if side_open(host) {
        tx.instant();
    }
    let view = view_session(host, &sid);
    if let Some((plugin, tab_id)) = split_panel_key(&closed.key)
        && let Some(prov) = find_panel(host, plugin)
        && prov.restore(host, &view, tab_id, closed.data.as_deref(), tx)
    {
        return true;
    }
    open_side_tab_for_session(host, &sid, &closed.key, None, false, false);
    true
}