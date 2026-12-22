
use std::time::Duration;

use serde_json::{Value, json};

use super::Server;
use crate::integration::location_query;
use crate::model::{PluginInfo, SkillInfo, parse_plugins, parse_skills};
use crate::wire_error::{WireError, WireKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginEndpoint<T> {
    Supported(T),
    Unsupported,
}

impl<T> PluginEndpoint<T> {
    pub fn is_supported(&self) -> bool {
        matches!(self, Self::Supported(_))
    }

    pub fn into_option(self) -> Option<T> {
        match self {
            Self::Supported(value) => Some(value),
            Self::Unsupported => None,
        }
    }
}

pub fn is_plugin_endpoint_unsupported(err: &WireError) -> bool {
    match &err.kind {
        WireKind::Status { status: 404, tag, .. } => {
            !matches!(tag.as_deref(), Some("PluginNotFoundError" | "LocationNotFoundError"))
        }
        WireKind::Status { status: 405 | 501, .. } => true,
        _ => false,
    }
}

impl Server {
    pub fn list_plugins(&self, dir: Option<&str>) -> Result<PluginEndpoint<Vec<PluginInfo>>, WireError> {
        let path = format!("/api/plugin{}", location_query(dir));
        match self.get(&path) {
            Ok(v) => Ok(PluginEndpoint::Supported(parse_plugins(&v))),
            Err(e) if is_plugin_endpoint_unsupported(&e) => Ok(PluginEndpoint::Unsupported),
            Err(e) => Err(e),
        }
    }

    pub fn check_plugin_updates(&self, target: Option<&str>) -> Result<PluginEndpoint<Vec<PluginInfo>>, WireError> {
        let body = match target {
            Some(t) => json!({ "target": t }),
            None => json!({}),
        };
        match self.write_within("POST", "/api/plugin/check", Some(body), Duration::from_secs(60)) {
            Ok(v) => Ok(PluginEndpoint::Supported(parse_plugins(&v))),
            Err(e) if is_plugin_endpoint_unsupported(&e) => Ok(PluginEndpoint::Unsupported),
            Err(e) => Err(e),
        }
    }

    pub fn update_plugins(&self, targets: &[String]) -> Result<PluginEndpoint<()>, WireError> {
        let body = json!({ "targets": targets });
        match self.write_within("POST", "/api/plugin/update", Some(body), Duration::from_secs(120)) {
            Ok(_) => Ok(PluginEndpoint::Supported(())),
            Err(e) if is_plugin_endpoint_unsupported(&e) => Ok(PluginEndpoint::Unsupported),
            Err(e) => Err(e),
        }
    }

    pub fn list_skills(&self, dir: Option<&str>) -> Result<PluginEndpoint<Vec<SkillInfo>>, WireError> {
        let path = format!("/api/skill{}", location_query(dir));
        match self.get_ready(&path) {
            Ok(v) => Ok(PluginEndpoint::Supported(parse_skills(&v))),
            Err(e) if is_plugin_endpoint_unsupported(&e) => Ok(PluginEndpoint::Unsupported),
            Err(e) => Err(e),
        }
    }

    pub fn config_entries(&self, dir: Option<&str>) -> Result<PluginEndpoint<Vec<Value>>, WireError> {
        let path = format!("/api/config{}", location_query(dir));
        match self.get(&path) {
            Ok(v) => {
                let entries = v["data"]
                    .as_array()
                    .or_else(|| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                Ok(PluginEndpoint::Supported(entries))
            }
            Err(e) if is_plugin_endpoint_unsupported(&e) => Ok(PluginEndpoint::Unsupported),
            Err(e) => Err(e),
        }
    }

    pub fn flags(&self, directory: Option<&str>) -> super::FlagsOutcome {
        let path = format!("/api/experimental/flag{}", location_query(directory));
        match self.get(&path) {
            Ok(v) => {
                let canonical = v
                    .get("location")
                    .and_then(|l| l.get("directory"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                let Some(obj) = v.get("data").and_then(Value::as_object) else {
                    return super::FlagsOutcome::Failed;
                };
                let flags = obj
                    .iter()
                    .filter_map(|(k, v)| v.as_bool().map(|b| (k.clone(), b)))
                    .collect();
                super::FlagsOutcome::Loaded { canonical, flags }
            }
            Err(err) => match err.kind {
                crate::wire_error::WireKind::Status { status: 404, ref tag, .. }
                    if tag.as_deref() != Some("LocationNotFoundError") =>
                {
                    super::FlagsOutcome::Unsupported
                }
                crate::wire_error::WireKind::Status { status: 405 | 501, .. }
                | crate::wire_error::WireKind::NotOpenCode { status: 404 | 405 | 501, .. } => {
                    super::FlagsOutcome::Unsupported
                }
                _ => super::FlagsOutcome::Failed,
            },
        }
    }
}