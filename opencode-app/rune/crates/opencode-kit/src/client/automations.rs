
use super::{Server, encode_component};
use crate::model::{self, AutomationInfo};
use crate::wire_error::{WireError, WireKind};

#[derive(Clone, Debug, PartialEq)]
pub enum AutomationEndpoint<T> {
    Supported(T),
    Unsupported,
}

pub fn is_automation_endpoint_unsupported(err: &WireError) -> bool {
    matches!(err.kind, WireKind::Status { status: 404 | 405 | 501, .. })
}

impl Server {
    pub fn list_automations(&self) -> Result<AutomationEndpoint<Vec<AutomationInfo>>, WireError> {
        match self.get("/api/experimental/automation") {
            Ok(v) => Ok(AutomationEndpoint::Supported(model::parse_automations(&v))),
            Err(e) if is_automation_endpoint_unsupported(&e) => Ok(AutomationEndpoint::Unsupported),
            Err(e) => Err(e),
        }
    }

    pub fn pause_automation(&self, id: &str) -> Result<Option<AutomationInfo>, WireError> {
        let path = format!("/api/experimental/automation/{}/pause", encode_component(id));
        self.write("POST", &path, None).map(|v| model::parse_automation(&v))
    }

    pub fn resume_automation(&self, id: &str) -> Result<Option<AutomationInfo>, WireError> {
        let path = format!("/api/experimental/automation/{}/resume", encode_component(id));
        self.write("POST", &path, None).map(|v| model::parse_automation(&v))
    }

    pub fn delete_automation(&self, id: &str) -> Result<(), WireError> {
        let path = format!("/api/experimental/automation/{}", encode_component(id));
        self.write("DELETE", &path, None).map(|_| ())
    }

    pub fn has_slash_command(&self, directory: &str, name: &str) -> Result<bool, WireError> {
        let path = format!("/api/command?location%5Bdirectory%5D={}", encode_component(directory));
        let v = self.get(&path)?;
        let items = v.get("data").and_then(serde_json::Value::as_array).or_else(|| v.as_array());
        Ok(items.is_some_and(|arr| {
            arr.iter().any(|c| c.get("name").and_then(serde_json::Value::as_str) == Some(name))
        }))
    }
}