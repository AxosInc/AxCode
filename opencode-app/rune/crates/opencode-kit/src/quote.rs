
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use serde_json::Value;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum PromptComment {
    Quote(Quote),
    File(FileComment),
    Note(NoteComment),
}

impl From<Quote> for PromptComment {
    fn from(q: Quote) -> Self {
        PromptComment::Quote(q)
    }
}

impl From<FileComment> for PromptComment {
    fn from(f: FileComment) -> Self {
        PromptComment::File(f)
    }
}

impl From<NoteComment> for PromptComment {
    fn from(n: NoteComment) -> Self {
        PromptComment::Note(n)
    }
}

impl PromptComment {
    pub fn prompt_text(&self) -> String {
        match self {
            PromptComment::Quote(q) => q.prompt_text(),
            PromptComment::File(f) => f.prompt_text(),
            PromptComment::Note(n) => n.prompt_text(),
        }
    }

    pub fn comment(&self) -> Option<&str> {
        match self {
            PromptComment::Quote(q) => q.comment(),
            PromptComment::File(f) => Some(f.comment.trim()).filter(|c| !c.is_empty()),
            PromptComment::Note(n) => Some(n.comment.trim()).filter(|c| !c.is_empty()),
        }
    }

    pub fn json(&self) -> Value {
        match self {
            PromptComment::Quote(q) => q.json(),
            PromptComment::File(f) => f.json(),
            PromptComment::Note(n) => n.json(),
        }
    }

    pub fn parse(v: &Value) -> Option<PromptComment> {
        NoteComment::parse(v)
            .map(PromptComment::Note)
            .or_else(|| Quote::parse(v).map(PromptComment::Quote))
            .or_else(|| FileComment::parse(v).map(PromptComment::File))
    }

    pub fn quote(&self) -> Option<&Quote> {
        match self {
            PromptComment::Quote(q) => Some(q),
            PromptComment::File(_) | PromptComment::Note(_) => None,
        }
    }

    pub fn quote_mut(&mut self) -> Option<&mut Quote> {
        match self {
            PromptComment::Quote(q) => Some(q),
            PromptComment::File(_) | PromptComment::Note(_) => None,
        }
    }

    pub fn file(&self) -> Option<&FileComment> {
        match self {
            PromptComment::File(f) => Some(f),
            PromptComment::Quote(_) | PromptComment::Note(_) => None,
        }
    }

    pub fn note(&self) -> Option<&NoteComment> {
        match self {
            PromptComment::Note(n) => Some(n),
            PromptComment::Quote(_) | PromptComment::File(_) => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NoteComment {
    pub origin: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub subject: String,
    #[serde(default)]
    pub comment: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
    #[serde(skip)]
    pub live_subject: Option<String>,
    #[serde(skip)]
    pub live_href: Option<String>,
}

impl NoteComment {
    pub fn prompt_text(&self) -> String {
        let subject = self.live_subject.as_deref().unwrap_or(&self.subject);
        let trimmed = self.comment.trim();
        if trimmed.is_empty() {
            format!("The user referenced {subject}.")
        } else {
            format!("The user made the following comment regarding {subject}: {trimmed}")
        }
    }

    pub fn json(&self) -> Value {
        let mut v = serde_json::json!({
            "type": "note",
            "origin": self.origin,
            "label": self.label,
            "subject": self.subject,
            "comment": self.comment.trim(),
        });
        if let Some(t) = &self.title {
            v["title"] = t.clone().into();
        }
        if let Some(s) = &self.subtitle {
            v["subtitle"] = s.clone().into();
        }
        if let Some(i) = &self.icon {
            v["icon"] = i.clone().into();
        }
        if let Some(h) = &self.href {
            v["href"] = h.clone().into();
        }
        v
    }

    pub fn parse(v: &Value) -> Option<NoteComment> {
        if v["type"] != "note" {
            return None;
        }
        Some(NoteComment {
            origin: v["origin"].as_str()?.to_owned(),
            label: v["label"].as_str()?.to_owned(),
            title: v["title"].as_str().map(str::to_owned),
            subtitle: v["subtitle"].as_str().map(str::to_owned),
            icon: v["icon"].as_str().map(str::to_owned),
            subject: v["subject"].as_str()?.to_owned(),
            comment: v["comment"].as_str().unwrap_or_default().to_owned(),
            href: v["href"].as_str().map(str::to_owned),
            live_subject: None,
            live_href: None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommentOrigin {
    Review,
    File,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FileComment {
    pub path: String,
    pub lines: Option<(u32, u32)>,
    pub comment: String,
    pub preview: Option<String>,
    pub origin: Option<CommentOrigin>,
    #[serde(default)]
    pub id: Option<String>,
}

impl FileComment {
    pub fn prompt_text(&self) -> String {
        let range = match self.lines.map(|(a, b)| (a.min(b), a.max(b))) {
            None => "this file".to_owned(),
            Some((a, b)) if a == b => format!("line {a}"),
            Some((a, b)) => format!("lines {a} through {b}"),
        };
        format!("The user made the following comment regarding {range} of {}: {}", self.path, self.comment.trim())
    }

    pub fn json(&self) -> Value {
        let mut v = serde_json::json!({ "path": self.path });
        if let Some((a, b)) = self.lines {
            v["selection"] = serde_json::json!({ "startLine": a, "endLine": b, "startChar": 0, "endChar": 0 });
        }
        v["comment"] = self.comment.trim().into();
        if let Some(p) = &self.preview {
            v["preview"] = p.clone().into();
        }
        if let Some(o) = self.origin {
            v["origin"] = (if o == CommentOrigin::Review { "review" } else { "file" }).into();
        }
        v
    }

    pub fn parse(v: &Value) -> Option<FileComment> {
        if !v["type"].is_null() && v["type"] != "file" {
            return None;
        }
        let path = v["path"].as_str()?.to_owned();
        let comment = v["comment"].as_str()?.to_owned();
        let line = |k: &str| v["selection"][k].as_u64().and_then(|n| u32::try_from(n).ok());
        let lines = line("startLine").zip(line("endLine"));
        let origin = match v["origin"].as_str() {
            Some("review") => Some(CommentOrigin::Review),
            Some("file") => Some(CommentOrigin::File),
            _ => None,
        };
        Some(FileComment { path, lines, comment, preview: v["preview"].as_str().map(str::to_owned), origin, id: None })
    }

    pub fn lines_label(&self) -> String {
        match self.lines {
            None => String::new(),
            Some((a, b)) if a == b => format!(":{a}"),
            Some((a, b)) => format!(":{a}-{b}"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Quote {
    pub text: String,
    pub comment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Value>,
}

impl Quote {
    pub fn prompt_text(&self) -> String {
        let from = self.subject().map(|s| format!("From {s}:"));
        let lines = self.text.split('\n').map(|l| if l.is_empty() { ">".to_owned() } else { format!("> {l}") });
        let comment = self.comment().into_iter().flat_map(|c| [String::new(), c.to_owned()]);
        from.into_iter().chain(lines).chain(comment).collect::<Vec<_>>().join("\n")
    }

    pub fn legacy_prompt_text(&self) -> String {
        let lines: Vec<String> = self.text.split('\n').map(|l| format!("> {l}")).collect();
        let quote = format!("The user quoted the following from {}:\n{}", self.subject().unwrap_or("earlier in the conversation"), lines.join("\n"));
        match self.comment() {
            Some(c) => format!("{quote}\n\nThe user made the following comment regarding this quote: {c}"),
            None => quote,
        }
    }

    fn subject(&self) -> Option<&str> {
        self.source.as_ref()?["subject"].as_str()
    }

    pub fn source_label(&self) -> Option<&str> {
        self.source.as_ref()?["label"].as_str()
    }

    pub fn source_icon(&self) -> Option<&str> {
        self.source.as_ref()?["icon"].as_str()
    }

    pub fn comment(&self) -> Option<&str> {
        self.comment.as_deref().map(str::trim).filter(|c| !c.is_empty())
    }

    pub fn json(&self) -> Value {
        let mut v = serde_json::json!({ "type": "quote", "text": self.text });
        if let Some(c) = self.comment() {
            v["comment"] = c.into();
        }
        if let Some(source) = &self.source {
            v["source"] = source.clone();
        }
        v
    }

    pub fn parse(v: &Value) -> Option<Quote> {
        if v["type"] != "quote" {
            return None;
        }
        let text = v["text"].as_str()?.to_owned();
        Some(Quote { text, comment: v["comment"].as_str().map(str::to_owned), source: v["source"].is_object().then(|| v["source"].clone()) })
    }
}

pub fn source(label: &str, icon: &str, subject: &str) -> Value {
    serde_json::json!({ "label": label, "icon": icon, "subject": subject })
}

pub fn model_text(body: &str, comments: &[PromptComment]) -> String {
    let quotes = comments.iter().filter(|c| c.quote().is_some()).map(PromptComment::prompt_text);
    let rest = comments.iter().filter(|c| c.quote().is_none()).map(PromptComment::prompt_text);
    let body = std::iter::once(body.to_owned()).filter(|b| !b.is_empty()).chain(rest).collect::<Vec<_>>().join("\n");
    quotes.chain(std::iter::once(body)).filter(|block| !block.is_empty()).collect::<Vec<_>>().join("\n\n")
}

pub fn typed_text<'a>(text: &'a str, refs: &[String], comments: &[PromptComment], legacy: bool) -> Option<&'a str> {
    let strip_tail = |text: &'a str, tail: Vec<String>| {
        let tail = tail.join("\n");
        if tail.is_empty() {
            return Some(text);
        }
        text.strip_suffix(tail.as_str()).map(|head| head.strip_suffix('\n').unwrap_or(head))
    };
    if legacy {
        let said = |c: &PromptComment| c.quote().map_or_else(|| c.prompt_text(), Quote::legacy_prompt_text);
        return strip_tail(text, refs.iter().cloned().chain(comments.iter().map(said)).collect());
    }
    let lead = comments.iter().filter(|c| c.quote().is_some()).map(PromptComment::prompt_text).collect::<Vec<_>>().join("\n\n");
    let body = match text.strip_prefix(lead.as_str())? {
        rest if lead.is_empty() || rest.is_empty() => rest,
        rest => rest.strip_prefix("\n\n")?,
    };
    strip_tail(body, refs.iter().cloned().chain(comments.iter().filter(|c| c.quote().is_none()).map(PromptComment::prompt_text)).collect())
}

pub fn comment_mentions(comment: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut prev: Option<char> = None;
    let mut at = 0;
    while let Some(c) = comment[at..].chars().next() {
        let next = at + c.len_utf8();
        let word = (c == '@' && prev.is_none_or(|p| p.is_whitespace() || "([{\"'".contains(p))).then(|| {
            let rest = &comment[next..];
            &rest[..rest.find(char::is_whitespace).unwrap_or(rest.len())]
        });
        let Some(word) = word.filter(|w| !w.is_empty()) else {
            prev = Some(c);
            at = next;
            continue;
        };
        let path = word.trim_end_matches(['.', ',', '!', '?', ';', ':', ')', '}', ']', '"', '\'']);
        if !path.is_empty() && !session_mention(path) {
            out.push(path.to_owned());
        }
        prev = word.chars().next_back();
        at = next + word.len();
    }
    out
}

fn session_mention(path: &str) -> bool {
    path.strip_prefix("session:ses_").is_some_and(|id| id.len() == 26 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
}

pub fn mentions(comments: &[PromptComment]) -> Vec<String> {
    comments.iter().filter_map(PromptComment::comment).flat_map(comment_mentions).collect()
}

pub fn parse_metadata(metadata: &Value) -> Option<(String, Vec<PromptComment>)> {
    let display = metadata["displayText"].as_str()?;
    let comments = metadata["comments"].as_array()?;
    Some((display.to_owned(), comments.iter().filter_map(PromptComment::parse).collect()))
}

fn store() -> &'static Mutex<HashMap<String, Arc<[PromptComment]>>> {
    static STORE: OnceLock<Mutex<HashMap<String, Arc<[PromptComment]>>>> = OnceLock::new();
    STORE.get_or_init(Default::default)
}

pub(crate) fn retain_user_comments(keep: &dyn Fn(&str) -> bool) {
    store().lock().unwrap_or_else(PoisonError::into_inner).retain(|id, _| keep(id));
}

pub fn user_comments(id: &str) -> Arc<[PromptComment]> {
    store().lock().unwrap_or_else(PoisonError::into_inner).get(id).cloned().unwrap_or_else(|| Arc::from([]))
}

pub fn set_user_comments(id: &str, comments: Vec<PromptComment>) {
    let mut store = store().lock().unwrap_or_else(PoisonError::into_inner);
    if store.get(id).map_or(comments.is_empty(), |old| old.as_ref() == comments.as_slice()) { return; }
    crate::model::extras_changed();
    if comments.is_empty() {
        store.remove(id);
    } else {
        store.insert(id.to_owned(), comments.into());
    }
}
