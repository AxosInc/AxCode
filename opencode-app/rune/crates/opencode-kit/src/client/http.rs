
use std::{io::Read, time::Duration};

use rune::time::Instant;
use serde_json::Value;

use super::Server;
use crate::wire_error::{WireError, WireKind, explanation, is_json, transport};

pub(crate) struct Answer {
    pub status: u16,
    pub content_type: String,
    pub location: Option<String>,
    pub body: Vec<u8>,
    pub first_byte: Instant,
}

pub(crate) const MESSAGE_INLINE_LIMIT: u64 = 32 << 20;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) const SINGLE_MESSAGE_INLINE_LIMIT: u64 = 256 << 20;
#[cfg(target_arch = "wasm32")]
pub(crate) const SINGLE_MESSAGE_INLINE_LIMIT: u64 = 64 << 20;

fn is_message_route(path: &str) -> bool {
    let route = path.split('?').next().unwrap_or(path);
    route.starts_with("/api/session/") && route.split('/').nth(4) == Some("message")
}

fn inline_limit(path: &str) -> u64 {
    let route = path.split('?').next().unwrap_or(path);
    if route.starts_with("/api/fs/read/") { 16 << 20 }
    else if is_message_route(path) { MESSAGE_INLINE_LIMIT }
    else { 64 << 20 }
}

const IDLE_REUSE: Duration = Duration::from_secs(4);

pub(crate) fn loopback(base: &str) -> bool {
    let authority = base.trim().split("://").nth(1).unwrap_or("").split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = if let Some(rest) = authority.strip_prefix('[') {
        rest.split_once(']').map_or(authority, |(h, _)| h)
    } else {
        authority.rsplit_once(':').map_or(authority, |(h, p)| if p.parse::<u16>().is_ok() { h } else { authority })
    };
    host.eq_ignore_ascii_case("localhost") || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

pub(crate) fn agent_for(base: &str) -> ureq::Agent {
    let config = net_trust::agent_config_for(base).http_status_as_error(false).max_redirects(0).max_idle_age(IDLE_REUSE);
    let config = if loopback(base) { config.proxy(None) } else { config };
    config.build().into()
}

impl Server {
    pub(crate) fn agent(&self) -> &ureq::Agent {
        self.agent.get_or_init(|| agent_for(&self.base))
    }

    pub(crate) fn exchange(&self, method: &'static str, path: &str, body: Option<&[u8]>, timeout: Option<Duration>, headers: &[(&str, &str)]) -> Result<Answer, WireError> {
        self.exchange_with_limit(method, path, body, timeout, headers, inline_limit(path))
    }

    pub(crate) fn exchange_with_limit(&self, method: &'static str, path: &str, body: Option<&[u8]>, timeout: Option<Duration>, headers: &[(&str, &str)], limit: u64) -> Result<Answer, WireError> {
        let url = format!("{}{path}", self.base);
        let fail = |kind| WireError::new(method, path, kind);
        let a = self.agent();
        let sent = match (method, body) {
            ("GET", _) => self.dress(a.get(url), headers, timeout).call(),
            ("HEAD", _) => self.dress(a.head(url), headers, timeout).call(),
            ("DELETE", None) => self.dress(a.delete(url), headers, timeout).call(),
            ("DELETE", Some(b)) => self.dress(a.delete(url).force_send_body(), headers, timeout).header("Content-Type", "application/json").send(b),
            ("PATCH", b) => self.dress(a.patch(url), headers, timeout).header("Content-Type", "application/json").send(b.unwrap_or(&b"{}"[..])),
            ("PUT", b) => self.dress(a.put(url), headers, timeout).header("Content-Type", "application/json").send(b.unwrap_or(&b"{}"[..])),
            (_, b) => self.dress(a.post(url), headers, timeout).header("Content-Type", "application/json").send(b.unwrap_or(&b"{}"[..])),
        };
        let mut resp = sent.map_err(|e| fail(transport(e)))?;
        let first_byte = Instant::now();
        let header = |name: &str| resp.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned);
        let (status, content_type, location) = (resp.status().as_u16(), header("content-type").unwrap_or_default(), header("location"));
        let length = header("content-length").and_then(|s| s.parse::<u64>().ok());
        let body = if method == "HEAD" {
            Vec::new()
        } else if status >= 300 {
            let mut bytes = Vec::new();
            resp.body_mut().as_reader().take(64 << 10).read_to_end(&mut bytes).ok();
            bytes
        } else if is_message_route(path) && is_json(&content_type) {
            let declared_large = length.is_some_and(|n| n > limit);
            let probe_budget = (2 << 20) + (64 << 10);
            let probe = match length {
                Some(n) if n <= limit && n <= probe_budget && header("content-encoding").is_none() => limit,
                Some(n) if n > limit => 8 << 10,
                _ => probe_budget,
            };
            let mut reader = resp.body_mut().as_reader();
            let mut bytes = Vec::new();
            #[cfg(not(target_arch="wasm32"))]
            let read = |e| fail(crate::wire_error::read_failure(e));
            #[cfg(target_arch="wasm32")]
            let read = |e:std::io::Error| fail(WireKind::Dropped(e.to_string()));
            (&mut reader).take(probe).read_to_end(&mut bytes).map_err(read)?;
            if bytes.len() as u64 == probe && let Some(kind) = super::output_head::partial(&bytes)
                && (declared_large || matches!(kind, WireKind::PartialOutput {at_least, ..} if at_least > 2 << 20)) {
                return Err(fail(kind));
            }
            if declared_large {return Err(fail(WireKind::TooLarge {limit,length}));}
            if bytes.len() as u64 == probe {
                reader.take(limit+1-probe).read_to_end(&mut bytes).map_err(read)?;
                if bytes.len() as u64 > limit {return Err(fail(super::output_head::partial(&bytes).unwrap_or(WireKind::TooLarge{limit,length:None})));}
            }
            bytes
        } else {
            if length.is_some_and(|n| n > limit) {
                return Err(fail(WireKind::TooLarge { limit, length }));
            }
            resp.body_mut().with_config().limit(limit).read_to_vec().map_err(|e| fail(transport(e)))?
        };
        Ok(Answer { status, content_type, location, body, first_byte })
    }

    pub fn read_message_page(
        &self,
        path: &str,
        explicit_open: bool,
        single_message: bool,
    ) -> Result<(Value, crate::client::ReadTiming), WireError> {
        let caps;
        let headers: &[(&str, &str)] = if self.media_refs || explicit_open {
            caps = [("X-OpenCode-Capabilities", crate::client::MEDIA_CAPABILITY)];
            &caps
        } else {
            &[]
        };
        let limit = if single_message { SINGLE_MESSAGE_INLINE_LIMIT } else { MESSAGE_INLINE_LIMIT };
        let timeout = if single_message { Duration::from_secs(60) } else { Duration::from_secs(30) };
        let answer = self.exchange_with_limit("GET", path, None, Some(timeout), headers, limit)?;
        let first_byte = answer.first_byte;
        let (value, bytes, parsing) = answer.json("GET", path)?;
        Ok((value, crate::client::ReadTiming { first_byte, bytes, parsing }))
    }

    pub fn patch_json(&self, path: &str, body: &Value) -> Result<(), WireError> {
        let bytes = serde_json::to_vec(body).unwrap_or_default();
        self.exchange("PATCH", path, Some(&bytes), Some(Duration::from_secs(20)), &[])?.json("PATCH", path).map(|_| ())
    }

    pub fn get_within(&self, path: &str, timeout: Duration) -> Result<Value, WireError> {
        self.get_json(path, None, timeout).map(|(v, _)| v)
    }

    pub fn read_within(&self, path: &str, timeout: Duration) -> Result<Value, WireError> {
        self.get_json(path, self.media_refs.then_some(crate::client::MEDIA_CAPABILITY), timeout).map(|(v, _)| v)
    }

    pub fn read_media_refs(&self, path: &str) -> Result<Value, WireError> {
        self.read_media_refs_within(path, Duration::from_secs(15))
    }

    pub fn read_media_refs_within(&self, path: &str, timeout: Duration) -> Result<Value, WireError> {
        self.get_json(path, Some(crate::client::MEDIA_CAPABILITY), timeout).map(|(v, _)| v)
    }

    pub(crate) fn read_inline_page(&self, path: &str, single_message: bool) -> Result<Value, WireError> {
        let limit = if single_message { SINGLE_MESSAGE_INLINE_LIMIT } else { MESSAGE_INLINE_LIMIT };
        self.exchange_with_limit("GET", path, None, Some(Duration::from_secs(60)), &[], limit)?
            .json("GET", path)
            .map(|(v, _, _)| v)
    }

    pub fn get_bytes_with_limit(&self, path: &str, limit: u64) -> Result<Vec<u8>, WireError> {
        self.exchange_with_limit("GET", path, None, Some(Duration::from_secs(60)), &[], limit)?.bytes("GET", path)
    }

    pub(crate) fn dress<B>(&self, mut req: ureq::RequestBuilder<B>, headers: &[(&str, &str)], timeout: Option<Duration>) -> ureq::RequestBuilder<B> {
        if let Some(a) = &self.auth {
            req = req.header("Authorization", a);
        }
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        req.config().timeout_global(timeout).build()
    }
}

impl Answer {
    fn refusal(&self, method: &'static str, path: &str) -> Option<WireError> {
        let kind = match self.status {
            200..=299 => return None,
            300..=399 => WireKind::Redirected { status: self.status, location: self.location.clone() },
            400.. => {
                let (tag, message) = explanation(&self.content_type, &self.body);
                WireKind::Status { status: self.status, tag, message }
            }
            _ => WireKind::NotOpenCode { status: self.status, what: "an informational answer".into() },
        };
        Some(WireError::new(method, path, kind))
    }

    pub fn json(self, method: &'static str, path: &str) -> Result<(Value, usize, Instant), WireError> {
        if let Some(e) = self.refusal(method, path) {
            return Err(e);
        }
        let parsing = Instant::now();
        let json = is_json(&self.content_type);
        if self.body.is_empty() && (self.status == 204 || json) {
            return Ok((Value::Null, 0, parsing));
        }
        if !json {
            return Err(WireError::new(method, path, WireKind::NotOpenCode { status: self.status, what: kind_of(&self.content_type, self.body.is_empty()) }));
        }
        let value = serde_json::from_slice(&self.body)
            .map_err(|_| WireError::new(method, path, WireKind::NotOpenCode { status: self.status, what: "JSON that doesn't parse".into() }))?;
        Ok((value, self.body.len(), parsing))
    }

    pub fn bytes(self, method: &'static str, path: &str) -> Result<Vec<u8>, WireError> {
        if let Some(e) = self.refusal(method, path) {
            return Err(e);
        }
        let t = self.content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
        if t.is_empty() || t == "text/html" {
            return Err(WireError::new(method, path, WireKind::NotOpenCode { status: self.status, what: kind_of(&self.content_type, self.body.is_empty()) }));
        }
        Ok(self.body)
    }
}

pub(crate) fn kind_of(content_type: &str, empty: bool) -> String {
    match content_type.split(';').next().map(str::trim).unwrap_or("") {
        "" if empty => "an empty answer".to_owned(),
        "" => "an answer with no content type".to_owned(),
        t if t.eq_ignore_ascii_case("text/html") => "a web page (text/html)".to_owned(),
        t => format!("an answer of type {t}"),
    }
}