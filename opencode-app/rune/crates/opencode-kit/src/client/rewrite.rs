
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Map, Value, json};

use super::{Prompt, Server, list, message_id};
use crate::wire_error::WireError;

#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    Moved(Vec<(String, String)>),
    Committed,
    Admitted,
    Hidden(String),
}

pub struct Replace {
    pub original: String,
    pub admission: Value,
    pub moved: HashMap<String, String>,
}

impl Server {
    pub fn inbox_items(&self, session: &str) -> Result<Vec<Value>, WireError> {
        self.read_media_refs(&format!("/api/session/{session}/inbox")).map(|v| list(&v))
    }

    fn holds_prompt(&self, session: &str, id: &str) -> bool {
        let listed = self.inbox_items(session).is_ok_and(|items| items.iter().any(|i| i["id"] == id));
        listed || self.read_media_refs(&format!("/api/session/{session}/message?limit=20&order=desc")).is_ok_and(|v| list(&v).iter().any(|m| m["id"] == id))
    }

    fn admit(&self, session: &str, id: &str, body: &Value) -> Result<(), WireError> {
        let mut body = body.clone();
        body["id"] = id.into();
        self.write("POST", &format!("/api/session/{session}/prompt"), Some(body)).map(|_| ())
    }

    pub fn rewrite_queue(
        &self,
        session: &str,
        order: Option<&[String]>,
        replace: Option<&Replace>,
        abort: &AtomicBool,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<(), WireError> {
        let aborted = || abort.load(Ordering::SeqCst);
        if aborted() {
            return Err("aborted".into());
        }
        let pending = self.inbox_items(session)?;
        if aborted() {
            return Err("aborted".into());
        }
        if pending.iter().any(|i| i["delivery"] == "queue" && i["type"] != "user") {
            return Err("Queued control items block reordering".into());
        }
        let current: Vec<&Value> = pending.iter().filter(|i| i["type"] == "user" && i["delivery"] == "queue").collect();
        let ordered: Vec<&Value> = match order {
            Some(ids) => ids.iter().filter_map(|id| current.iter().find(|i| i["id"] == id.as_str()).copied()).collect(),
            None => current.clone(),
        };
        let original = replace.map(|r| r.original.as_str());
        if ordered.len() != current.len() || original.is_some_and(|o| !current.iter().any(|i| i["id"] == o)) {
            return Err("Queued prompts changed before reordering".into());
        }
        let Some(changed) = ordered.iter().enumerate().position(|(k, i)| i["id"] != current[k]["id"] || original.is_some_and(|o| i["id"] == o)) else {
            return Ok(());
        };
        self.rewrite_suffix(session, &current, &ordered, changed, replace, abort, progress)
    }

    pub fn restore_queued(&self, session: &str, id: &str, body: &Value, at: usize) -> Result<(), WireError> {
        if let Err(e) = self.admit(session, id, body)
            && !self.holds_prompt(session, id)
        {
            return Err(e);
        }
        if body["delivery"] != "queue" {
            return Ok(());
        }
        let pending = self.inbox_items(session)?;
        let queued: Vec<String> =
            pending.iter().filter(|i| i["type"] == "user" && i["delivery"] == "queue").filter_map(|i| i["id"].as_str().map(str::to_owned)).collect();
        let Some(now) = queued.iter().position(|q| q == id) else { return Ok(()) };
        if at >= now {
            return Ok(());
        }
        let mut order = queued;
        let restored = order.remove(now);
        order.insert(at, restored);
        self.rewrite_queue(session, Some(&order), None, &AtomicBool::new(false), &mut |_| {}).or(Ok(()))
    }

    pub fn rewrite_queue_first(
        &self,
        session: &str,
        id: &str,
        after: &[String],
        abort: &AtomicBool,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<(), WireError> {
        if abort.load(Ordering::SeqCst) {
            return Err("aborted".into());
        }
        let pending = self.inbox_items(session)?;
        if abort.load(Ordering::SeqCst) {
            return Err("aborted".into());
        }
        if pending.iter().any(|i| i["delivery"] == "queue" && i["type"] != "user") {
            return Err("Queued control items block reordering".into());
        }
        let current: Vec<&Value> = pending.iter().filter(|i| i["type"] == "user" && i["delivery"] == "queue").collect();
        let Some(pos) = current.iter().position(|i| i["id"] == id) else {
            return Ok(());
        };
        let target = current[pos];
        let mut ordered: Vec<&Value> = current.iter().enumerate().filter(|(k, _)| *k != pos).map(|(_, i)| *i).collect();
        let insert_at = ordered
            .iter()
            .rposition(|i| after.iter().any(|a| i["id"] == a.as_str()))
            .map_or(0, |k| k + 1);
        ordered.insert(insert_at, target);
        let Some(changed) = ordered.iter().enumerate().position(|(k, i)| i["id"] != current[k]["id"]) else {
            return Ok(());
        };
        self.rewrite_suffix(session, &current, &ordered, changed, None, abort, progress)
    }

    fn rewrite_suffix(
        &self,
        session: &str,
        current: &[&Value],
        ordered: &[&Value],
        changed: usize,
        replace: Option<&Replace>,
        abort: &AtomicBool,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<(), WireError> {
        let aborted = || abort.load(Ordering::SeqCst);
        let moved: Vec<(String, String)> = ordered[changed..]
            .iter()
            .map(|i| {
                let id = id_of(i);
                let next = replace.and_then(|r| r.moved.get(&id).cloned()).unwrap_or_else(message_id);
                (id, next)
            })
            .collect();
        progress(Progress::Moved(moved.clone()));
        let mut replacements: Vec<String> = Vec::new();
        let withdraw = |replacements: &[String], progress: &mut dyn FnMut(Progress)| {
            for id in replacements {
                if self.cancel_inbox(session, id).is_ok() {
                    progress(Progress::Hidden(id.clone()));
                }
            }
        };
        for (item, (old, id)) in ordered[changed..].iter().zip(&moved) {
            let admission = match replace.filter(|r| r.original == *old) {
                Some(r) => with_delivery(&r.admission, "queue"),
                None => copy(&item["payload"]),
            };
            if aborted() {
                withdraw(&replacements, progress);
                return Err("aborted".into());
            }
            replacements.push(id.clone());
            if let Err(e) = self.admit(session, id, &admission) {
                withdraw(&replacements, progress);
                return Err(e);
            }
        }
        if aborted() {
            withdraw(&replacements, progress);
            return Err("aborted".into());
        }
        progress(Progress::Committed);
        if replace.is_some() {
            progress(Progress::Admitted);
        }
        let mut replaced: Vec<String> = current[changed..].iter().map(|i| id_of(i)).collect();
        if replace.is_some() {
            replaced.reverse();
        }
        for id in replaced {
            self.cancel_inbox(session, &id)?;
            progress(Progress::Hidden(id));
        }
        Ok(())
    }

    pub fn steer_edit(&self, session: &str, original: &str, id: &str, admission: &Value, abort: &AtomicBool, progress: &mut dyn FnMut(Progress)) -> Result<(), WireError> {
        if abort.load(Ordering::SeqCst) {
            return Err("aborted".into());
        }
        let pending = self.inbox_items(session)?;
        if !pending.iter().any(|i| i["id"] == original && i["type"] == "user" && i["delivery"] == "queue") {
            return Err("Queued prompt was delivered before the edit".into());
        }
        if abort.load(Ordering::SeqCst) {
            return Err("aborted".into());
        }
        progress(Progress::Committed);
        if let Err(e) = self.admit(session, id, &with_delivery(admission, "steer"))
            && !self.holds_prompt(session, id)
        {
            return Err(e);
        }
        progress(Progress::Admitted);
        self.cancel_inbox(session, original).or_else(|_| self.cancel_inbox(session, original))
    }
}

fn id_of(item: &Value) -> String {
    item["id"].as_str().unwrap_or_default().to_owned()
}

fn with_delivery(admission: &Value, delivery: &str) -> Value {
    let mut body = admission.clone();
    body["delivery"] = delivery.into();
    if delivery == "queue" {
        body["resume"] = false.into();
    } else if let Some(obj) = body.as_object_mut() {
        obj.remove("resume");
    }
    body
}

pub fn readmission(_session: &str, payload: &Value, delivery: &str) -> Value {
    with_delivery(&copy(payload), delivery)
}

fn copy(payload: &Value) -> Value {
    let mut body = json!({ "text": payload["text"], "delivery": "queue", "resume": false });
    if let Some(files) = payload["files"].as_array() {
        body["files"] = files.iter().map(|f| file_input(f, f.get("mention").cloned())).collect();
    }
    for key in ["agents", "skills", "metadata"] {
        if !payload[key].is_null() {
            body[key] = payload[key].clone();
        }
    }
    body
}

fn file_input(file: &Value, mention: Option<Value>) -> Value {
    let mut v = json!({ "uri": stored_uri(file) });
    if !file["name"].is_null() {
        v["name"] = file["name"].clone();
    }
    if !file["description"].is_null() {
        v["description"] = file["description"].clone();
    }
    if let Some(m) = mention.filter(|m| !m.is_null()) {
        v["mention"] = m;
    }
    v
}

fn stored_uri(file: &Value) -> String {
    if file["source"]["type"] == "uri"
        && let Some(uri) = file["source"]["uri"].as_str()
    {
        return uri.to_owned();
    }
    if let Some(uri) = file["uri"].as_str() {
        return uri.to_owned();
    }
    format!("data:{};base64,{}", file["mime"].as_str().unwrap_or_default(), file["data"].as_str().unwrap_or_default())
}

pub fn is_composer_file(file: &Value) -> bool {
    file.get("mention").is_none_or(Value::is_null) && (file["source"].is_null() || file["source"]["type"] == "inline")
}

pub fn queued_text(payload: &Value) -> String {
    match payload["metadata"]["displayText"].as_str().filter(|t| !t.is_empty()) {
        Some(t) => t.to_owned(),
        None => payload["text"].as_str().unwrap_or_default().to_owned(),
    }
}

pub fn edited_admission(_session: &str, payload: &Value, prompt: &Prompt) -> Value {
    let request = prompt.body();
    let text = prompt.display_text.clone().unwrap_or_else(|| prompt.text.clone());
    let display = queued_text(payload);
    let original = payload["text"].as_str().unwrap_or_default();
    let notes = if !display.is_empty() && original.starts_with(&display) { &original[display.len()..] } else { "" };
    let mention = |m: &Value| -> Option<Value> {
        let t = m["text"].as_str()?;
        let at = text.find(t)?;
        let start = text[..at].encode_utf16().count();
        Some(json!({ "text": t, "start": start, "end": start + t.encode_utf16().count() }))
    };
    let mentioned = |v: &Value| v["mention"]["text"].as_str().is_none_or(|t| text.contains(t));
    let empty = Vec::new();
    let listed = |v: &Value, key: &str| -> Vec<Value> { v[key].as_array().unwrap_or(&empty).clone() };
    let merge = |key: &str, same: &dyn Fn(&Value, &Value) -> bool, out: &dyn Fn(&Value) -> Value| -> Vec<Value> {
        let typed = listed(&request, key);
        listed(payload, key)
            .iter()
            .filter(|o| mentioned(o) && !typed.iter().any(|t| same(o, t)))
            .chain(typed.iter())
            .map(out)
            .collect()
    };
    let agents = merge("agents", &|a, b| a["name"] == b["name"], &|a| {
        let mut v = json!({ "name": a["name"] });
        if let Some(m) = mention(&a["mention"]) {
            v["mention"] = m;
        }
        v
    });
    let skills = merge("skills", &|a, b| a["id"] == b["id"], &|s| {
        let mut v = json!({ "id": s["id"] });
        if let Some(m) = mention(&s["mention"]) {
            v["mention"] = m;
        }
        v
    });
    let typed = listed(&request, "files");
    let files: Vec<Value> = listed(payload, "files")
        .iter()
        .filter(|f| !is_composer_file(f) && mentioned(f) && !typed.iter().any(|t| t["uri"] == stored_uri(f).as_str()))
        .map(|f| file_input(f, mention(&f["mention"])))
        .chain(typed.iter().map(|f| {
            let mut v = json!({ "uri": f["uri"] });
            if !f["name"].is_null() {
                v["name"] = f["name"].clone();
            }
            if !f["mention"].is_null() {
                v["mention"] = f["mention"].clone();
            }
            v
        }))
        .collect();
    let mut metadata = payload["metadata"].as_object().cloned().unwrap_or_else(Map::new);
    metadata.insert("comments".into(), if notes.is_empty() { json!([]) } else { payload["metadata"]["comments"].clone() });
    metadata.insert("displayText".into(), text.clone().into());
    metadata.insert("attachments".into(), prompt.attachments.iter().map(|a| json!({ "name": a.name, "mime": a.mime, "path": a.path })).collect());
    json!({
        "text": format!("{}{notes}", request["text"].as_str().unwrap_or_default()),
        "files": files,
        "agents": agents,
        "skills": skills,
        "metadata": metadata,
    })
}