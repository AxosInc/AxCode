
use std::path::Path;

pub fn write(dir: &Path) -> Result<Vec<String>, String> {
    let mut wrote = Vec::new();
    for (rel, content) in opencode_plugin_spec::AUTHOR_FILES {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&path, content).map_err(|e| format!("{}: {e}", path.display()))?;
        wrote.push(path.display().to_string());
    }
    Ok(wrote)
}

pub fn from_args() -> bool {
    let Some(dir) = crate::arg("--write-plugin-types") else { return false };
    match write(Path::new(&dir)) {
        Ok(paths) => {
            for p in paths {
                println!("wrote {p}");
            }
            println!("contract {}", opencode_plugin_spec::CONTRACT);
        }
        Err(e) => eprintln!("--write-plugin-types: {e}"),
    }
    true
}