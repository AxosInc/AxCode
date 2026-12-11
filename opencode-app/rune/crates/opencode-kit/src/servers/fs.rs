
use std::time::Duration;

use serde_json::Value;

use super::probe::{HttpBase, RequestError, get_json};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    File,
    Directory,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::File => "file",
            Kind::Directory => "directory",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    pub absolute: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Listing {
    pub location: String,
    pub entries: Vec<Entry>,
}

pub const LIST_TIMEOUT: Duration = Duration::from_secs(15);

pub fn list(http: &HttpBase, location: Option<&str>, path: Option<&str>, timeout: Duration) -> Result<Listing, RequestError> {
    let query = [location.map(|d| ("location%5Bdirectory%5D", d)), path.map(|p| ("path", p))];
    listing(get_json(http, &with_query("/api/fs/list", &query), timeout)?)
}

pub fn find(http: &HttpBase, location: Option<&str>, query: &str, kind: Option<Kind>, limit: Option<u32>, timeout: Duration) -> Result<Listing, RequestError> {
    let limit = limit.map(|l| l.to_string());
    let params = [location.map(|d| ("location%5Bdirectory%5D", d)), Some(("query", query)), kind.map(|k| ("type", k.name())), limit.as_deref().map(|l| ("limit", l))];
    listing(get_json(http, &with_query("/api/fs/find", &params), timeout)?)
}

fn with_query(path: &str, params: &[Option<(&str, &str)>]) -> String {
    let q: Vec<String> = params.iter().flatten().map(|(k, v)| format!("{k}={}", crate::client::encode_component(v))).collect();
    if q.is_empty() { path.to_owned() } else { format!("{path}?{}", q.join("&")) }
}

fn listing(v: Value) -> Result<Listing, RequestError> {
    let location = v["location"]["directory"].as_str().ok_or_else(|| RequestError::Body("no location".into()))?.to_owned();
    let entries = v["data"]
        .as_array()
        .ok_or_else(|| RequestError::Body("no data".into()))?
        .iter()
        .filter_map(|e| {
            let kind = match e["type"].as_str()? {
                "directory" => Kind::Directory,
                "file" => Kind::File,
                _ => return None,
            };
            let absolute = absolute_path(e["path"].as_str()?, &location);
            Some(Entry { name: crate::path::basename(&absolute).to_owned(), kind, absolute })
        })
        .collect();
    Ok(Listing { location, entries })
}

pub fn absolute_path(input: &str, current: &str) -> String {
    let value = normalize_drive(input);
    let absolute = if root(&value).is_empty() { join(current, &value) } else { value };
    canonical(&absolute)
}

pub fn canonical(path: &str) -> String {
    let value = normalize_drive(path);
    let root = root(&value);
    let mut out: Vec<&str> = Vec::new();
    for part in value[root.len()..].split('/') {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            p => out.push(p),
        }
    }
    join(&root, &out.join("/"))
}

fn normalize(input: &str) -> String {
    let value = input.replace('\\', "/");
    let collapse = |s: &str| {
        let mut out = String::with_capacity(s.len());
        for c in s.chars() {
            if !(c == '/' && out.ends_with('/')) {
                out.push(c);
            }
        }
        out
    };
    if value.starts_with("//") && !value.starts_with("///") {
        return format!("//{}", collapse(&value[2..]));
    }
    collapse(&value)
}

fn normalize_drive(input: &str) -> String {
    let value = normalize(input);
    if is_drive(&value) { format!("{value}/") } else { value }
}

fn is_drive(v: &str) -> bool {
    let b = v.as_bytes();
    b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

fn trim(input: &str) -> String {
    let value = normalize_drive(input);
    let b = value.as_bytes();
    if value == "/" || value == "//" || (b.len() == 3 && is_drive(&value[..2]) && b[2] == b'/') {
        return value;
    }
    value.trim_end_matches('/').to_owned()
}

fn join(base: &str, relative: &str) -> String {
    let root = trim(base);
    let path = trim(relative);
    let path = path.trim_start_matches('/');
    if root.is_empty() {
        return path.to_owned();
    }
    if path.is_empty() {
        return root;
    }
    if root.ends_with('/') { format!("{root}{path}") } else { format!("{root}/{path}") }
}

fn root(input: &str) -> String {
    let value = normalize_drive(input);
    if let Some(rest) = value.strip_prefix("//") {
        let mut parts = rest.split('/');
        return match (parts.next(), parts.next()) {
            (Some(server), Some(share)) if !server.is_empty() && !share.is_empty() => format!("//{server}/{share}"),
            _ => "//".to_owned(),
        };
    }
    if value.starts_with('/') {
        return "/".to_owned();
    }
    let b = value.as_bytes();
    if b.len() >= 3 && is_drive(&value[..2]) && b[2] == b'/' {
        return value[..3].to_owned();
    }
    String::new()
}