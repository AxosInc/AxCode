
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Pending {
    Permission {
        id: String,
        session: String,
        action: String,
        resources: Vec<String>,
        message: String,
        input: Vec<String>,
        can_save: bool,
        required: bool,
    },
    Form { id: String, session: String, directory: Option<String>, title: String, fields: Vec<Field> },
}

impl Pending {
    pub fn id(&self) -> &str {
        match self {
            Pending::Permission { id, .. } | Pending::Form { id, .. } => id,
        }
    }
    pub fn session(&self) -> &str {
        match self {
            Pending::Permission { session, .. } | Pending::Form { session, .. } => session,
        }
    }
    pub fn directory(&self) -> Option<&str> {
        match self {
            Pending::Permission { .. } => None,
            Pending::Form { directory, .. } => directory.as_deref(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum FieldKind {
    Text,
    Number,
    Boolean,
    Multi,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldOption {
    pub value: String,
    pub label: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub key: String,
    pub title: String,
    pub description: String,
    pub kind: FieldKind,
    pub options: Vec<FieldOption>,
    pub custom: bool,
    pub required: bool,
}

pub fn parse_permission(v: &Value) -> Option<Pending> {
    let id = s(&v["id"]);
    if id.is_empty() {
        return None;
    }
    Some(Pending::Permission {
        id,
        session: s(&v["sessionID"]),
        action: s(&v["action"]),
        resources: v["resources"].as_array().into_iter().flatten().filter_map(|r| r.as_str().map(str::to_owned)).collect(),
        message: s(&v["message"]),
        input: v["metadata"]["input"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, item)| format!("{k}: {}", item.as_str().map_or_else(|| item.to_string(), str::to_owned)))
            .collect(),
        can_save: v["save"].as_array().is_some_and(|a| !a.is_empty()),
        required: v["metadata"]["required"].as_bool() == Some(true),
    })
}

pub fn parse_form(v: &Value) -> Option<Pending> {
    let event_dir = v["eventLocation"]["directory"]
        .as_str()
        .or_else(|| v["location"]["directory"].as_str())
        .filter(|d| !d.is_empty())
        .map(str::to_owned);
    let v = if v["form"].is_object() { &v["form"] } else { v };
    let id = s(&v["id"]);
    if id.is_empty() || v["state"]["status"].as_str().is_some_and(|st| st != "pending") {
        return None;
    }
    let directory = event_dir.or_else(|| {
        v["location"]["directory"]
            .as_str()
            .or_else(|| v["directory"].as_str())
            .filter(|d| !d.is_empty())
            .map(str::to_owned)
    });
    let fields = v["fields"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["hidden"].as_bool() != Some(true) && f["type"] != "external")
        .map(|f| Field {
            key: s(&f["key"]),
            title: s(&f["title"]),
            description: s(&f["description"]),
            kind: match f["type"].as_str().unwrap_or("") {
                "boolean" => FieldKind::Boolean,
                "number" | "integer" => FieldKind::Number,
                "multiselect" => FieldKind::Multi,
                _ => FieldKind::Text,
            },
            options: f["options"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|o| FieldOption { value: s(&o["value"]), label: s(&o["label"]), description: s(&o["description"]) })
                .collect(),
            custom: f["custom"].as_bool().unwrap_or(false),
            required: f["required"].as_bool().unwrap_or(false),
        })
        .collect();
    Some(Pending::Form { id, session: s(&v["sessionID"]), directory, title: s(&v["title"]), fields })
}