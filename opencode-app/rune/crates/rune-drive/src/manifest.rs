
use std::net::SocketAddr;
use std::path::PathBuf;

use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub ui: SocketAddr,
    pub size: (f32, f32),
    pub scale: f32,
    pub dark: bool,
}

impl Manifest {
    pub fn from_env() -> Option<Result<Manifest, String>> {
        let name = std::env::var_os("OPENCODE_DRIVE").and_then(|name| name.into_string().ok()).filter(|name| !name.is_empty())?;
        Some(resolve(&name))
    }
}

fn resolve(name: &str) -> Result<Manifest, String> {
    let valid = name.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && name.len() <= 64
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !valid {
        return Err(format!("Invalid Drive configuration: OPENCODE_DRIVE: expected a valid Drive instance name, got {name:?}"));
    }
    let set = |key: &str| std::env::var_os(key).filter(|value| !value.is_empty()).map(PathBuf::from);
    let directory = set("DRIVE_REGISTRY_DIR").unwrap_or_else(|| {
        set("XDG_STATE_HOME")
            .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local").join("state"))
            .join("opencode-drive")
            .join("instances")
    });
    let file = directory.join(format!("{name}.json"));
    let contents = std::fs::read_to_string(&file).map_err(|error| format!("Drive manifest {}: {error}", file.display()))?;
    decode(&contents).map_err(|message| format!("Invalid Drive manifest: {}: {message}", file.display()))
}

fn decode(contents: &str) -> Result<Manifest, String> {
    let raw: Value = serde_json::from_str(contents).map_err(|error| error.to_string())?;
    let ui = raw["endpoints"]["ui"].as_str().ok_or("endpoints.ui: expected a string")?;
    let ui = endpoint(ui).ok_or_else(|| format!("endpoints.ui: expected a loopback WebSocket endpoint with a port, got {ui:?}"))?;
    let positive = |value: &Value, key: &str| match value {
        Value::Null => Ok(None),
        value => value.as_f64().filter(|v| v.is_finite() && *v > 0.0).map(Some).ok_or_else(|| format!("{key}: expected a positive number")),
    };
    let cols = positive(&raw["viewport"]["cols"], "viewport.cols")?;
    let rows = positive(&raw["viewport"]["rows"], "viewport.rows")?;
    let scale = positive(&raw["display"]["scale"], "display.scale")?;
    let dark = match raw["display"]["theme"].as_str() {
        None | Some("dark") => true,
        Some("light") => false,
        Some(other) => return Err(format!("display.theme: expected dark or light, got {other:?}")),
    };
    Ok(Manifest {
        ui,
        size: (cols.unwrap_or(1280.0) as f32, rows.unwrap_or(800.0) as f32),
        scale: scale.unwrap_or(2.0) as f32,
        dark,
    })
}

fn endpoint(value: &str) -> Option<SocketAddr> {
    let port = value.strip_prefix("ws://127.0.0.1:")?.trim_end_matches('/');
    port.parse::<u16>().ok().map(|port| SocketAddr::from(([127, 0, 0, 1], port)))
}