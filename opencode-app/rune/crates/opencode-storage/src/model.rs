
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowFrame {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
    pub full_screen: bool,
    pub display: Option<[i32; 4]>,
}

impl WindowFrame {
    pub fn to_json(&self) -> Value {
        let mut v = json!({ "width": self.width, "height": self.height, "isMaximized": self.maximized, "isFullScreen": self.full_screen });
        if let Some(x) = self.x {
            v["x"] = json!(x);
        }
        if let Some(y) = self.y {
            v["y"] = json!(y);
        }
        if let Some([x, y, width, height]) = self.display {
            v["displayBounds"] = json!({ "x": x, "y": y, "width": width, "height": height });
        }
        v
    }

    pub fn from_json(v: &Value) -> Option<WindowFrame> {
        let int = |v: &Value| v.as_i64().and_then(|n| i32::try_from(n).ok());
        let d = &v["displayBounds"];
        let display = d.as_object().map(|_| [int(&d["x"]).unwrap_or(0), int(&d["y"]).unwrap_or(0), int(&d["width"]).unwrap_or(0), int(&d["height"]).unwrap_or(0)]);
        Some(WindowFrame {
            x: int(&v["x"]),
            y: int(&v["y"]),
            width: u32::try_from(v["width"].as_i64()?).ok()?,
            height: u32::try_from(v["height"].as_i64()?).ok()?,
            maximized: v["isMaximized"].as_bool().unwrap_or(false),
            full_screen: v["isFullScreen"].as_bool().unwrap_or(false),
            display,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OutboxAttachment {
    pub name: String,
    pub mime: String,
    pub blob: Option<String>,
    pub media: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OutboxRow {
    pub server: String,
    pub id: String,
    pub seq: i64,
    pub session: String,
    pub state: String,
    pub operation_json: String,
    pub draft_json: String,
    pub prompt_json: Option<String>,
    pub attachments: Vec<OutboxAttachment>,
    pub paths_json: String,
    pub inbox: bool,
    pub why: String,
    pub after_check: Option<String>,
    pub restored: bool,
    pub durable: bool,
    pub legacy_json: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlushReason {
    Hide,
    Close,
    Quit,
    SessionEnd,
    UpdateRestart,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FlushReport {
    pub clean: bool,
    pub rows: usize,
    pub micros: u64,
    pub checkpointed: bool,
    pub timed_out: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImportGroup {
    App,
    Plugins,
    Outbox,
    Terminal,
    Updater,
    Browser,
}

impl ImportGroup {
    pub const ALL: [ImportGroup; 6] = [ImportGroup::App, ImportGroup::Plugins, ImportGroup::Outbox, ImportGroup::Terminal, ImportGroup::Updater, ImportGroup::Browser];
}