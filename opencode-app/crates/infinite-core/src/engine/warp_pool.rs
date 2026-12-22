//! The service's builtin WARP pool, as the settings panel sees it
//! (`packages/protocol/src/groups/warp.ts`).
//!
//! The pool lives in the service process, which `service_env` starts with `OPENCODE_WARP_POOL=1`
//! when the mode is WARP on the builtin engine. The panel therefore reads the pool over the
//! service's own route rather than reaching into another process: one row per tunnel with both
//! exits, the agent each slot carries, and the pool's recent events.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

use super::net::sidecar_client;

/// A read is local: the service answers from memory.
const READ_TIMEOUT_SECS: u64 = 10;
/// A rotate queues a rebuild and answers with the pool as it stands; a whole-pool rebuild has
/// already started while the reply is written out.
const ROTATE_TIMEOUT_SECS: u64 = 30;

fn auth(pass: Option<&str>) -> Option<String> {
    pass.map(|p| format!("Basic {}", STANDARD.encode(format!("opencode:{p}"))))
}

/// `data` when the route wraps its body the way the other service routes do, the body otherwise.
fn unwrap_body(body: &Value) -> Value {
    body.get("data").cloned().unwrap_or_else(|| body.clone())
}

/// `GET /api/experimental/warp`: every tunnel in the pool, with the exit it is on and the agent
/// it carries, plus the pool's recent events.
pub async fn state(base: &str, pass: Option<&str>) -> Result<Value, String> {
    let client = sidecar_client(READ_TIMEOUT_SECS)?;
    let mut req = client.get(format!("{base}/api/experimental/warp"));
    if let Some(header) = auth(pass) {
        req = req.header("Authorization", header);
    }
    let res = req.send().await.map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(format!("the service answered {}", res.status().as_u16()));
    }
    let body: Value = res.json().await.map_err(|e| e.to_string())?;
    Ok(unwrap_body(&body))
}

/// `POST /api/experimental/warp/rotate`. `request` is the route's payload as the panel builds it:
/// `{ "all": true }`, `{ "slot": 2 }`, or `{ "key": "ses_…" }`.
pub async fn rotate(base: &str, pass: Option<&str>, request: Value) -> Result<Value, String> {
    let client = sidecar_client(ROTATE_TIMEOUT_SECS)?;
    let mut req = client.post(format!("{base}/api/experimental/warp/rotate")).json(&request);
    if let Some(header) = auth(pass) {
        req = req.header("Authorization", header);
    }
    let res = req.send().await.map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(format!("the service answered {}", res.status().as_u16()));
    }
    let body: Value = res.json().await.map_err(|e| e.to_string())?;
    Ok(unwrap_body(&body))
}

/// `POST /api/experimental/warp/configure`: applies the switch the connection dialog saved to the
/// running service, which otherwise keeps the one it started with.
pub async fn configure(base: &str, pass: Option<&str>, enabled: bool) -> Result<Value, String> {
    let client = sidecar_client(READ_TIMEOUT_SECS)?;
    let mut req = client
        .post(format!("{base}/api/experimental/warp/configure"))
        .json(&json!({ "enabled": enabled }));
    if let Some(header) = auth(pass) {
        req = req.header("Authorization", header);
    }
    let res = req.send().await.map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(format!("the service answered {}", res.status().as_u16()));
    }
    let body: Value = res.json().await.map_err(|e| e.to_string())?;
    Ok(unwrap_body(&body))
}
