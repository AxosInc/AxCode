
use std::sync::{Arc, Mutex};

use opencode_kit::model::{Project, SessionInfo};
use opencode_search::SearchFold;
use opencode_search::fulltext::{self, Kind, Snippet};
use opencode_storage::Storage;

const MIN_CHARS: usize = 2;
const SNIPPET: usize = 90;
pub const ROWS: usize = 20;

pub trait FulltextHost: opencode_kernel::AppEnv {
    fn fulltext(&self) -> &Surfaces;
    fn fulltext_mut(&mut self) -> &mut Surfaces;

    fn surface_query(&self, which: Surface) -> &str;
    fn active_server_key(&self) -> &str;
    fn palette_archived(&self) -> bool {
        false
    }
    fn home_selected_id(&self) -> Option<String> {
        None
    }

    fn root_of<'a>(&'a self, id: &'a str) -> &'a str {
        id
    }
    fn session(&self, id: &str) -> Option<&SessionInfo>;
    fn search_session(&self, id: &str) -> Option<&SessionInfo>;
    fn project_for_session(&self, session: &SessionInfo) -> Option<&Project>;
    fn tab_title_and_dir(&self, session_id: &str) -> Option<(&str, &str)> {
        let _ = session_id;
        None
    }

    fn with_storage(&self, op: Box<dyn FnOnce(&Storage) + Send>);
}

#[derive(Clone, Debug)]
pub struct Row {
    pub session: String,
    pub kind: Kind,
    pub message: Option<String>,
    pub snippet: Snippet,
    pub more: usize,
    pub fallback: Option<SessionInfo>,
}

#[derive(Clone)]
pub enum Shown {
    Nothing,
    Rows(Arc<Vec<Row>>),
    Off,
}

struct Landed {
    query: String,
    hits: Result<(Coverage, Vec<Stored>), String>,
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
#[derive(Clone, Copy, PartialEq)]
enum Coverage {
    Partial,
    Complete,
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
struct Stored {
    server: String,
    session: String,
    entity: String,
    kind: String,
    title: String,
    body: String,
    updated_ms: i64,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Asking { query: String, shown: Last },
    Answered { query: String, rows: Arc<Vec<Row>>, coverage: Coverage },
    Off { query: String },
}

#[derive(Default)]
enum Last {
    #[default]
    Nothing,
    Rows(Arc<Vec<Row>>, Coverage),
    Off,
}

enum Event {
    Typed(String),
    Landed { query: String, rows: Result<(Coverage, Vec<Row>), String> },
}

enum Effect {
    Ask(String),
    Cancel,
}

impl State {
    fn query(&self) -> &str {
        match self {
            State::Idle => "",
            State::Asking { query, .. } | State::Answered { query, .. } | State::Off { query } => query,
        }
    }

    fn step(&mut self, event: Event) -> Option<Effect> {
        match (std::mem::take(self), event) {
            (state, Event::Typed(q)) if q == state.query() => {
                *self = state;
                None
            }
            (state, Event::Typed(q)) if q.chars().count() < MIN_CHARS => (!matches!(state, State::Idle)).then_some(Effect::Cancel),
            (state, Event::Typed(q)) => {
                let shown = match state {
                    State::Idle => Last::Nothing,
                    State::Asking { shown, .. } => shown,
                    State::Answered { rows, coverage, .. } => Last::Rows(rows, coverage),
                    State::Off { .. } => Last::Off,
                };
                *self = State::Asking { query: q.clone(), shown };
                Some(Effect::Ask(q))
            }
            (State::Asking { query, .. } | State::Answered { query, coverage: Coverage::Partial, .. }, Event::Landed { query: answered, rows: Ok((coverage, rows)) }) if answered == query => {
                *self = State::Answered { query, rows: Arc::new(rows), coverage };
                None
            }
            (State::Answered { query, coverage: Coverage::Partial, .. }, Event::Landed { query: answered, rows: Err(_) }) if answered == query => {
                *self = State::Off { query };
                None
            }
            (State::Asking { query, shown }, Event::Landed { query: answered, rows: Err(why) }) if answered == query => {
                if !matches!(shown, Last::Off) {
                    eprintln!("opencode-rune: message text isn't searched: {why}");
                }
                *self = State::Off { query };
                None
            }
            (state, Event::Landed { .. }) => {
                *self = state;
                None
            }
        }
    }

    fn shown(&self) -> Shown {
        match self {
            State::Idle => Shown::Nothing,
            State::Asking { shown: Last::Nothing, .. } => Shown::Nothing,
            State::Asking { shown: Last::Rows(rows, _), .. } | State::Answered { rows, .. } => Shown::Rows(rows.clone()),
            State::Asking { shown: Last::Off, .. } | State::Off { .. } => Shown::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Palette,
    Home,
}

#[derive(Default)]
pub struct FullText {
    state: State,
    inbox: Arc<Mutex<Vec<Landed>>>,
    #[cfg(not(target_arch = "wasm32"))]
    surface: opencode_storage::native::search::SearchSurface,
}

#[derive(Default)]
pub struct Surfaces {
    palette: FullText,
    home: FullText,
}

impl Surfaces {
    fn get(&self, which: Surface) -> &FullText {
        match which {
            Surface::Palette => &self.palette,
            Surface::Home => &self.home,
        }
    }

    fn get_mut(&mut self, which: Surface) -> &mut FullText {
        match which {
            Surface::Palette => &mut self.palette,
            Surface::Home => &mut self.home,
        }
    }

    pub fn shown(&self, which: Surface) -> Shown {
        self.get(which).state.shown()
    }

    pub fn indexing_history(&self, which: Surface) -> bool {
        matches!(self.get(which).state, State::Answered { coverage: Coverage::Partial, .. } | State::Asking { shown: Last::Rows(_, Coverage::Partial), .. })
    }

    pub fn rows(&self, which: Surface) -> &[Row] {
        match &self.get(which).state {
            State::Asking { shown: Last::Rows(rows, _), .. } | State::Answered { rows, .. } => rows,
            _ => &[],
        }
    }

    pub fn stage(&mut self, which: Surface, query: &str, rows: Vec<Row>) {
        self.get_mut(which).state = State::Answered { query: query.to_owned(), rows: Arc::new(rows), coverage: Coverage::Complete };
    }

    pub fn row(&self, which: Surface, id: &str) -> Option<(Arc<Vec<Row>>, usize)> {
        let Shown::Rows(rows) = self.shown(which) else { return None };
        let at = rows.iter().position(|r| r.session == id)?;
        Some((rows, at))
    }
}

fn plain(md: &str) -> String {
    let mut out = String::with_capacity(md.len());
    for line in md.lines() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") || (t.starts_with('|') && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))) {
            continue;
        }
        let t = t.trim_start_matches('#').trim_start_matches('>').trim_start();
        let mut rest = t;
        while let Some(open) = rest.find('[') {
            out.push_str(&rest[..open]);
            let after = &rest[open + 1..];
            match after.find("](").and_then(|close| after[close + 2..].find(')').map(|end| (close, close + 2 + end))) {
                Some((close, end)) => {
                    out.push_str(&after[..close]);
                    rest = &after[end + 1..];
                }
                None => {
                    out.push('[');
                    rest = after;
                }
            }
        }
        out.push_str(rest);
        out.push(' ');
    }
    let out = out.replace("**", "").replace("__", "").replace('`', "").replace('|', " ");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn kind(stored: &str) -> Kind {
    match stored {
        "draft" => Kind::Draft,
        "outbox" | "user" => Kind::UserPrompt,
        _ => Kind::AssistantReply,
    }
}

pub fn fulltext(host: &dyn FulltextHost, which: Surface) -> Shown {
    host.fulltext().shown(which)
}

pub fn indexing_history(host: &dyn FulltextHost, which: Surface) -> bool {
    host.fulltext().indexing_history(which)
}

fn fulltext_query(host: &dyn FulltextHost, which: Surface) -> String {
    host.surface_query(which).split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn poll_fulltext(host: &mut dyn FulltextHost) -> bool {
    let mut changed = false;
    for which in [Surface::Palette, Surface::Home] {
        let q = fulltext_query(host, which);
        let landed = std::mem::take(&mut *host.fulltext().get(which).inbox.lock().unwrap_or_else(|e| e.into_inner()));
        if let Some(Landed { query, hits }) = landed.into_iter().rev().find(|a| a.query == q) {
            let rows = hits.map(|(coverage, hits)| (coverage, fulltext_rank(host, which, &query, hits)));
            host.fulltext_mut().get_mut(which).state.step(Event::Landed { query, rows });
            changed = true;
        }
        let effect = host.fulltext_mut().get_mut(which).state.step(Event::Typed(q));
        match effect {
            Some(Effect::Ask(q)) => fulltext_ask(host, which, q),
            Some(Effect::Cancel) => {
                #[cfg(not(target_arch = "wasm32"))]
                host.fulltext().get(which).surface.cancel();
                changed = true;
            }
            None => {}
        }
    }
    changed
}

#[cfg(not(target_arch = "wasm32"))]
fn fulltext_ask(host: &dyn FulltextHost, which: Surface, query: String) {
    use opencode_storage::native::search::Scope;
    let ft = host.fulltext().get(which);
    let (surface, inbox, wake) = (ft.surface.clone(), ft.inbox.clone(), host.waker());
    let scope = Scope {
        server: Some(host.active_server_key().to_owned()),
        session: None,
        include_archived: which == Surface::Palette && host.palette_archived(),
    };
    host.with_storage(Box::new(move |storage| {
        let asked = query.clone();
        surface.query_live(storage, query, scope, move |_, result| {
            let hits = result
                .map(|(coverage, hits)| {
                    let coverage = match coverage {
                        opencode_storage::native::search::Coverage::Complete => Coverage::Complete,
                        opencode_storage::native::search::Coverage::Partial => Coverage::Partial,
                    };
                    (
                        coverage,
                        hits.into_iter()
                            .map(|h| Stored {
                                server: h.server,
                                session: h.session,
                                entity: h.entity,
                                kind: h.kind,
                                title: h.title,
                                body: h.body,
                                updated_ms: h.updated_ms,
                            })
                            .collect(),
                    )
                })
                .map_err(|e| e.to_string());
            inbox.lock().unwrap_or_else(|e| e.into_inner()).push(Landed { query: asked.clone(), hits });
            if let Some(w) = &wake {
                w();
            }
        });
    }));
}

#[cfg(target_arch = "wasm32")]
fn fulltext_ask(host: &dyn FulltextHost, which: Surface, query: String) {
    host.fulltext()
        .get(which)
        .inbox
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Landed { query, hits: Err("no search tables in the browser".into()) });
}

fn fulltext_rank(host: &dyn FulltextHost, which: Surface, query: &str, stored: Vec<Stored>) -> Vec<Row> {
    let server = host.active_server_key();
    let archived = which == Surface::Palette && host.palette_archived();
    let home_project = (which == Surface::Home).then(|| host.home_selected_id()).flatten();
    let here = host
        .active_session_id()
        .and_then(|id| host.session(id))
        .and_then(|s| host.project_for_session(s))
        .map(|p| p.id.clone());
    let mut hits: Vec<fulltext::Hit> = Vec::new();
    let mut kept: Vec<(usize, Option<SessionInfo>)> = Vec::new();
    for (i, h) in stored.iter().enumerate() {
        if h.server != server {
            continue;
        }
        let listed = host.search_session(host.root_of(&h.session));
        let fallback = listed.is_none().then(|| fulltext_fallback(host, h)).flatten();
        let Some(info) = listed.or(fallback.as_ref()) else { continue };
        let project = host.project_for_session(info).map(|p| p.id.as_str());
        if info.archived.is_some() != archived || home_project.as_deref().is_some_and(|p| Some(p) != project) {
            continue;
        }
        let title = if h.title.is_empty() { info.title.clone() } else { h.title.clone() };
        hits.push(fulltext::Hit {
            session: info.id.clone(),
            entity: Some(h.entity.clone()),
            kind: kind(&h.kind),
            title,
            body: plain(&h.body),
            updated_ms: h.updated_ms,
            active_project: project.is_some() && project == home_project.as_deref().or(here.as_deref()),
        });
        kept.push((i, fallback));
    }
    fulltext::rank(&hits, query, host.now_ms(), 1)
        .into_iter()
        .filter_map(|r| {
            let hit = &hits[r.hit];
            let snippet = fulltext::snippet(&hit.body, query, SNIPPET)?;
            let (at, fallback) = &kept[r.hit];
            let message = hit.entity.clone().filter(|_| matches!(stored[*at].kind.as_str(), "user" | "assistant"));
            Some(Row { session: hit.session.clone(), kind: hit.kind, message, snippet, more: r.more, fallback: fallback.clone() })
        })
        .take(ROWS)
        .collect()
}

fn fulltext_fallback(host: &dyn FulltextHost, h: &Stored) -> Option<SessionInfo> {
    let tab = host.tab_title_and_dir(&h.session).filter(|(title, _)| !title.is_empty());
    let (title, directory) = match tab {
        Some((t, d)) => (t.to_owned(), d.to_owned()),
        None if !h.title.is_empty() => (h.title.clone(), String::new()),
        None => return None,
    };
    Some(SessionInfo { id: h.session.clone(), title, directory, updated: h.updated_ms, ..SessionInfo::default() })
}

pub fn fulltext_rows(host: &dyn FulltextHost, which: Surface) -> &[Row] {
    host.fulltext().rows(which)
}

pub fn found_message(host: &dyn FulltextHost, which: Surface, id: &str, query: &str) -> Option<String> {
    found_message_in_rows(fulltext_rows(host, which), host.session(id), id, query)
}

pub fn found_message_in_rows(rows: &[Row], session: Option<&SessionInfo>, id: &str, query: &str) -> Option<String> {
    let q = query.trim();
    let fold = SearchFold::for_query(q);
    let row = rows.iter().find(|r| r.session == id)?;
    let titled = session.is_some_and(|s| fold.fold(&s.title).contains(&fold.fold(q)));
    row.message.clone().filter(|_| !titled)
}

pub fn fulltext_row(host: &dyn FulltextHost, which: Surface, id: &str) -> Option<(Arc<Vec<Row>>, usize)> {
    host.fulltext().row(which, id)
}