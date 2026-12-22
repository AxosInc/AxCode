
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::{Arc, Mutex, Weak};

use opencode_kit::client::PathAttachment;
use opencode_kit::model::{Attachment, PromptComment};
use serde_json::{Value, json};

use crate::{ContextFile, Parked, RestoreHost};

#[derive(Default)]
pub struct Blobs {
    ids: HashMap<usize, (Weak<[u8]>, String)>,
    asked: HashSet<usize>,
    arrived: Arc<Mutex<Vec<Arrival>>>,
    pending: HashMap<String, Vec<Value>>,
    pub revision: u64,
}

enum Arrival {
    Stored { at: usize, bytes: Weak<[u8]>, id: String },
    Read { draft: String, entry: Value, file: Option<Attachment> },
}

fn address(bytes: &Arc<[u8]>) -> usize {
    Arc::as_ptr(bytes).cast::<u8>() as usize
}

impl Blobs {
    pub fn id(&self, bytes: &Arc<[u8]>) -> Option<&str> {
        let (weak, id) = self.ids.get(&address(bytes))?;
        weak.upgrade().is_some_and(|b| Arc::ptr_eq(&b, bytes)).then_some(id.as_str())
    }

    pub fn pending_for(&self, key: &str) -> Option<&Vec<Value>> {
        self.pending.get(key)
    }

    pub fn pending_keys(&self) -> impl Iterator<Item = &String> + '_ {
        self.pending.keys()
    }
}

#[derive(Default)]
pub struct Parts<'a> {
    pub pills: Vec<(usize, usize, &'a str)>,
    pub caret: Option<usize>,
    pub files: &'a [Attachment],
    pub paths: &'a [PathAttachment],
    pub context: &'a [ContextFile],
    pub quotes: Vec<&'a PromptComment>,
}

impl<'a> Parts<'a> {
    pub fn of(p: &'a Parked) -> Parts<'a> {
        Parts {
            pills: p.pills.iter().map(|(r, id)| (r.start, r.end, id.as_str())).collect(),
            caret: p.caret,
            files: &p.files,
            paths: &p.paths,
            context: &p.context,
            quotes: p.quotes.iter().collect(),
        }
    }

    pub fn any(&self, text: &str) -> bool {
        !self.files.is_empty()
            || !self.paths.is_empty()
            || !self.context.is_empty()
            || !self.quotes.is_empty()
            || (!text.trim().is_empty() && (!self.pills.is_empty() || self.caret.is_some_and(|c| c != text.len())))
    }
}

#[derive(serde::Serialize)]
struct Doc<'a> {
    text: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    caret: Option<usize>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pills: &'a [(usize, usize, &'a str)],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    paths: &'a [PathAttachment],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    context: Vec<Value>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    quotes: &'a [&'a PromptComment],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    files: Vec<Value>,
}

pub fn encode(text: &str, shell: bool, parts: Option<Parts<'_>>, blobs: &Blobs, pending: Option<&Vec<Value>>) -> Option<String> {
    let rich = parts.filter(|p| p.any(text));
    if rich.is_none() && pending.is_none_or(Vec::is_empty) {
        return match (shell, text.trim().is_empty()) {
            (true, _) => Some(json!({ "text": text, "mode": "shell" }).to_string()),
            (false, true) => None,
            (false, false) => serde_json::to_string(text).ok(),
        };
    }
    let p = rich.unwrap_or_default();
    let mut files: Vec<Value> = p
        .files
        .iter()
        .filter_map(|f| match (&f.media, blobs.id(&f.bytes)) {
            (Some(media), _) => Some(json!({ "name": f.name, "mime": f.mime, "media": media })),
            (None, Some(id)) => Some(json!({ "name": f.name, "mime": f.mime, "size": f.bytes.len(), "blob": { "id": id } })),
            (None, None) => None,
        })
        .collect();
    files.extend(pending.into_iter().flatten().cloned());
    let doc = Doc {
        text,
        mode: shell.then_some("shell"),
        caret: p.caret.filter(|&c| c != text.len()),
        pills: &p.pills,
        paths: p.paths,
        context: p.context.iter().map(|c| json!({ "path": c.path, "start": c.start, "end": c.end })).collect(),
        quotes: &p.quotes,
        files,
    };
    serde_json::to_string(&doc).ok()
}

pub struct Decoded {
    pub text: String,
    pub shell: bool,
    pub parked: Parked,
    pub stored: Vec<Value>,
}

pub fn decode(d: &Value) -> Decoded {
    let text = d.as_str().or(d["text"].as_str()).unwrap_or_default().to_owned();
    let pills = d["pills"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p[0].as_u64()? as usize..p[1].as_u64()? as usize, p[2].as_str()?.to_owned())))
        .filter(|(r, _): &(Range<usize>, String)| r.start < r.end)
        .collect();
    let context = d["context"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| Some(ContextFile { path: c["path"].as_str()?.to_owned(), start: c["start"].as_u64()? as u32, end: c["end"].as_u64()? as u32 }))
        .collect();
    let (stored, media): (Vec<Value>, Vec<Value>) = d["files"].as_array().into_iter().flatten().cloned().partition(|f| f["blob"]["id"].is_string());
    let files = media
        .iter()
        .filter_map(|f| Some(Attachment { mime: f["mime"].as_str()?.to_owned(), name: f["name"].as_str()?.to_owned(), bytes: Arc::from(&[][..]), media: Some(f["media"].as_str()?.to_owned()) }))
        .collect();
    let parked = Parked {
        pills,
        caret: d["caret"].as_u64().map(|c| c as usize),
        files,
        paths: serde_json::from_value::<Vec<PathAttachment>>(d["paths"].clone()).unwrap_or_default(),
        context,
        quotes: serde_json::from_value::<Vec<PromptComment>>(d["quotes"].clone()).unwrap_or_default(),
    };
    Decoded { text, shell: d["mode"].as_str() == Some("shell"), parked, stored }
}

pub(crate) fn read_draft_files(host: &mut dyn RestoreHost, key: &str, stored: Vec<Value>) {
    if stored.is_empty() {
        return;
    }
    let arrived = {
        let blobs = &mut host.restore_mut().blobs;
        blobs.pending.insert(key.to_owned(), stored.clone());
        blobs.arrived.clone()
    };
    let wake = host.waker();
    let key = key.to_owned();
    host.with_storage(Box::new(move |s| {
        for entry in stored {
            let (arrived, wake, draft) = (arrived.clone(), wake.clone(), key.clone());
            let id = entry["blob"]["id"].as_str().unwrap_or_default().to_owned();
            s.documents().get_blob(
                &id,
                Box::new(move |bytes| {
                    let file = bytes.and_then(|b| {
                        Some(Attachment {
                            mime: entry["mime"].as_str()?.to_owned(),
                            name: entry["name"].as_str()?.to_owned(),
                            bytes: Arc::from(b),
                            media: None,
                        })
                    });
                    arrived.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(Arrival::Read { draft, entry, file });
                    if let Some(w) = wake {
                        w();
                    }
                }),
            );
        }
    }));
}

pub fn poll_draft_files(host: &mut dyn RestoreHost) -> bool {
    let fresh: Vec<Arc<[u8]>> = {
        let r = host.restore();
        host.attach_files()
            .iter()
            .chain(r.parked.values().flat_map(|p| &p.files))
            .filter(|f| f.media.is_none() && !f.bytes.is_empty())
            .map(|f| f.bytes.clone())
            .filter(|b| r.blobs.id(b).is_none() && !r.blobs.asked.contains(&address(b)))
            .collect()
    };
    if !fresh.is_empty() {
        let wake = host.waker();
        for bytes in fresh {
            let arrived = {
                let blobs = &mut host.restore_mut().blobs;
                blobs.asked.insert(address(&bytes));
                blobs.arrived.clone()
            };
            let wake = wake.clone();
            host.with_storage(Box::new(move |s| {
                let (at, weak) = (address(&bytes), Arc::downgrade(&bytes));
                let id = s.documents().put_blob(bytes);
                arrived.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(Arrival::Stored { at, bytes: weak, id });
                if let Some(w) = wake {
                    w();
                }
            }));
        }
    }
    let arrived = std::mem::take(&mut *host.restore().blobs.arrived.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    if arrived.is_empty() {
        return false;
    }
    let mut shown = false;
    for a in arrived {
        host.restore_mut().blobs.revision += 1;
        match a {
            Arrival::Stored { at, bytes, id } => {
                let blobs = &mut host.restore_mut().blobs;
                blobs.asked.remove(&at);
                blobs.ids.insert(at, (bytes, id));
            }
            Arrival::Read { draft, entry, file } => {
                {
                    let blobs = &mut host.restore_mut().blobs;
                    if let Some(list) = blobs.pending.get_mut(&draft) {
                        list.retain(|e| *e != entry);
                        if list.is_empty() {
                            blobs.pending.remove(&draft);
                        }
                    }
                }
                let Some(file) = file else { continue };
                let id = entry["blob"]["id"].as_str().unwrap_or_default().to_owned();
                host.restore_mut().blobs.ids.insert(address(&file.bytes), (Arc::downgrade(&file.bytes), id));
                if crate::parked::composer_holds(host, &draft) {
                    host.push_attach_file(file);
                    shown = true;
                } else {
                    host.restore_mut().parked.entry(draft).or_default().files.push(file);
                }
            }
        }
    }
    shown
}