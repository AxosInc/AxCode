
use std::path::Path;

use super::registry;
use super::scheme::same_path;

pub const RECEIPT: &str = "install.json";
const APP: &str = "opencode";
const ARTIFACT: &str = "desktop-rune";
const CHANNEL: &str = "latest";

pub fn write_receipt(root: &Path) -> Result<(), String> {
    let receipt = serde_json::json!({ "app": APP, "artifact": ARTIFACT, "channel": CHANNEL, "method": "direct", "root": root.to_string_lossy() });
    let path = root.join(RECEIPT);
    let partial = root.join(format!("{RECEIPT}.partial"));
    std::fs::write(&partial, receipt.to_string()).and_then(|()| std::fs::rename(&partial, &path)).map_err(|e| {
        std::fs::remove_file(&partial).ok();
        format!("couldn't write {}: {e}", path.display())
    })
}

pub fn has_receipt(root: &Path) -> bool {
    let Ok(bytes) = std::fs::read(root.join(RECEIPT)) else { return false };
    let Ok(receipt) = serde_json::from_slice::<serde_json::Value>(&bytes) else { return false };
    let field = |name: &str| receipt.get(name).and_then(serde_json::Value::as_str);
    field("app") == Some(APP)
        && field("artifact") == Some(ARTIFACT)
        && field("channel") == Some(CHANNEL)
        && field("method") == Some("direct")
        && field("root").is_some_and(|r| same_path(Path::new(r), root))
}

pub fn installed_by_setup(root: &Path) -> bool {
    registry::entry_at(root)
}