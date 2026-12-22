
#![forbid(unsafe_code)]

pub mod copy;
pub mod delete;
pub mod export;
pub mod generate_title;
pub mod host;
pub mod preferences;
pub mod rename;
pub mod rename_dialog;
pub mod unread;
pub mod view;

use opencode_kit::model::SessionInfo;
use opencode_kit::servers::ServerKey;
use opencode_kit::wire_error::WireError;
use opencode_ui::keymap::{BROWSER_RELOAD_PAGE, Bind};
use opencode_ui::popup::{self, Menu};
use rune::machine::Seq;
use rune::{El, Key, KeyEvent, PointerPress, PopupAnchor, TextEdit, Tx};

pub use delete::{ask_delete, ask_delete_on, cancel_delete, delete_session, poll_delete, send_delete, undelete};
pub use export::{export_session_on, exporting};
pub use host::{HostAction, HostDeliverer, MenuPick, Offered, SaveFileDone, SessionMarks, SessionMenuHost, TabSummary};
pub use rename::{begin_rename, finish_rename, poll_rename, rename_session};
pub use rename_dialog::{cancel as close_rename_dialog, open as open_rename_dialog};

use host::on_server;

pub const RENAME_OVERLAY_ID: &str = "dialog.session_rename";

pub const DELETE_OVERLAY_ID: &str = "dialog.session_delete";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Tab,
    Row,
    Header,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub id: String,
    pub server: ServerKey,
    pub spot: Spot,
}

impl Target {
    pub fn active(host: &dyn SessionMenuHost, id: &str, spot: Spot) -> Target {
        Target::on(&host.active_server(), id, spot)
    }

    pub fn on(server: &ServerKey, id: &str, spot: Spot) -> Target {
        Target { id: id.to_owned(), server: server.clone(), spot }
    }

    pub fn matches_tab(&self, tab: &TabSummary) -> bool {
        tab.id == self.id && (tab.is_draft || tab.server == self.server)
    }

    pub fn tab(&self, host: &dyn SessionMenuHost) -> Option<TabSummary> {
        host.tabs().into_iter().find(|t| self.matches_tab(t))
    }
}

pub fn title_of(s: &SessionInfo) -> String {
    if s.title.is_empty() {
        opencode_i18n::t!("rune.session.untitled").into()
    } else {
        s.title.clone()
    }
}

#[derive(Default)]
pub struct Menus {
    pub(crate) exports: export::Exports,
    pub(crate) unread_generation: u64,
    pub(crate) preferences_generation: u64,
    pub on: Option<Target>,
    pub(crate) rename: rename::Edit,
    pub edit: TextEdit,
    pub(crate) save: rename::Save,
    pub(crate) gave_up: Option<(String, String)>,
    pub(crate) seq: Seq,
    pub(crate) generating: generate_title::Generating,
    pub(crate) dialog: rename_dialog::State,
    pub dialog_edit: TextEdit,
    pub(crate) delete: delete::Delete,
    pub(crate) sent: delete::Sent,
    pub hot: Option<String>,
}

impl Menus {
    pub fn renaming(&self) -> Option<Target> {
        match &self.rename {
            rename::Edit::Arming { target, .. } | rename::Edit::Editing { target, .. } => Some(target.clone()),
            rename::Edit::Idle => None,
        }
    }

    pub fn generating(&self, server: &ServerKey, session: &str) -> bool {
        self.generating.has(server, session)
    }

    pub fn renames(&self, t: &Target) -> bool {
        matches!(&self.rename, rename::Edit::Arming { target, .. } | rename::Edit::Editing { target, .. } if target == t)
    }

    pub fn confirming(&self) -> Option<String> {
        self.asked().map(|a| a.session.clone())
    }

    pub fn asked(&self) -> Option<&delete::Asked> {
        match &self.delete {
            delete::Delete::Confirming { asked } => Some(asked),
            delete::Delete::Closed => None,
        }
    }

    pub fn rename_dialog_open(&self) -> bool {
        !matches!(self.dialog, rename_dialog::State::Closed)
    }

    pub fn exporting(&self, server: &ServerKey, id: &str) -> bool {
        self.exports.is_exporting(server, id)
    }

    pub fn unread_generation(&self) -> u64 {
        self.unread_generation
    }

    pub fn preferences_generation(&self) -> u64 {
        self.preferences_generation
    }

    pub fn has_pending_deletes(&self) -> bool {
        !self.sent.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: &'static str,
    pub title: String,
    pub enabled: bool,
    pub danger: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Item(Item),
    Sep,
    Extra(popup::Item),
    Sub { id: String, title: String, menu: Menu },
}

fn item(id: &'static str, title: impl Into<String>, enabled: bool) -> Line {
    Line::Item(Item { id, title: title.into(), enabled, danger: false })
}

fn asks(word: &str) -> String {
    format!("{word}\u{2026}")
}

fn closable(host: &dyn SessionMenuHost, t: &Target) -> Vec<TabSummary> {
    let shown = host.strip_tabs();
    if shown.iter().any(|x| t.matches_tab(x)) { shown } else { host.tabs() }
}

pub fn lines(host: &dyn SessionMenuHost, t: &Target) -> Vec<Line> {
    let tabs = if t.spot == Spot::Tab { host.tabs() } else { Vec::new() };
    let tab = (t.spot == Spot::Tab).then(|| tabs.iter().find(|x| t.matches_tab(x))).flatten();
    let here = t.server == host.active_server();
    let known = here.then(|| host.session(&t.id)).flatten();
    let known_elsewhere = !here && host.checkout_known(&t.server, &t.id);
    let draft = tab.is_some_and(|x| x.is_draft);
    let read_item = if host.menus().unread_generation == 0 || t.spot == Spot::Header {
        None
    } else if let Some(info) = known {
        let root = host.root_of(&info.id);
        let marks = host.session_marks(root);
        (!marks.busy && !marks.attention && (marks.unread || info.idle.is_some())).then_some(marks.unread)
    } else {
        host.checkout_read_menu(&t.server, &t.id)
    }
    .map(|read| {
        if read {
            item("read", opencode_i18n::t!("session.markRead"), true)
        } else {
            item("unread", opencode_i18n::t!("session.markUnread"), true)
        }
    });
    match t.spot {
        Spot::Tab => {
            let uid = tab.map(|x| x.uid.as_str()).unwrap_or_default();
            let shown = closable(host, t);
            let at = shown.iter().position(|x| x.uid == uid);
            let subagent = known.is_some_and(|i| i.parent.is_some());
            let known = known.is_some() || known_elsewhere;
            let close = [
                item("close", opencode_i18n::t!("common.closeTab"), true),
                item("close-others", opencode_i18n::t!("common.closeOtherTabs"), shown.iter().any(|x| x.uid != uid)),
                item(
                    "close-right",
                    if host.layout_has_sidebar() {
                        opencode_i18n::t!("common.closeTabsBelow")
                    } else if opencode_i18n::direction() == opencode_i18n::Direction::Rtl {
                        opencode_i18n::t!("common.closeTabsToLeft")
                    } else {
                        opencode_i18n::t!("common.closeTabsToRight")
                    },
                    at.is_some_and(|i| i + 1 < shown.len()),
                ),
            ];
            let extra = host.tab_menu_extra(uid);
            if draft {
                let sep = (!extra.is_empty()).then_some(Line::Sep);
                return extra.into_iter().chain(sep).chain(close).collect();
            }
            let regenerating = host.menus().generating(&t.server, &t.id);
            let copy_sub = copy::submenu(host, &t.server, &t.id);
            [
                item("rename", opencode_i18n::t!("common.rename"), known && !regenerating),
                item("regenerate-title", opencode_i18n::t!("common.regenerateTitle"), known && !subagent && !regenerating),
            ]
            .into_iter()
            .chain(extra)
            .chain(read_item)
            .chain([Line::Sep])
            .chain(copy_sub)
            .chain([item("export", asks(opencode_i18n::t!("common.export")), known && !exporting(host, &t.server, &t.id))])
            .chain([Line::Sep])
            .chain(close)
            .chain([Line::Sep, item("delete", asks(opencode_i18n::t!("common.delete")), known)])
            .collect()
        }
        Spot::Row | Spot::Header if known.is_none_or(|i| i.parent.is_some() && t.spot == Spot::Header) => vec![],
        Spot::Header => {
            let regenerating = host.menus().generating(&t.server, &t.id);
            let editing = host.menus().renaming().is_some();
            [
                item("rename", opencode_i18n::t!("common.rename"), !regenerating),
                item("regenerate-title", opencode_i18n::t!("common.regenerateTitle"), !editing && !regenerating),
                item("export", asks(opencode_i18n::t!("common.export")), !exporting(host, &t.server, &t.id)),
                Line::Sep,
                item("delete", asks(opencode_i18n::t!("common.delete")), true),
            ]
            .into_iter()
            .collect()
        }
        Spot::Row => {
            let regenerating = host.menus().generating(&t.server, &t.id);
            let subagent = known.is_some_and(|i| i.parent.is_some());
            let copy_sub = copy::submenu(host, &t.server, &t.id);
            [
                item("rename", opencode_i18n::t!("common.rename"), !regenerating),
                item("regenerate-title", opencode_i18n::t!("common.regenerateTitle"), !subagent && !regenerating),
            ]
            .into_iter()
            .chain(read_item)
                .chain([Line::Sep])
                .chain(copy_sub)
                .chain([
                    item("export", asks(opencode_i18n::t!("common.export")), !exporting(host, &t.server, &t.id)),
                    Line::Sep,
                    item("delete", asks(opencode_i18n::t!("common.delete")), true),
                ])
                .collect()
        }
    }
}

pub fn menu(lines: &[Line]) -> Menu {
    lines.iter().fold(Menu::new(opencode_i18n::t!("command.category.session")), |m, l| match l {
        Line::Item(i) => m.item(popup::Item::new(i.id, i.title.clone()).enabled(i.enabled).danger(i.danger)),
        Line::Sep => m.separator(),
        Line::Extra(i) => m.item(i.clone()),
        Line::Sub { id, title, menu } => m.submenu(id.clone(), title.clone(), menu.clone()),
    })
}

pub fn hydrate(host: &mut dyn SessionMenuHost) -> bool {
    unread::poll(host) | preferences::poll(host)
}

pub fn open(host: &mut dyn SessionMenuHost, t: Target, at: impl Into<PopupAnchor>, tx: &mut Tx) {
    open_at(host, t, at.into(), false, tx);
}

pub fn open_dialog(host: &mut dyn SessionMenuHost, t: Target, at: impl Into<PopupAnchor>, tx: &mut Tx) {
    open_at(host, t, at.into(), true, tx);
}

pub fn open_home(host: &mut dyn SessionMenuHost, t: Target, at: impl Into<PopupAnchor>, tx: &mut Tx) {
    let lead = vec![
        item("open", opencode_i18n::t!("common.open"), true),
        item("open-background", opencode_i18n::t!("home.sessions.openInBackground"), true),
        Line::Sep,
    ];
    open_with(host, t, at.into(), false, lead, tx);
}

pub fn open_at(host: &mut dyn SessionMenuHost, t: Target, at: PopupAnchor, dialog: bool, tx: &mut Tx) {
    open_with(host, t, at, dialog, Vec::new(), tx);
}

fn open_with(host: &mut dyn SessionMenuHost, t: Target, at: PopupAnchor, dialog: bool, lead: Vec<Line>, tx: &mut Tx) {
    if host.menus().renaming().is_some_and(|r| r.spot == Spot::Row) {
        return;
    }
    hydrate(host);
    let mut items = lines(host, &t);
    if !items.is_empty() {
        items.splice(0..0, lead);
    }
    let is_draft = t.tab(host).is_some_and(|x| x.is_draft);
    if !is_draft && (dialog || t.spot == Spot::Tab) {
        if host.navigation_prototype() {
            let mut lead = host.pin_menu_extra(&t.server, &t.id);
            if !lead.is_empty() {
                lead.push(Line::Sep);
                items.splice(0..0, lead);
            }
        } else if host.project_navigation() {
            let pinned = host.is_session_pinned(&t.server, &t.id);
            let muted = preferences::muted(&t.server, &t.id);
            items.splice(
                0..0,
                [
                    item("pin-toggle", if pinned { opencode_i18n::t!("sidebar.recent.unpin") } else { opencode_i18n::t!("sidebar.recent.pin") }, true),
                    item("mute-toggle", if muted { opencode_i18n::t!("sidebar.recent.unmute") } else { opencode_i18n::t!("sidebar.recent.mute") }, true),
                    Line::Sep,
                ],
            );
        }
    }
    if items.is_empty() {
        return;
    }
    finish_rename(host, true);
    host.menus_mut().on = Some(t.clone());
    tx.instant();
    let dots = t.spot == Spot::Header && matches!(at, PopupAnchor::Key(_));
    let built = if dots {
        menu(&items).gap(6.0).item_end(30.0).min_width(0.0).hug()
    } else if t.spot == Spot::Row && !dialog {
        menu(&items).pointer_trigger()
    } else {
        menu(&items)
    };
    host.open_popup(
        built,
        at,
        tx,
        Box::new(move |h, picked, tx| {
            h.menus_mut().on = None;
            tx.instant();
            match picked {
                Some("rename") if dialog => rename_dialog::open(h, &t),
                Some(id) => run(h, &t, id, tx),
                None => {}
            }
        }),
    );
}

pub fn on<H: SessionMenuHost + 'static>(e: El, t: Target) -> El {
    e.on_secondary_press(move |s: &mut H, press: PointerPress, tx: &mut Tx| open(s, t.clone(), press, tx))
}

pub fn on_home<H: SessionMenuHost + 'static>(e: El, t: Target) -> El {
    e.on_secondary_press(move |s: &mut H, press: PointerPress, tx: &mut Tx| open_home(s, t.clone(), press, tx))
}

pub fn on_dialog<H: SessionMenuHost + 'static>(e: El, t: Target) -> El {
    e.on_secondary_press(move |s: &mut H, press: PointerPress, tx: &mut Tx| open_dialog(s, t.clone(), press, tx))
}

pub fn run(host: &mut dyn SessionMenuHost, t: &Target, id: &str, tx: &mut Tx) {
    if copy::run(host, &t.server, &t.id, id, tx) {
        return;
    }
    if host.run_pin_menu_extra(&t.server, &t.id, id, tx) {
        return;
    }
    if t.spot == Spot::Tab
        && let Some(tab) = t.tab(host)
        && host.run_tab_menu_extra(&tab.uid, id, tx)
    {
        return;
    }
    match id {
        "open" => host.open_session(&t.server, &t.id, tx),
        "open-background" => host.open_session_in_background(&t.server, &t.id),
        "pin-toggle" => host.toggle_session_pin(&t.server, &t.id),
        "mute-toggle" => preferences::update(host, preferences::Kind::Muted, &t.server, &t.id, !preferences::muted(&t.server, &t.id)),
        "rename" => begin_rename(host, t),
        "regenerate-title" => generate_title::regenerate(host, &t.server, &t.id),
        "close" => {
            if let Some(tab) = t.tab(host) {
                host.close_tab(&tab.uid, tx);
            }
        }
        "close-others" | "close-right" => {
            let tabs = closable(host, t);
            let at = tabs.iter().position(|x| t.matches_tab(x)).unwrap_or(0);
            let keep = tabs.get(at).map(|x| x.uid.as_str());
            let gone: Vec<String> = tabs
                .iter()
                .enumerate()
                .filter(|(i, x)| Some(x.uid.as_str()) != keep && (id == "close-others" || *i > at))
                .map(|(_, x)| x.uid.clone())
                .collect();
            if let Some(keep) = keep
                && host.shown_tab().is_some_and(|shown| gone.contains(&shown))
            {
                host.show_tab(keep, tx);
            }
            for g in gone {
                host.close_tab(&g, tx);
            }
        }
        "export" => export::export_session_on(host, &t.server, &t.id),
        "archive" => host.archive_session(&t.server, &t.id, tx),
        "unarchive" => host.unarchive_session(&t.server, &t.id),
        "duplicate" => host.duplicate_session(&t.server, &t.id, tx),
        "read" | "unread" => {
            let _ = on_server(host, &t.server, |h| {
                if id == "read" {
                    unread::read(h, &t.id);
                } else {
                    let root = h.root_of(&t.id).to_owned();
                    unread::set(h, &t.server, &root, true);
                }
            });
        }
        "delete" => ask_delete_on(host, &t.server, &t.id),
        _ => {}
    }
}

pub fn session_write_replied(host: &mut dyn SessionMenuHost, data: &serde_json::Value, error: Option<WireError>, tx: &mut Tx) {
    let session = data["sessionID"].as_str().unwrap_or_default().to_owned();
    let ok = data["ok"].as_bool() == Some(true);
    let why = error.as_ref().map(|e| host.format_wire_error("", e)).unwrap_or_default();
    let why = why.as_str();
    match data["kind"].as_str() {
        Some("rename") => {
            let title = data["title"].as_str().unwrap_or_default().to_owned();
            if title.is_empty() {
                return generate_title::replied(host, &session, error);
            }
            let server = host.active_server();
            let current = host.session(&session).map(|i| i.title.clone());
            let said = if why.is_empty() { rename::Why::Unsaid } else { rename::Why::Refused };
            if host.menus().gave_up.as_ref().is_some_and(|(s, t)| *s == session && *t == title) {
                host.menus_mut().gave_up = None;
                if !ok {
                    rename::dispatch(
                        host,
                        rename::Event::Replied { session: &session, server: &server, title: &title, ok, current: current.as_deref() },
                        said,
                    );
                    return;
                }
            }
            rename::dispatch(
                host,
                rename::Event::Replied { session: &session, server: &server, title: &title, ok, current: current.as_deref() },
                said,
            );
            let draft = host.menus().dialog_edit.text.clone();
            rename_dialog::dispatch(
                host,
                rename_dialog::Event::Replied { session: &session, server: &server, title: &title, ok, draft: &draft },
                said,
            );
        }
        Some("delete") => {
            let server = host.active_server();
            delete::sent_event(host, delete::SentEvent::Replied { session, server, ok }, why, tx);
        }
        Some("archive") => host.on_archive_replied(session, ok, tx),
        Some("unarchive") => host.on_unarchive_replied(session, ok, why, tx),
        _ => {}
    }
    match (error, data["kind"].as_str()) {
        (Some(e), Some("rename" | "archive" | "unarchive")) => host.toast_wire_error_titled(opencode_i18n::t!("common.requestFailed"), e),
        (Some(e), _) => host.toast_wire_error(e),
        (None, _) => {}
    }
}

pub fn key(host: &mut dyn SessionMenuHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if host.menus().confirming().is_some() {
        if ev.key == Key::Escape {
            cancel_delete(host, tx);
            return true;
        }
        return false;
    }
    if host.menus().rename_dialog_open() {
        if host.menus().dialog_edit.is_composing() {
            return false;
        }
        if ev.key == Key::Escape {
            rename_dialog::cancel(host, tx);
            return true;
        }
        return false;
    }
    if host.menus().renaming().is_some() {
        if host.menus().edit.is_composing() {
            return false;
        }
        match ev.key {
            Key::Escape => finish_rename(host, false),
            Key::Enter if !ev.mods.shift => finish_rename(host, true),
            _ => return false,
        }
        tx.instant();
        return true;
    }
    let pane_owns = host.side_focused() && BROWSER_RELOAD_PAGE.matches_tx(ev, tx);
    if !Bind::Rename.matches_tx(ev, tx) || pane_owns || host.stage_active() {
        return false;
    }
    let Some(id) = host.active_session_id().map(str::to_owned) else {
        return false;
    };
    if host.session(&id).is_none_or(|i| i.parent.is_some()) {
        return false;
    }
    tx.instant();
    let server = host.active_server();
    begin_rename(host, &Target::on(&server, &id, Spot::Header));
    true
}