
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireError {
    pub method: &'static str,
    pub path: String,
    pub kind: WireKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WireKind {
    Unreachable(String),
    TimedOut,
    Dropped(String),
    Tls(String),
    Redirected { status: u16, location: Option<String> },
    NotOpenCode { status: u16, what: String },
    Status { status: u16, tag: Option<String>, message: Option<String> },
    Shape(String),
    TooLarge { limit: u64, length: Option<u64> },
    PartialOutput { head: std::sync::Arc<str>, at_least: u64 },
    Other(String),
}

pub const NOT_OPENCODE: &str = "not OpenCode's answer";

impl WireError {
    pub fn new(method: &'static str, path: &str, kind: WireKind) -> WireError {
        WireError { method, path: path.to_owned(), kind }
    }

    pub fn status(&self) -> Option<u16> {
        match self.kind {
            WireKind::Status { status, .. } => Some(status),
            _ => None,
        }
    }

    pub fn message(&self) -> Option<&str> {
        match &self.kind {
            WireKind::Status { message: Some(m), .. } if !m.trim().is_empty() => Some(m.trim()),
            _ => None,
        }
    }

    pub fn is_skill_load_error(&self) -> bool {
        matches!(&self.kind, WireKind::Status { tag: Some(t), .. } if t == "SkillLoadError")
    }

    pub fn failed_for_sure(&self) -> bool {
        matches!(self.kind, WireKind::Unreachable(_))
            || self.status().is_some_and(|s| (400..500).contains(&s))
            || self.is_skill_load_error()
    }

    pub fn transient(&self) -> bool {
        matches!(self.kind, WireKind::Unreachable(_) | WireKind::TimedOut | WireKind::Dropped(_))
            || matches!(&self.kind, WireKind::Status { status: 502..=504, tag, .. } if tag.as_deref() != Some("SkillLoadError"))
    }

    pub fn intercepted(&self) -> bool {
        matches!(self.kind, WireKind::Redirected { .. } | WireKind::NotOpenCode { .. })
    }
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.method.is_empty() {
            return write!(f, "{}", self.kind);
        }
        write!(f, "{} {}: {}", self.method, self.path, self.kind)
    }
}

impl From<&str> for WireError {
    fn from(what: &str) -> WireError {
        WireError { method: "", path: String::new(), kind: WireKind::Other(what.to_owned()) }
    }
}

impl From<String> for WireError {
    fn from(what: String) -> WireError {
        WireError { method: "", path: String::new(), kind: WireKind::Other(what) }
    }
}

impl fmt::Display for WireKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WireKind::Unreachable(e) => write!(f, "connection failed: {e}"),
            WireKind::TimedOut => write!(f, "timeout"),
            WireKind::TooLarge { limit, length } => write!(f, "body length {length:?} exceeds {limit} bytes"),
            WireKind::PartialOutput { at_least, .. } => write!(f, "partial tool output, at least {at_least} bytes"),
            WireKind::Dropped(e) => write!(f, "connection dropped: {e}"),
            WireKind::Tls(e) => write!(f, "tls: {e}"),
            WireKind::Redirected { status, location } => {
                let to = location.as_deref().map_or("another page", |l| l.split('?').next().unwrap_or(l));
                write!(f, "{NOT_OPENCODE}: a redirect ({status}) to {to}")
            }
            WireKind::NotOpenCode { status, what } => write!(f, "{NOT_OPENCODE}: {what}, status {status}"),
            WireKind::Status { status, message, .. } => match message {
                Some(m) => write!(f, "{m}: http status: {status}"),
                None => write!(f, "http status: {status}"),
            },
            WireKind::Shape(e) | WireKind::Other(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for WireError {}

impl WireError {
    pub fn parse(text: &str) -> Option<WireError> {
        let (call, rest) = text.split_once(": ")?;
        let (method, path) = call.split_once(' ')?;
        let method = ["GET", "POST", "PATCH", "PUT", "DELETE"].into_iter().find(|m| *m == method)?;
        let kind = if let Some(e) = rest.strip_prefix("connection failed: ") {
            WireKind::Unreachable(e.to_owned())
        } else if rest == "timeout" {
            WireKind::TimedOut
        } else if let Some(e) = rest.strip_prefix("connection dropped: ") {
            WireKind::Dropped(e.to_owned())
        } else if let Some(e) = rest.strip_prefix("tls: ") {
            WireKind::Tls(e.to_owned())
        } else if let Some(what) = rest.strip_prefix(NOT_OPENCODE).and_then(|r| r.strip_prefix(": ")) {
            match what.strip_prefix("a redirect (") {
                Some(r) => {
                    let (status, to) = r.split_once(") to ").unwrap_or((r, ""));
                    WireKind::Redirected { status: status.parse().unwrap_or(302), location: (!to.is_empty() && to != "another page").then(|| to.to_owned()) }
                }
                None => {
                    let (what, status) = what.rsplit_once(", status ").unwrap_or((what, "200"));
                    WireKind::NotOpenCode { status: status.parse().unwrap_or(200), what: what.to_owned() }
                }
            }
        } else if let Some((message, status)) = rest.rsplit_once("http status: ") {
            let message = message.trim_end_matches(": ").trim();
            WireKind::Status { status: status.trim().parse().ok()?, tag: None, message: (!message.is_empty()).then(|| message.to_owned()) }
        } else {
            WireKind::Other(rest.to_owned())
        };
        Some(WireError { method, path: path.to_owned(), kind })
    }
}

impl From<WireError> for String {
    fn from(e: WireError) -> String {
        e.to_string()
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn transport(e: ureq::Error) -> WireKind {
    use std::io::ErrorKind;
    match e {
        ureq::Error::Timeout(_) => WireKind::TimedOut,
        ureq::Error::BodyExceedsLimit(limit) => WireKind::TooLarge { limit, length: None },
        ureq::Error::HostNotFound => WireKind::Unreachable("host not found".into()),
        ureq::Error::ConnectionFailed => WireKind::Unreachable("no connection".into()),
        ureq::Error::Io(io) => match io.kind() {
            ErrorKind::ConnectionRefused | ErrorKind::AddrNotAvailable | ErrorKind::NetworkUnreachable | ErrorKind::HostUnreachable | ErrorKind::NetworkDown => {
                WireKind::Unreachable(io.to_string())
            }
            ErrorKind::TimedOut | ErrorKind::WouldBlock => WireKind::TimedOut,
            ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::UnexpectedEof | ErrorKind::BrokenPipe => WireKind::Dropped(io.to_string()),
            _ => WireKind::Other(io.to_string()),
        },
        ureq::Error::Tls(e) => WireKind::Tls(e.to_owned()),
        e if e.to_string().to_ascii_lowercase().contains("certificate") => WireKind::Tls(e.to_string()),
        e => WireKind::Other(e.to_string()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read_failure(e: std::io::Error) -> WireKind {
    use std::io::ErrorKind;
    match e.kind() {
        ErrorKind::TimedOut | ErrorKind::WouldBlock => WireKind::TimedOut,
        ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::UnexpectedEof | ErrorKind::BrokenPipe => WireKind::Dropped(e.to_string()),
        _ => {
            let text = e.to_string();
            match e.into_inner().and_then(|b| b.downcast::<ureq::Error>().ok()) {
                Some(u) => transport(*u),
                None => WireKind::Dropped(text),
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn transport(e: ureq::Error) -> WireKind {
    match e {
        ureq::Error::Timeout(_) => WireKind::TimedOut,
        ureq::Error::BodyExceedsLimit(limit) => WireKind::TooLarge { limit, length: None },
        ureq::Error::StatusCode(status) => WireKind::Status { status, tag: None, message: None },
        ureq::Error::Io(e) if e.contains("connection failed") => WireKind::Unreachable(e),
        ureq::Error::Io(e) => WireKind::Other(e),
    }
}

pub(crate) fn explanation(content_type: &str, body: &[u8]) -> (Option<String>, Option<String>) {
    let text = String::from_utf8_lossy(&body[..body.len().min(64 << 10)]);
    if is_json(content_type) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return (None, None) };
        let tag = v["_tag"].as_str().or_else(|| v["name"].as_str()).or_else(|| v["error"]["code"].as_str()).map(str::to_owned);
        let mut message = [&v["message"], &v["error"]["message"], &v["data"]["message"], &v["error"]]
            .into_iter()
            .find_map(|m| m.as_str().map(str::trim).filter(|m| !m.is_empty()))
            .map(|m| m.lines().next().unwrap_or(m).to_owned());
        if tag.as_deref() == Some("SkillLoadError")
            && let Some(skill) = v["skill"].as_str().map(str::trim).filter(|s| !s.is_empty())
        {
            message = Some(match message {
                Some(m) if m.contains(skill) => m,
                Some(m) => format!("Skill \"{skill}\": {m}"),
                None => format!("Failed to load skill \"{skill}\""),
            });
        }
        return (tag, message);
    }
    let plain = content_type.split(';').next().is_some_and(|t| t.trim().eq_ignore_ascii_case("text/plain"));
    let line = text.trim();
    (None, (plain && !line.is_empty() && line.len() <= 300 && !line.contains('\n')).then(|| line.to_owned()))
}

pub(crate) fn is_json(content_type: &str) -> bool {
    let t = content_type.split(';').next().unwrap_or("").trim();
    t.eq_ignore_ascii_case("application/json") || t.to_ascii_lowercase().ends_with("+json")
}