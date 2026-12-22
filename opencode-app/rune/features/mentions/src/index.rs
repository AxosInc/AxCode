
use std::collections::HashMap;

use opencode_kit::model::SessionInfo;
use opencode_kit::servers::ServerKey;
use opencode_search::file_rank::file_tab_path;

use crate::fuzzysort::{self, Target, rank_session_title};
use crate::wire::session_id_ok;
use crate::{FILE_LIMIT, Item, Kind, MentionsHost, SESSIONS, shown_path, title_of};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionsStamp {
    pub sessions: (u32, u64),
    pub projects: (u32, u64),
    pub tabs_version: u64,
    pub tabs_len: usize,
}

#[derive(Default)]
pub(crate) struct Cache {
    sessions: Option<Sessions>,
    items: Option<(ItemsKey, Vec<Item>)>,
}

#[derive(Clone, PartialEq, Eq)]
struct SessionsKey {
    server: ServerKey,
    route: Option<String>,
    directory: String,
    counts: (usize, usize, usize),
    stamp: ((u32, u64), (u32, u64), u64),
}

struct Session {
    id: String,
    title: String,
    description: String,
    local: bool,
    open: bool,
    updated: i64,
}

struct Sessions {
    key: SessionsKey,
    rows: Vec<Session>,
}

#[derive(Clone, PartialEq, Eq)]
struct ItemsKey {
    query: String,
    sessions: SessionsKey,
    files: (String, usize),
    catalog: (usize, usize, usize),
    recent: Vec<String>,
}

fn group(item: &Item) -> u8 {
    match item.kind {
        Kind::Skill => 0,
        Kind::Agent => 1,
        Kind::Session => 2,
        Kind::Reference => 3,
        Kind::File if item.recent => 5,
        Kind::File => 6,
    }
}

pub fn merged_roots<'a>(sessions: &'a [SessionInfo], extra: &'a [SessionInfo]) -> Vec<&'a SessionInfo> {
    let mut by_id: HashMap<&str, &SessionInfo> = HashMap::new();
    for s in sessions.iter().filter(|s| s.parent.is_none()).chain(extra) {
        if by_id.get(s.id.as_str()).is_none_or(|old| s.updated >= old.updated) {
            by_id.insert(&s.id, s);
        }
    }
    let mut all: Vec<&SessionInfo> = by_id.into_values().collect();
    all.sort_by(|a, b| b.active_ms().cmp(&a.active_ms()).then_with(|| a.id.encode_utf16().cmp(b.id.encode_utf16())));
    all
}

pub fn mention_sessions(host: &dyn MentionsHost) -> Vec<&SessionInfo> {
    let current = host.active_session_id();
    let server = host.server_key();
    let mut all: Vec<&SessionInfo> = merged_roots(host.sessions(), host.mentions().found_sessions(&server))
        .into_iter()
        .filter(|s| Some(s.id.as_str()) != current && session_id_ok(&s.id))
        .collect();
    all.sort_by(|a, b| {
        host.session_active_ms(b)
            .cmp(&host.session_active_ms(a))
            .then_with(|| a.id.encode_utf16().cmp(b.id.encode_utf16()))
    });
    all
}

pub fn recent_files_from_tabs(strip: &[String], active: Option<&str>) -> Vec<String> {
    let file = |key: &str| key.strip_prefix("file:").and_then(file_tab_path);
    let mut all: Vec<String> = Vec::new();
    for path in strip.iter().filter_map(|key| file(key)) {
        if !all.contains(&path) {
            all.push(path);
        }
    }
    match active.and_then(file) {
        Some(active) => std::iter::once(active.clone()).chain(all.into_iter().filter(|p| *p != active)).collect(),
        None => all,
    }
}

fn sessions_key(host: &dyn MentionsHost) -> SessionsKey {
    let stamp = host.sessions_stamp();
    let server = host.server_key();
    SessionsKey {
        route: host.active_session_id().map(str::to_owned),
        directory: host.active_directory(),
        counts: (host.sessions().len(), host.mentions().found_sessions(&server).len(), stamp.tabs_len),
        stamp: (stamp.sessions, stamp.projects, stamp.tabs_version),
        server,
    }
}

fn build_sessions(host: &dyn MentionsHost, key: SessionsKey) -> Sessions {
    let project = host.project_id_at(&key.directory);
    let mut labels = HashMap::new();
    let rows = mention_sessions(host)
        .into_iter()
        .map(|s| Session {
            id: s.id.clone(),
            description: labels.entry((s.project.as_str(), s.directory.as_str())).or_insert_with(|| host.project_label(s)).clone(),
            local: project.as_ref().is_none_or(|id| *id == s.project) || s.directory == key.directory,
            open: host.is_session_tab_open(&s.id),
            updated: host.session_active_ms(s),
            title: title_of(s),
        })
        .collect();
    Sessions { key, rows }
}

fn recent_files(host: &dyn MentionsHost) -> Vec<String> {
    let Some((strip, active)) = host.side_tab_keys() else { return Vec::new() };
    recent_files_from_tabs(&strip, active.as_deref())
}

fn searched_files(host: &dyn MentionsHost, query: &str) -> Vec<String> {
    if host.is_live() {
        return host.mentions().search.files().iter().map(|p| shown_path(p)).collect();
    }
    if query.trim().is_empty() || query.chars().any(char::is_whitespace) {
        return Vec::new();
    }
    host.mentions().local_paths(query, FILE_LIMIT)
}

pub fn shown_mention(host: &dyn MentionsHost, key: &str) -> Option<Item> {
    host.mentions().cache.borrow().items.as_ref()?.1.iter().find(|i| i.key == key).cloned()
}

pub fn mention_items(host: &dyn MentionsHost) -> Vec<Item> {
    let Some(query) = host.mention_query() else { return Vec::new() };
    let sessions_key = sessions_key(host);
    let recent = recent_files(host);
    let m = host.mentions();
    let files = if host.is_live() {
        (m.search.files_query().to_owned(), m.search.files().len())
    } else {
        (m.paths_version().to_string(), m.file_index.len())
    };
    let server = &sessions_key.server;
    let key = ItemsKey {
        query: query.to_owned(),
        sessions: sessions_key.clone(),
        files,
        catalog: (m.references(server).len(), m.skills(server).len(), m.agents(server).len()),
        recent,
    };
    let mut cache_ref = m.cache.borrow_mut();
    let cache = &mut *cache_ref;
    if cache.sessions.as_ref().is_none_or(|s| s.key != sessions_key) {
        cache.sessions = Some(build_sessions(host, sessions_key));
        cache.items = None;
    }
    if let Some((k, items)) = &cache.items
        && *k == key
    {
        return items.clone();
    }
    let rows = cache.sessions.as_ref().map_or(&[][..], |s| &s.rows[..]);
    let sessions = search_sessions(rows, &key.query);
    let items = if key.query.chars().any(char::is_whitespace) { sessions } else { context_items(host, &key, sessions) };
    cache.items = Some((key, items.clone()));
    items
}

fn context_items(host: &dyn MentionsHost, key: &ItemsKey, sessions: Vec<Item>) -> Vec<Item> {
    let m = host.mentions();
    let server = &key.sessions.server;
    let references = m.references(server).iter().map(|r| Item {
        key: format!("reference:{}", r.path),
        kind: Kind::Reference,
        label: format!("@{}", r.name),
        description: r.description.clone(),
        content: format!("@{}", r.name),
        recent: false,
    });
    let skills = m.skills(server).iter().map(|s| Item {
        key: format!("skill:{}", s.id),
        kind: Kind::Skill,
        label: format!("@{}", s.id),
        description: s.description.split_whitespace().collect::<Vec<_>>().join(" "),
        content: format!("@{}", s.id),
        recent: false,
    });
    let agents = m.agents(server).iter().map(|(name, _)| Item {
        key: format!("agent:{name}"),
        kind: Kind::Agent,
        label: format!("@{name}"),
        description: String::new(),
        content: format!("@{name}"),
        recent: false,
    });
    let file = |path: &str, recent: bool| Item {
        key: format!("file:{path}"),
        kind: Kind::File,
        label: path.to_owned(),
        description: String::new(),
        content: format!("@{path}"),
        recent,
    };
    let recent = key.recent.iter().map(|p| file(p, true));
    let searched: Vec<Item> = searched_files(host, &key.query).into_iter().filter(|p| !key.recent.contains(p)).map(|p| file(&p, false)).collect();
    let all: Vec<Item> = references.chain(skills).chain(agents).chain(sessions).chain(recent).chain(searched).collect();
    let needle = key.query.to_lowercase();
    let mut items = if needle.is_empty() {
        all
    } else {
        let skip = |i: &Item| i.kind == Kind::Session || (i.kind == Kind::File && !i.recent);
        let (skipped, filterable): (Vec<Item>, Vec<Item>) = all.into_iter().partition(skip);
        let targets: Vec<[Target; 1]> = filterable.iter().map(|i| [Target::new(&i.label)]).collect();
        let objects: Vec<&[Target]> = targets.iter().map(|t| &t[..]).collect();
        let found = fuzzysort::go(&needle, &objects);
        let mut filterable: Vec<Option<Item>> = filterable.into_iter().map(Some).collect();
        found.into_iter().filter_map(|i| filterable[i].take()).chain(skipped).collect()
    };
    items.sort_by_key(group);
    items
}

fn search_sessions(rows: &[Session], query: &str) -> Vec<Item> {
    let exact_id = crate::parse_session_id_word(query);
    let mut found: Vec<(&Session, u8)> = rows
        .iter()
        .filter(|s| !query.is_empty() || s.local)
        .filter_map(|s| {
            let rank = if query.is_empty() || exact_id == Some(s.id.as_str()) {
                0
            } else {
                rank_session_title(&s.title, query)?
            };
            Some((s, rank))
        })
        .collect();
    found.sort_by(|(a, x), (b, y)| b.local.cmp(&a.local).then(x.cmp(y)).then(b.open.cmp(&a.open)).then(b.updated.cmp(&a.updated)));
    found
        .into_iter()
        .take(SESSIONS)
        .map(|(s, _)| Item {
            key: format!("session:{}", s.id),
            kind: Kind::Session,
            content: format!("@{}", s.title),
            label: s.title.clone(),
            description: s.description.clone(),
            recent: false,
        })
        .collect()
}