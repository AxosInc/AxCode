
#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;

use opencode_kit::client::{Request, Server};
use opencode_kit::model::{self, SessionInfo};
use opencode_kit::servers::ServerKey;
use opencode_search::path_index::LivePaths;
use opencode_search::query::percent_encode;
use rune::machine::{Attempt, Seq};
use rune::{Cx, El, KeyEvent, Latest, PointerPress, TextEdit, Tx, Waker, icon};
use rune_theme_opencode::icons as ic;
use serde_json::Value;
use opencode_ui::palette::Pal;
use opencode_ui::style::SESSION as SPEECH_BUBBLE;

pub mod badge;
pub mod fuzzysort;
pub mod index;
pub mod list;
pub mod refs;
pub mod search;
pub mod wire;

pub use badge::{bubble, bubble_text, echo, echo_mentions, echo_wire_mentions, kind_of, mention_title, open_mentioned};
pub use index::{SessionsStamp, mention_items, mention_sessions, merged_roots, shown_mention};
pub use refs::{ContextMenuItem, ContextMenuSpec, open_session_chip_menu, session_ref_of};
pub use wire::{Wire, context_input, wire};

use list::{Row, Spec, data_list, popup, upsert_sessions};

pub(crate) const SESSIONS: usize = 5;
pub(crate) const FILE_LIMIT: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Skill,
    Agent,
    Session,
    Reference,
    File,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub key: String,
    pub kind: Kind,
    pub label: String,
    pub description: String,
    pub content: String,
    pub recent: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reference {
    pub name: String,
    pub path: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub description: String,
}

pub type ContextMenuPick = Box<dyn FnOnce(&mut dyn MentionsHost, Option<&str>, &mut Tx) + 'static>;

type Catalog = (ServerKey, Attempt, Option<Vec<(String, String)>>, Option<Vec<Skill>>, Option<Vec<Reference>>);

pub trait MentionsHost: opencode_kernel::AppEnv + opencode_kernel::AppFeedback {
    fn mentions(&self) -> &Mentions;
    fn mentions_mut(&mut self) -> &mut Mentions;

    fn server_key(&self) -> ServerKey {
        ServerKey::sidecar()
    }

    fn session_refs(&self) -> &refs::Lookups;
    fn session_refs_mut(&mut self) -> &mut refs::Lookups;

    fn composer(&self) -> &TextEdit;
    fn composer_mut(&mut self) -> &mut TextEdit;

    fn active_directory(&self) -> String;
    fn session_info(&self, id: &str) -> Option<&SessionInfo>;
    fn sessions(&self) -> &[SessionInfo];
    fn session_active_ms(&self, session: &SessionInfo) -> i64 {
        session.active_ms()
    }
    fn is_session_live(&self, id: &str) -> bool {
        let _ = id;
        false
    }
    fn project_id_at(&self, dir: &str) -> Option<String> {
        let _ = dir;
        None
    }
    fn project_label(&self, session: &SessionInfo) -> String {
        opencode_kit::path::basename(&session.directory).to_owned()
    }
    fn is_session_tab_open(&self, id: &str) -> bool {
        let _ = id;
        false
    }
    fn sessions_stamp(&self) -> SessionsStamp {
        SessionsStamp::default()
    }
    fn side_tab_keys(&self) -> Option<(Vec<String>, Option<String>)> {
        None
    }

    fn live_server(&self) -> Option<Server> {
        None
    }
    fn send_request(&self, req: Request) {
        let _ = req;
    }
    fn push_session_info(&mut self, info: SessionInfo) {
        let _ = info;
    }
    fn fetch_session_info(&self, id: &str) {
        self.send_request(Request::Info(id.to_owned()));
    }

    fn open_session(&mut self, id: &str, tx: &mut Tx);
    fn open_file(&mut self, path: &str, tx: &mut Tx) {
        let _ = (path, tx);
    }
    fn open_context_menu(
        &mut self,
        _spec: ContextMenuSpec,
        _press: PointerPress,
        _tx: &mut Tx,
        _on_pick: ContextMenuPick,
    ) {
    }
    fn auto_focus_composer(&self, tx: &Tx) -> bool {
        !opencode_ui::style::touch_controls() || tx.by_keys()
    }

    fn mention_query(&self) -> Option<&str>;
    fn mention_active(&self) -> Option<&str>;
    fn refresh_suggestions(&mut self, tx: &mut Tx);
    fn suggest_pointed(&mut self, key: &str, tx: &mut Tx);
    fn suggest_pick(&mut self, key: &str, tx: &mut Tx);
    fn suggest_search_mut(&mut self) -> &mut TextEdit {
        &mut self.mentions_mut().scratch_search
    }
    fn suggest_query(&mut self, tx: &mut Tx) {
        let _ = tx;
    }
    fn suggest_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let _ = (ev, tx);
        false
    }
    fn open_mentions_popover(&mut self, tx: &mut Tx) {
        let _ = tx;
    }
    fn dismiss_suggestions(&mut self, tx: &mut Tx) {
        let _ = tx;
    }
    fn on_mention_inserted(&mut self, item: &Item) {
        let _ = item;
    }
}

#[derive(Default)]
struct ServerMentions {
    agents: Vec<(String, String)>,
    skills: Vec<Skill>,
    references: Vec<Reference>,
    catalog: search::Catalog,
    found: Vec<SessionInfo>,
}

#[derive(Default)]
pub struct Mentions {
    by_server: HashMap<ServerKey, ServerMentions>,
    catalog_fetch: Latest<Catalog>,
    pub search: search::Search,
    search_server: Option<ServerKey>,
    pub seq: Seq,
    files_fetch: Latest<(ServerKey, Attempt, Option<Vec<String>>)>,
    sessions_fetch: Latest<(ServerKey, Attempt, Option<Vec<SessionInfo>>)>,
    pub file_index: Vec<String>,
    fixture_paths: RefCell<LivePaths>,
    pub(crate) cache: RefCell<index::Cache>,
    scratch_search: TextEdit,
}

impl Mentions {
    pub fn set_waker(&mut self, waker: Waker) {
        self.catalog_fetch.set_waker(waker.clone());
        self.files_fetch.set_waker(waker.clone());
        self.sessions_fetch.set_waker(waker.clone());
        self.fixture_paths.get_mut().set_waker(waker);
    }

    pub fn agents(&self, server: &ServerKey) -> &[(String, String)] {
        self.by_server.get(server).map_or(&[], |s| &s.agents)
    }

    pub fn skills(&self, server: &ServerKey) -> &[Skill] {
        self.by_server.get(server).map_or(&[], |s| &s.skills)
    }

    pub fn references(&self, server: &ServerKey) -> &[Reference] {
        self.by_server.get(server).map_or(&[], |s| &s.references)
    }

    pub fn found_session(&self, server: &ServerKey, id: &str) -> Option<&SessionInfo> {
        self.by_server.get(server)?.found.iter().find(|s| s.id == id)
    }

    pub fn found_sessions(&self, server: &ServerKey) -> &[SessionInfo] {
        self.by_server.get(server).map_or(&[], |s| &s.found)
    }

    fn catalog_unread(&self, server: &ServerKey) -> bool {
        self.by_server.get(server).is_none_or(|s| matches!(s.catalog, search::Catalog::Unread))
    }

    pub fn load(&mut self, fixture: &Value) {
        let entry = self.by_server.entry(ServerKey::sidecar()).or_default();
        entry.agents = subagents(&fixture["agent_list"]);
        entry.skills = skills(&fixture["skills"]);
        entry.references = references(&fixture["references"]);
        self.file_index = found_paths(&fixture["files"]);
        self.fixture_paths.get_mut().changed(self.file_index.iter().map(|p| shown_path(p)).collect());
        *self.cache.get_mut() = Default::default();
    }

    pub fn local_paths(&self, q: &str, limit: usize) -> Vec<String> {
        self.fixture_paths.borrow().query(q, limit)
    }

    pub fn paths_version(&self) -> u64 {
        self.fixture_paths.borrow().version()
    }

    pub fn close_search(&mut self) {
        search::step(&mut self.seq, &mut self.search, search::Event::Closed);
    }

    pub fn invalidate_cache(&mut self) {
        *self.cache.get_mut() = Default::default();
    }

    pub fn invalidate_catalog(&mut self, server: &ServerKey, dir: Option<&str>) {
        if let Some(entry) = self.by_server.get_mut(server) {
            search::step_catalog(&mut self.seq, &mut entry.catalog, search::CatalogEvent::Invalidated { directory: dir });
        }
    }

    pub fn forget_server(&mut self, server: &ServerKey) {
        self.by_server.remove(server);
        if self.search_server.as_ref() == Some(server) {
            self.close_search();
            self.search_server = None;
        }
        self.invalidate_cache();
    }
}

pub fn title_of(s: &SessionInfo) -> String {
    if s.title.is_empty() {
        opencode_i18n::t!("rune.session.untitled").into()
    } else {
        s.title.clone()
    }
}

fn subagents(v: &Value) -> Vec<(String, String)> {
    data_list(v)
        .filter(|a| a["hidden"].as_bool() != Some(true) && a["mode"].as_str() != Some("primary"))
        .filter_map(|a| Some((a["id"].as_str().or(a["name"].as_str())?.to_owned(), a["description"].as_str().unwrap_or("").to_owned())))
        .collect()
}

pub fn shown_path(path: &str) -> String {
    path.strip_prefix("./").or_else(|| path.strip_prefix(".\\")).unwrap_or(path).to_owned()
}

pub fn found_paths(v: &Value) -> Vec<String> {
    data_list(v).filter_map(|f| f["path"].as_str().or(f.as_str()).map(str::to_owned)).collect()
}

fn references(v: &Value) -> Vec<Reference> {
    data_list(v)
        .filter(|r| r["hidden"].as_bool() != Some(true))
        .filter_map(|r| {
            let source = &r["source"];
            let from = if source["type"].as_str() == Some("git") { &source["repository"] } else { &source["path"] };
            Some(Reference {
                name: r["name"].as_str()?.to_owned(),
                path: r["path"].as_str()?.to_owned(),
                description: r["description"].as_str().or(from.as_str()).unwrap_or("").to_owned(),
            })
        })
        .collect()
}

fn skills(v: &Value) -> Vec<Skill> {
    data_list(v)
        .filter_map(|s| {
            let id = s["id"].as_str()?.to_owned();
            Some(Skill { name: s["name"].as_str().unwrap_or(&id).to_owned(), description: s["description"].as_str().unwrap_or("").to_owned(), id })
        })
        .collect()
}

pub fn trigger(before: &str, open: bool) -> Option<(usize, &str)> {
    let at = before.rfind('@')?;
    if before[..at].chars().next_back().is_some_and(|c| !c.is_whitespace()) {
        return None;
    }
    let query = &before[at + 1..];
    let ok = if open {
        !query.starts_with(' ') && !query.contains("  ") && query.chars().all(|c| c == ' ' || !c.is_whitespace())
    } else {
        !query.chars().any(char::is_whitespace)
    };
    ok.then_some((at, query))
}


pub fn setup(host: &mut dyn MentionsHost, waker: Waker) {
    host.mentions_mut().set_waker(waker);
}

pub fn is_server(host: &dyn MentionsHost) -> bool {
    host.is_live()
}

pub fn query(host: &dyn MentionsHost) -> Option<String> {
    host.mention_query().map(str::to_owned)
}

pub fn active(host: &dyn MentionsHost) -> Option<String> {
    host.mention_active().map(str::to_owned)
}

pub fn open(host: &mut dyn MentionsHost, tx: &mut Tx) {
    host.open_mentions_popover(tx);
    sync_search(host, tx);
}

pub fn close(host: &mut dyn MentionsHost, tx: &mut Tx) {
    close_search(host);
    host.dismiss_suggestions(tx);
}

pub fn close_search(host: &mut dyn MentionsHost) {
    if !matches!(host.mentions().search, search::Search::Closed) {
        host.mentions_mut().close_search();
    }
}

pub fn key(host: &mut dyn MentionsHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if host.mention_query().is_none() {
        return false;
    }
    host.suggest_key(ev, tx)
}

pub fn pick(host: &mut dyn MentionsHost, key: &str) {
    let Some(item) = index::mention_items(host)
        .into_iter()
        .find(|i| i.key == key)
        .or_else(|| index::shown_mention(host, key))
    else {
        return;
    };
    let composer = host.composer_mut();
    let caret = composer.focus.min(composer.text.len());
    let pills: Vec<_> = composer.pills().map(|(r, _)| r).collect();
    let at = composer.text[..caret]
        .rmatch_indices('@')
        .map(|(i, _)| i)
        .find(|i| !pills.iter().any(|r| r.start <= *i && *i < r.end))
        .unwrap_or(caret);
    composer.replace_with_pill(at..caret, item.key.clone(), &item.content);
    composer.insert(" ");
    host.on_mention_inserted(&item);
}

pub fn sync_search(host: &mut dyn MentionsHost, tx: &mut Tx) {
    let now = tx.clock();
    let server = host.is_live();
    let server_key = host.server_key();
    let query = host.mention_query().map(str::to_owned);
    if query.is_none() && matches!(host.mentions().search, search::Search::Closed) {
        return;
    }
    let effects = {
        let m = host.mentions_mut();
        if m.search_server.as_ref() != Some(&server_key) {
            search::step(&mut m.seq, &mut m.search, search::Event::Closed);
            m.search_server = Some(server_key.clone());
        }
        match query.as_deref() {
            Some(q) => search::step(&mut m.seq, &mut m.search, search::Event::Changed { query: q, server, now }),
            None => search::step(&mut m.seq, &mut m.search, search::Event::Closed),
        }
    };
    run_search(host, effects, tx);
    let Some(server) = host.live_server() else { return };
    if query.is_none() {
        return;
    }
    let directory = host.active_directory();
    let opened = match host.mentions().by_server.get(&server_key).map(|s| &s.catalog) {
        None | Some(search::Catalog::Unread | search::Catalog::Failed { .. }) => true,
        Some(search::Catalog::Reading { directory: d, .. } | search::Catalog::Read { directory: d }) if d == &directory => return,
        Some(search::Catalog::Reading { .. } | search::Catalog::Read { .. }) => false,
    };
    let m = host.mentions_mut();
    for (k, entry) in &mut m.by_server {
        if *k != server_key && matches!(entry.catalog, search::Catalog::Reading { .. }) {
            entry.catalog = search::Catalog::Unread;
        }
    }
    let entry = m.by_server.entry(server_key.clone()).or_default();
    let Some((attempt, directory)) = search::step_catalog(&mut m.seq, &mut entry.catalog, search::CatalogEvent::Wanted { directory: &directory, opened }) else {
        return;
    };
    m.catalog_fetch.request(directory, move |directory| {
        let at = format!("location%5Bdirectory%5D={}", percent_encode(&directory));
        let agents = server.get(&format!("/api/agent?{at}")).ok().map(|v| subagents(&v));
        let skills = server.get_ready(&format!("/api/skill?{at}")).ok().map(|v| skills(&v));
        let references = server.get(&format!("/api/reference?{at}")).ok().map(|v| references(&v));
        (server_key, attempt, agents, skills, references)
    });
}

pub(crate) fn parse_session_id_word(text: &str) -> Option<&str> {
    let trimmed = text.trim();
    if let Some(rest) = trimmed.strip_prefix("@session:").or_else(|| trimmed.strip_prefix("session:")) {
        return rest
            .strip_prefix("ses_")
            .filter(|s| s.len() == 26 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
            .map(|_| rest);
    }
    if trimmed.len() > 20
        && trimmed.starts_with("ses_")
        && !trimmed.chars().any(|c| c.is_whitespace() || matches!(c, '/' | '\\' | '?' | '#'))
    {
        return Some(trimmed);
    }
    None
}

fn run_search(host: &mut dyn MentionsHost, effects: impl IntoIterator<Item = search::Effect>, tx: &mut Tx) {
    let Some(server) = host.live_server() else {
        for effect in effects {
            if let search::Effect::WakeAt(due) = effect {
                tx.wake_at(due);
            }
        }
        return;
    };
    let server_key = host.server_key();
    let directory = host.active_directory();
    for effect in effects {
        match effect {
            search::Effect::WakeAt(due) => tx.wake_at(due),
            search::Effect::SearchFiles { attempt, query } => {
                let (server, server_key, directory) = (server.clone(), server_key.clone(), directory.clone());
                host.mentions_mut().files_fetch.request(query, move |query| {
                    let path = format!("/api/fs/find?location%5Bdirectory%5D={}&query={}", percent_encode(&directory), percent_encode(&query));
                    (server_key, attempt, server.get(&path).ok().map(|v| found_paths(&v)))
                });
            }
            search::Effect::SearchSessions { attempt, word } => {
                let (server, server_key) = (server.clone(), server_key.clone());
                let exact_id = host
                    .mention_query()
                    .and_then(|q| q.split(' ').next())
                    .and_then(parse_session_id_word)
                    .or_else(|| parse_session_id_word(&word))
                    .map(str::to_owned);
                host.mentions_mut().sessions_fetch.request(word, move |word| {
                    let path = format!("/api/session?parentID=null&archived=false&limit=50&search={}", percent_encode(&word));
                    let mut listed = server.get(&path).ok().map(|v| model::parse_sessions(&v));
                    let exact = exact_id
                        .as_deref()
                        .and_then(|id| server.get(&format!("/api/session/{}", percent_encode(id))).ok())
                        .map(|v| model::parse_session(v.get("data").unwrap_or(&v)))
                        .filter(|s| !s.id.is_empty() && s.archived.is_none());
                    if let Some(session) = exact {
                        listed.get_or_insert_with(Vec::new).push(session);
                    }
                    (server_key, attempt, listed)
                });
            }
        }
    }
}

pub fn poll(host: &mut dyn MentionsHost, tx: &mut Tx) -> bool {
    let now = tx.clock();
    let active_server = host.server_key();
    let (catalog, files, sessions, due, indexed) = {
        let m = host.mentions();
        (
            m.catalog_fetch.take(),
            m.files_fetch.take(),
            m.sessions_fetch.take(),
            m.search.next_due().is_some_and(|due| now + 1e-9 >= due),
            m.fixture_paths.borrow_mut().poll(),
        )
    };
    if catalog.is_none() && files.is_none() && sessions.is_none() && !due {
        if indexed {
            host.mentions_mut().invalidate_cache();
        }
        if host.is_live() && host.mention_query().is_some() && host.mentions().catalog_unread(&active_server) {
            sync_search(host, tx);
            return true;
        }
        return indexed;
    }
    let (changed, effects) = {
        let m = host.mentions_mut();
        let mut changed = indexed;
        if let Some((srv, attempt, agents, skills, references)) = catalog {
            let failed = agents.is_none() || skills.is_none() || references.is_none();
            if let Some(entry) = m.by_server.get_mut(&srv) {
                if matches!(&entry.catalog, search::Catalog::Reading { attempt: a, .. } if *a == attempt) {
                    if let Some(agents) = agents {
                        entry.agents = agents;
                    }
                    if let Some(skills) = skills {
                        entry.skills = skills;
                    }
                    if let Some(references) = references {
                        entry.references = references;
                    }
                    *m.cache.get_mut() = Default::default();
                    changed |= srv == active_server;
                }
                search::step_catalog(&mut m.seq, &mut entry.catalog, search::CatalogEvent::Answered { attempt, failed });
            }
        }
        let mut effects = Vec::new();
        if let Some((srv, attempt, paths)) = files
            && m.search_server.as_ref() == Some(&srv)
        {
            let before = m.search.clone();
            effects.extend(search::step(&mut m.seq, &mut m.search, search::Event::Files { attempt, paths }));
            changed |= m.search != before;
        }
        if let Some((srv, attempt, list)) = sessions
            && m.search_server.as_ref() == Some(&srv)
        {
            if let Some(list) = list
                && matches!(&m.search, search::Search::Active { sessions: search::Sessions::Loading { attempt: current, .. }, .. } if *current == attempt)
            {
                upsert_sessions(&mut m.by_server.entry(srv).or_default().found, list);
                *m.cache.get_mut() = Default::default();
                changed = true;
            }
            effects.extend(search::step(&mut m.seq, &mut m.search, search::Event::Sessions { attempt }));
        }
        if m.search.next_due().is_some_and(|due| now + 1e-9 >= due) {
            let before = m.search.clone();
            effects.extend(search::step(&mut m.seq, &mut m.search, search::Event::Due { now }));
            changed |= m.search != before;
        }
        (changed, effects)
    };
    run_search(host, effects, tx);
    if changed && host.mention_query().is_some() {
        tx.instant();
        host.refresh_suggestions(tx);
    }
    changed
}

pub fn mention_wire(host: &dyn MentionsHost) -> Wire {
    let composer = host.composer();
    let pills: Vec<_> = composer.pills().collect();
    let directory = host.active_directory();
    let server = host.server_key();
    let skills = host.mentions().skills(&server);
    wire(&composer.text, &pills, &directory, |id| skills.iter().find(|s| s.id == id).map_or_else(|| id.to_owned(), |s| s.name.clone()))
}


fn row_icon(p: &Pal, item: &Item) -> El {
    let ink = if p.dark { rune::Color::WHITE } else { rune::Color::BLACK };
    let info = rune::color::hex(if p.dark { "#fabbff" } else { "#912a9a" }).unwrap_or(p.info);
    match item.kind {
        Kind::Session => icon(&SPEECH_BUBBLE, 16.0).color(ink),
        Kind::Agent => icon(&ic::BRAIN, 14.0).color(info),
        Kind::Skill => icon(&ic::POST_SKILL, 16.0).color(ink),
        Kind::File => icon(rune_theme_opencode::file_icons::file(&item.label), 16.0).color(p.text),
        Kind::Reference => icon(rune_theme_opencode::file_icons::folder(item.key.strip_prefix("reference:").unwrap_or(&item.label), false), 16.0).color(p.text),
    }
}

fn prepare_view(host: &dyn MentionsHost, p: &Pal, width: f32, boundary: Option<f32>) -> Option<(Spec, Vec<Row>, Option<String>)> {
    host.mention_query()?;
    let items = index::mention_items(host);
    let active = host.mention_active().map(str::to_owned);
    let rows = items
        .iter()
        .map(|i| Row {
            id: i.key.clone(),
            key: format!("mention-{}", i.key),
            label: i.label.clone(),
            lead: Some(row_icon(p, i)),
            description: i.description.clone(),
            trail: None,
        })
        .collect();
    let spec = Spec {
        key: "mentions",
        label: opencode_i18n::t!("rune.composer.mentions"),
        empty: opencode_i18n::t!("ui.promptInput.noMatchingItems"),
        width,
        boundary,
        search: None,
    };
    Some((spec, rows, active))
}

fn on_pointed(host: &mut dyn MentionsHost, key: &str, tx: &mut Tx) {
    host.suggest_pointed(key, tx);
}

fn on_pick(host: &mut dyn MentionsHost, key: &str, tx: &mut Tx) {
    host.suggest_pick(key, tx);
}

pub fn view<H: MentionsHost + 'static>(s: &H, p: &Pal, cx: &Cx<H>) -> Option<El> {
    s.mention_query()?;
    let width = cx.layout_size("composer").map_or(0.0, |[w, _]| w);
    let (spec, rows, active) = prepare_view(s, p, width, list::boundary(cx))?;
    Some(popup(p, spec, rows, active.as_deref(), |s: &mut H, key, tx| on_pointed(s, key, tx), |s: &mut H, key, tx| on_pick(s, key, tx)))
}