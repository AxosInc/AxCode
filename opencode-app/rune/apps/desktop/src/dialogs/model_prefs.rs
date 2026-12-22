
pub use session_view::pickers::ModelPrefs;

pub fn load() -> ModelPrefs {
    let v = crate::storage::json("opencode.global.dat", "model").unwrap_or_default();
    ModelPrefs::from_json(&v, crate::attended().then_some(write as fn(String)))
}

fn write(body: String) {
    crate::storage::set("opencode.global.dat", "model", body);
}