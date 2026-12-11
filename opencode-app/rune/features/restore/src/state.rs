
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use opencode_kit::servers::{ServerKey, TabKey};
use serde_json::{Value, json};

use crate::{Parked, copies, draft_doc, preview, undo};

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum RestoreRoute {
    #[default]
    Home,
    Session { server: ServerKey, id: String },
    Draft(String),
}

impl RestoreRoute {
    pub fn session(server: ServerKey, id: impl Into<String>) -> RestoreRoute {
        RestoreRoute::Session { server, id: id.into() }
    }

    pub fn draft_key(&self) -> Option<String> {
        match self {
            RestoreRoute::Session { id, .. } | RestoreRoute::Draft(id) => Some(id.clone()),
            RestoreRoute::Home => None,
        }
    }

    pub fn session_id(&self) -> Option<&str> {
        match self {
            RestoreRoute::Session { id, .. } => Some(id.as_str()),
            RestoreRoute::Home | RestoreRoute::Draft(_) => None,
        }
    }

    pub fn server(&self) -> Option<&ServerKey> {
        match self {
            RestoreRoute::Session { server, .. } => Some(server),
            RestoreRoute::Home | RestoreRoute::Draft(_) => None,
        }
    }
}

pub fn draft_key(route: &RestoreRoute) -> Option<String> {
    route.draft_key()
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RestoreTab {
    pub uid: String,
    pub id: String,
    pub server: ServerKey,
    pub title: String,
    pub is_draft: bool,
}

impl RestoreTab {
    pub fn key(&self) -> TabKey {
        if self.is_draft {
            TabKey::draft(self.id.clone())
        } else {
            TabKey::session(self.server.clone(), self.id.clone())
        }
    }

    pub fn matches(&self, server: &ServerKey, id: &str) -> bool {
        self.id == id && (self.is_draft || self.server == *server)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OrganizeState {
    pub collapsed: bool,
    pub expanded: HashSet<String>,
    pub order: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StorageNotice {
    Memory(String),
    InUse,
    Waiting,
    Damaged(String),
    Checkpoint,
    FirstRun,
    Saving,
    NotSaving { full: bool, why: String },
    SeedDroppedDrafts { count: usize, official_dir: String },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WorkingPlacement {
    #[default]
    Shelf,
    Inline,
}

impl WorkingPlacement {
    pub fn name(self) -> &'static str {
        match self {
            WorkingPlacement::Shelf => "shelf",
            WorkingPlacement::Inline => "inline",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InboxUi {
    pub working_expanded: bool,
    pub recent_expanded: bool,
    pub archived_expanded: bool,
    pub working_placement: WorkingPlacement,
    pub home_automations: bool,
}

impl Default for InboxUi {
    fn default() -> Self {
        InboxUi { working_expanded: true, recent_expanded: false, archived_expanded: false, working_placement: WorkingPlacement::Shelf, home_automations: false }
    }
}

impl InboxUi {
    pub fn to_json(self) -> Value {
        self.to_json_with_cutoffs(None)
    }

    pub fn to_json_with_cutoffs(self, cutoffs: Option<&BTreeMap<String, i64>>) -> Value {
        let mut out = json!({
            "workingExpanded": self.working_expanded,
            "recentExpanded": self.recent_expanded,
            "archivedExpanded": self.archived_expanded,
            "workingPlacement": self.working_placement.name(),
            "homeAutomationsExpanded": self.home_automations,
        });
        if let (Some(map), Some(obj)) = (cutoffs, out.as_object_mut()) {
            let entries: serde_json::Map<String, Value> = map.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
            obj.insert("serverCutoffs".into(), Value::Object(entries));
        }
        out
    }

    pub fn from_json(v: &Value) -> InboxUi {
        let d = InboxUi::default();
        InboxUi {
            working_expanded: v["workingExpanded"].as_bool().unwrap_or(d.working_expanded),
            recent_expanded: v["recentExpanded"].as_bool().unwrap_or(d.recent_expanded),
            archived_expanded: v["archivedExpanded"].as_bool().unwrap_or(d.archived_expanded),
            working_placement: if v["workingPlacement"].as_str() == Some("inline") { WorkingPlacement::Inline } else { WorkingPlacement::Shelf },
            home_automations: v["homeAutomationsExpanded"].as_bool().unwrap_or(d.home_automations),
        }
    }
}

pub fn parse_inbox_server_cutoffs(v: &Value) -> Option<BTreeMap<String, i64>> {
    let obj = v.get("serverCutoffs")?.as_object()?;
    let mut map = BTreeMap::new();
    for (k, val) in obj {
        if let Some(ms) = val.as_i64().or_else(|| val.as_f64().filter(|n| n.is_finite()).map(|n| n as i64)) {
            map.insert(k.clone(), ms);
        }
    }
    Some(map)
}

#[derive(Default)]
pub(crate) struct Written {
    pub(crate) keys: HashMap<&'static str, Value>,
    pub(crate) drafts: HashMap<String, String>,
}

#[derive(Debug, Default)]
pub enum Hydration {
    #[default]
    Boot,
    Loading { read: Arc<AtomicBool> },
    Done,
}

#[derive(Default)]
pub struct Restore {
    pub drafts: HashMap<String, String>,
    pub parked: HashMap<String, Parked>,
    pub shown: Option<String>,
    pub inbox: InboxUi,
    pub inbox_server_cutoffs: Option<BTreeMap<String, i64>>,
    pub unread_tabs: Vec<Value>,
    pub(crate) unread_closed: Vec<Value>,
    pub(crate) written: Written,
    pub(crate) stamp: Option<u64>,
    pub(crate) hydration: Hydration,
    pub(crate) previews: preview::Previews,
    pub(crate) copies: copies::Copies,
    pub(crate) blobs: draft_doc::Blobs,
    pub(crate) edits: HashMap<String, rune::TextEdit>,
    pub(crate) undo: undo::Kept,
}

impl Restore {
    pub fn hydrated(&self) -> bool {
        matches!(self.hydration, Hydration::Done)
    }

    pub fn hydration(&self) -> &Hydration {
        &self.hydration
    }

    pub fn unread_closed(&self) -> &[Value] {
        &self.unread_closed
    }

    pub(crate) fn blobs_pending(&self) -> impl Iterator<Item = &String> + '_ {
        self.blobs.pending_keys()
    }
}

pub(crate) fn organize_expanded_sorted(expanded: &HashSet<String>) -> Vec<&String> {
    let mut ids: Vec<&String> = expanded.iter().collect();
    ids.sort();
    ids
}

pub fn organize_json(collapsed: bool, expanded: &HashSet<String>, order: &BTreeMap<String, Vec<String>>) -> Value {
    let expanded_map: serde_json::Map<String, Value> = organize_expanded_sorted(expanded)
        .into_iter()
        .map(|k| (k.clone(), Value::Bool(true)))
        .collect();
    json!({ "projectsCollapsed": collapsed, "expanded": expanded_map, "order": order })
}

pub fn parse_organize(v: &Value) -> OrganizeState {
    let strings = |v: &Value| v.as_array().into_iter().flatten().filter_map(|s| Some(s.as_str()?.to_owned())).collect::<Vec<_>>();
    let own = ServerKey::SIDECAR;
    let collapsed = v["projectsCollapsed"].as_bool().unwrap_or(false);
    let expanded = match &v["expanded"] {
        Value::Object(m) => m.iter().filter(|(_, on)| on.as_bool() == Some(true)).map(|(k, _)| k.clone()).collect(),
        list => strings(list).into_iter().map(|id| format!("{own}:{id}")).collect(),
    };
    let order = match &v["order"] {
        Value::Object(m) => m.iter().map(|(k, ids)| (k.clone(), strings(ids))).collect(),
        Value::Array(_) => std::iter::once((own.to_owned(), strings(&v["order"]))).collect(),
        _ => BTreeMap::new(),
    };
    OrganizeState { collapsed, expanded, order }
}