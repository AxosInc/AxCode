
use serde_json::Value;

use super::read::send_eval_cdp;
use crate::App;

const MAX_ASKS: u8 = 6;

pub(super) struct SameDocProbe {
    context_id: i64,
    req: Option<u64>,
    asks: u8,
    done: bool,
    pub confirmed: bool,
}

impl SameDocProbe {
    pub fn start(context_id: Option<i64>, extensions_active: bool) -> Option<SameDocProbe> {
        let context_id = context_id.filter(|_| extensions_active)?;
        Some(SameDocProbe { context_id, req: None, asks: 0, done: false, confirmed: false })
    }

    pub fn step(&mut self, app: &mut App, host_id: u64, url: &str, from_url: &str) {
        if self.done {
            return;
        }
        if let Some(req) = self.req {
            let Some(resp) = app.workspace_panes.browser.host.take_cdp_response(req) else { return };
            self.req = None;
            match resp.ok().and_then(|v| v.pointer("/result/value").and_then(Value::as_str).map(str::to_owned)) {
                Some(href) if href == url => {
                    self.confirmed = true;
                    self.done = true;
                    return;
                }
                Some(_) => {}
                None => {
                    self.done = true;
                    return;
                }
            }
        }
        if url == from_url {
            return;
        }
        if self.asks >= MAX_ASKS {
            self.done = true;
            return;
        }
        self.asks += 1;
        self.req = send_eval_cdp(app, host_id, "location.href", false, Some(self.context_id), None).ok();
        self.done = self.req.is_none();
    }
}