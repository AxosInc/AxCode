
use std::time::Duration;

use serde_json::Value;

use crate::client::{Prompt, Server, encode_component, export_filename};
use crate::model::{self, Delivery, ModelRef, Pending, SessionInfo};
use crate::wire_error::{WireError, WireKind};

const REVERT_TIMEOUT: Duration = Duration::from_secs(30);
const FORK_TIMEOUT: Duration = Duration::from_secs(30);

impl Server {
    pub fn shell(&self, session: &str, id: Option<&str>, command: &str) -> Result<(), WireError> {
        let mut body = serde_json::json!({ "command": command });
        if let Some(id) = id {
            body["id"] = id.into();
        }
        self.write_raw("POST", &format!("/api/session/{session}/shell"), Some(body.to_string().into_bytes()), None).map(|_| ())
    }

    pub fn rename_session(&self, session: &str, title: &str) -> Result<(), WireError> {
        let timeout = if title.is_empty() { Duration::from_secs(90) } else { Duration::from_secs(15) };
        self.write_within("PATCH", &format!("/api/session/{session}"), Some(serde_json::json!({ "title": title })), timeout).map(|_| ())
    }

    pub fn remove_worktree_force(&self, project: &str, directory: &str, force: bool) -> Result<(), WireError> {
        let body = serde_json::json!({ "projectID": project, "directory": directory, "force": force });
        let timeout = Duration::from_secs(if force { 120 } else { 60 });
        self.write_within("DELETE", "/api/worktree", Some(body), timeout).map(|_| ())
    }

    pub fn view(&self, session: &str, idle: i64) -> Result<(), WireError> {
        self.write("POST", &format!("/api/session/{session}/view"), Some(serde_json::json!({ "idle": idle }))).map(|_| ())
    }

    pub fn set_metadata(&self, session: &str, metadata: Value) -> Result<(), WireError> {
        self.write("PATCH", &format!("/api/session/{session}"), Some(serde_json::json!({ "metadata": metadata }))).map(|_| ())
    }

    pub fn archive(&self, session: &str) -> Result<(), WireError> {
        self.write("PATCH", &format!("/api/session/{session}"), Some(serde_json::json!({ "archived": true }))).map(|_| ())
    }

    pub fn unarchive(&self, session: &str) -> Result<(), WireError> {
        self.write("PATCH", &format!("/api/session/{session}"), Some(serde_json::json!({ "archived": false }))).map(|_| ())
    }

    pub fn wait(&self, session: &str) -> Result<(), WireError> {
        self.write_within("POST", &format!("/api/experimental/session/{session}/wait"), None, REVERT_TIMEOUT).map(|_| ())
    }

    pub fn move_session(&self, session: &str, directory: &str) -> Result<(), WireError> {
        self.write_within("POST", &format!("/api/session/{session}/move"), Some(serde_json::json!({ "directory": directory })), Duration::from_secs(30)).map(|_| ())
    }

    pub fn revert_stage(&self, session: &str, message: &str) -> Result<Value, WireError> {
        self.write_within("POST", &format!("/api/session/{session}/revert/stage"), Some(serde_json::json!({ "messageID": message })), REVERT_TIMEOUT)
    }

    pub fn revert_to(&self, session: &str, message: &str) -> Result<Value, WireError> {
        self.interrupt(session)?;
        self.wait(session)?;
        self.revert_stage(session, message)
    }

    pub fn revert_clear(&self, session: &str) -> Result<(), WireError> {
        self.write_within("DELETE", &format!("/api/session/{session}/revert"), None, REVERT_TIMEOUT).map(|_| ())
    }

    pub fn revert_commit(&self, session: &str) -> Result<(), WireError> {
        self.write_within("POST", &format!("/api/session/{session}/revert/commit"), None, REVERT_TIMEOUT).map(|_| ())
    }

    pub fn take_back(&self, session: &str, message: &str) -> Result<(), WireError> {
        self.wait(session)?;
        let stage = serde_json::json!({ "messageID": message, "files": false });
        self.write_within("POST", &format!("/api/session/{session}/revert/stage"), Some(stage), REVERT_TIMEOUT)?;
        self.revert_commit(session)
    }

    pub(crate) fn prepare_from_revert(&self, session: &str, prompt: &Prompt) -> Result<(), WireError> {
        if prompt.delivery != Some(Delivery::Queue)
            && let Some(agent) = &prompt.agent
        {
            self.switch_agent(session, agent)?;
        }
        self.revert_commit(session)?;
        if prompt.delivery != Some(Delivery::Queue)
            && let Some(m) = &prompt.model
        {
            self.switch_model(session, m)?;
        }
        Ok(())
    }

    pub fn send_from_revert(&self, session: &str, prompt: &Prompt) -> Result<Option<String>, WireError> {
        self.prepare_from_revert(session, prompt)?;
        if prompt.command.is_some() {
            return self.write_bytes(&format!("/api/session/{session}/command"), prompt.command_body().to_string().into_bytes(), crate::client::Expect::Command).map(|_| None);
        }
        let prompt = self.with_mentions(None, session, prompt);
        let v = self.write_bytes(&format!("/api/session/{session}/prompt"), prompt.body_bytes(), crate::client::Expect::Prompt(prompt.id.as_deref()))?;
        Ok(v["data"]["id"].as_str().map(str::to_owned))
    }

    pub fn compact(&self, session: &str, id: &str, model: Option<&ModelRef>) -> Result<(), WireError> {
        if let Some(m) = model {
            self.switch_model(session, m)?;
        }
        let body = if id.is_empty() {
            serde_json::json!({})
        } else {
            serde_json::json!({ "id": id })
        };
        self.write("POST", &format!("/api/session/{session}/compact"), Some(body)).map(|_| ())
    }

    pub fn export_session(&self, session: &str) -> Result<(String, String), WireError> {
        let v = self.get_json(&format!("/api/session/{session}"), None, Duration::from_secs(60)).map(|(v, _)| v)?;
        let info = v.get("data").unwrap_or(&v).clone();
        let mut messages = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let mut page_limit: usize = 200;
            let (path, mut page) = loop {
                let path = match &cursor {
                    Some(c) => format!("/api/session/{session}/message?limit={page_limit}&cursor={}", encode_component(c)),
                    None => format!("/api/session/{session}/message?limit={page_limit}&order=asc"),
                };
                match self.read_inline_page(&path, page_limit == 1) {
                    Ok(v) => break (path, v),
                    Err(e) if matches!(e.kind, WireKind::TooLarge { .. } | WireKind::PartialOutput { .. }) && page_limit > 1 => {
                        page_limit = match page_limit {
                            200 => 50,
                            50 => 10,
                            _ => 1,
                        };
                    }
                    Err(e) => return Err(e),
                }
            };
            let Some(rows) = page["data"].as_array_mut() else {
                return Err(WireError::new("GET", &path, WireKind::Shape("missing message list".into())));
            };
            messages.append(rows);
            cursor = page["cursor"]["next"].as_str().map(str::to_owned);
            if cursor.is_none() {
                break;
            }
        }
        let name = export_filename(&info, session);
        let json = serde_json::to_string_pretty(&serde_json::json!({ "info": info, "messages": messages }))
            .map_err(|e| WireError::new("GET", &format!("/api/session/{session}/message"), WireKind::Other(e.to_string())))?;
        Ok((name, json))
    }

    pub fn fork_session(&self, session: &str, before: Option<&str>) -> Result<SessionInfo, WireError> {
        let body = match before {
            Some(id) => serde_json::json!({ "before": id }),
            None => serde_json::json!({}),
        };
        let path = format!("/api/session/{session}/fork");
        let v = self.write_within("POST", &path, Some(body), FORK_TIMEOUT)?;
        let info = model::parse_session(v.get("data").unwrap_or(&v));
        if info.id.is_empty() { Err(WireError::new("POST", &path, WireKind::Shape("no session in the reply".into()))) } else { Ok(info) }
    }

    pub fn reply_form_in(&self, session: &str, form: &str, answer: Value, directory: Option<&str>) -> Result<(), WireError> {
        let path = format!("/api/session/{session}/form/{form}/reply");
        let body = serde_json::json!({ "answer": answer }).to_string().into_bytes();
        self.write_form("POST", &path, Some(&body), session, directory)
    }

    pub fn cancel_form_in(&self, session: &str, form: &str, directory: Option<&str>) -> Result<(), WireError> {
        let path = format!("/api/session/{session}/form/{form}");
        self.write_form("DELETE", &path, None, session, directory)
    }

    fn write_form(&self, method: &'static str, path: &str, body: Option<&[u8]>, session: &str, directory: Option<&str>) -> Result<(), WireError> {
        let encoded_dir = (session == "global")
            .then(|| directory.filter(|d| !d.is_empty()).map(crate::client::encode_component))
            .flatten();
        let header_buf;
        let headers: &[(&str, &str)] = match encoded_dir.as_deref() {
            Some(dir) => {
                header_buf = [("x-opencode-directory", dir)];
                &header_buf
            }
            None => &[],
        };
        let answer = self.exchange(method, path, body, Some(Duration::from_secs(15)), headers)?;
        answer.json(method, path).map(|_| ())
    }

    pub fn pending_global_forms(&self, directory: Option<&str>) -> Result<Vec<Pending>, WireError> {
        let path = format!("/api/form{}", crate::integration::location_query(directory));
        let v = self.get(&path)?;
        let fallback_dir = v["location"]["directory"]
            .as_str()
            .filter(|d| !d.is_empty())
            .or_else(|| directory.filter(|d| !d.is_empty()));
        Ok(v["data"]
            .as_array()
            .or_else(|| v.as_array())
            .into_iter()
            .flatten()
            .filter_map(|item| {
                let mut parsed = model::parse_form(item)?;
                if parsed.session() != "global" {
                    return None;
                }
                if let Pending::Form { directory: dir, .. } = &mut parsed
                    && dir.is_none()
                    && let Some(d) = fallback_dir
                {
                    *dir = Some(d.to_owned());
                }
                Some(parsed)
            })
            .collect())
    }
}
