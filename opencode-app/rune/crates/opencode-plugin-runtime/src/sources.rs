
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use opencode_plugin_spec::{Compat, ContractVersion, Manifest};
use sha2::{Digest, Sha256};

use crate::catalogs::Catalogs;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    Dev,
    Override,
    Bundled,
    User,
}

impl Tier {
    pub fn needs_trust(self) -> bool {
        matches!(self, Self::Override | Self::User)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dev => "Dev",
            Self::Override => "Override",
            Self::Bundled => "Built-in",
            Self::User => "Installed",
        }
    }
}

pub type BuiltinEntry<'a> = (&'a str, &'a [(&'a str, &'a str)], &'static [u8]);

#[derive(Clone, Debug)]
pub enum Origin {
    Dir { dir: PathBuf, files: Arc<[(String, String)]> },
    Embedded(&'static [(&'static str, &'static str)], &'static [u8]),
}

pub struct Found {
    pub manifest: Manifest,
    pub origin: Origin,
    pub tier: Tier,
    pub error: Option<String>,
    pub hash: Option<String>,
}

pub fn parse(src: &str) -> Result<Manifest, String> {
    let m: Manifest = toml_edit::de::from_str(src).map_err(|e| e.message().to_owned())?;
    let id_ok = !m.id.is_empty()
        && m.id.len() <= 64
        && m.id.starts_with(|c: char| c.is_ascii_lowercase())
        && m.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !id_ok {
        return Err(format!(
            "`id` must be lowercase letters, digits and hyphens, starting with a letter (got {:?})",
            m.id
        ));
    }
    let version = ContractVersion::parse(&m.contract)
        .ok_or_else(|| format!("`contract` must be MAJOR.MINOR (got {:?})", m.contract))?;
    if ContractVersion::HOST.runs(version) == Compat::Unsupported {
        return Err(format!(
            "targets contract {version}; this app implements {}",
            ContractVersion::HOST
        ));
    }
    for path in std::iter::once(&m.entry).chain(&m.app) {
        if path.contains("..") || path.starts_with(['/', '\\']) {
            return Err(format!("{path:?} must be a path inside the plugin folder"));
        }
    }
    Ok(m)
}

pub fn read_embedded(
    files: &'static [(&'static str, &'static str)],
    catalogs: &'static [u8],
) -> Option<Found> {
    let toml = files.iter().find(|(p, _)| *p == "plugin.toml")?.1;
    Some(match parse(toml) {
        Ok(manifest) => Found {
            manifest,
            origin: Origin::Embedded(files, catalogs),
            tier: Tier::Bundled,
            error: None,
            hash: None,
        },
        Err(e) => Found {
            manifest: placeholder("embedded"),
            origin: Origin::Embedded(files, catalogs),
            tier: Tier::Bundled,
            error: Some(format!("plugin.toml: {e}")),
            hash: None,
        },
    })
}

pub fn scan(tier: Tier, dir: &Path) -> Vec<Found> {
    if tier == Tier::Dev && dir.join("plugin.toml").is_file() {
        return read(tier, dir).into_iter().collect();
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.join("plugin.toml").is_file())
        .collect();
    dirs.sort();
    dirs.iter().filter_map(|d| read(tier, d)).collect()
}

pub fn read(tier: Tier, dir: &Path) -> Option<Found> {
    let files = read_files(dir);
    let src = files
        .iter()
        .find(|(p, _)| p == "plugin.toml")
        .map(|(_, t)| t.clone())?;
    let folder = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let origin = Origin::Dir {
        dir: dir.to_owned(),
        files: files.into(),
    };
    Some(match parse(&src) {
        Ok(manifest) => Found {
            manifest,
            origin,
            tier,
            error: None,
            hash: None,
        },
        Err(e) => Found {
            manifest: placeholder(&folder),
            origin,
            tier,
            error: Some(format!("plugin.toml: {e}")),
            hash: None,
        },
    })
}

pub fn builtin_message(
    builtins: &[BuiltinEntry<'_>],
    plugin_id: &str,
    lang: &str,
    key: &str,
) -> Option<&'static str> {
    let (_, _, bytes) = builtins.iter().find(|(id, _, _)| *id == plugin_id)?;
    let table = Catalogs::Table(bytes);
    match table.get(lang, key).or_else(|| table.get("en", key))? {
        std::borrow::Cow::Borrowed(s) => Some(s),
        std::borrow::Cow::Owned(_) => None,
    }
}

fn placeholder(id: &str) -> Manifest {
    let toml = format!(
        "id = {id:?}\nname = {id:?}\nversion = \"0.0.0\"\ncontract = \"{}\"\n",
        ContractVersion::HOST
    );
    toml_edit::de::from_str(&toml).unwrap_or_else(|_| unreachable_manifest())
}

#[allow(clippy::panic)]
fn unreachable_manifest() -> Manifest {
    panic!("a fixed manifest always parses")
}

impl Origin {
    pub fn scripts(
        &self,
        files: &[(String, String)],
        folder: &str,
        entry: &str,
    ) -> rune_psychoscript::Sources {
        script_sources(files, folder, entry)
    }

    pub fn files(&self) -> Vec<(String, String)> {
        match self {
            Origin::Embedded(files, _) => files
                .iter()
                .map(|(p, s)| ((*p).to_owned(), (*s).to_owned()))
                .collect(),
            Origin::Dir { files, .. } => files.to_vec(),
        }
    }

    pub fn dir(&self) -> Option<&Path> {
        match self {
            Origin::Dir { dir, .. } => Some(dir),
            Origin::Embedded(..) => None,
        }
    }

    pub fn catalogs(&self, files: &[(String, String)]) -> Catalogs {
        match self {
            Origin::Embedded(_, table) => Catalogs::Table(table),
            Origin::Dir { .. } => Catalogs::folder(files),
        }
    }

    pub fn describe(&self) -> String {
        self.dir()
            .map_or_else(|| "Built into the app".to_owned(), |d| d.display().to_string())
    }
}

pub fn read_files(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
    for path in std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
    {
        if path.is_dir() {
            walk(root, &path, out);
            continue;
        }
        if let Some(rel) = relative(root, &path)
            && kept(&rel)
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            out.push((rel, text));
        }
    }
}

pub fn relative(root: &Path, path: &Path) -> Option<String> {
    let rel: Vec<String> = path
        .strip_prefix(root)
        .ok()?
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    Some(rel.join("/"))
}

pub fn kept(rel: &str) -> bool {
    let mut parts: Vec<&str> = rel.split('/').collect();
    let Some(name) = parts.pop() else {
        return false;
    };
    if parts.iter().any(|d| d.starts_with('.')) {
        return false;
    }
    let under = |dir: &str, ext: &str| parts.last() == Some(&dir) && name.ends_with(ext);
    name.ends_with(".js")
        || name == "plugin.toml"
        || name.ends_with(".json")
        || under("icons", ".svg")
}

pub fn intern_icons(plugin: &str, files: &[(String, String)]) -> Vec<(String, String)> {
    let entries: Vec<(&str, &str)> = files
        .iter()
        .filter_map(|(path, svg)| {
            let name = path.strip_prefix("icons/")?.strip_suffix(".svg")?;
            (!name.is_empty() && !name.contains('/')).then_some((name, svg.as_str()))
        })
        .collect();
    crate::icons::replace_plugin(plugin, &entries)
}

pub fn script_sources(
    files: &[(String, String)],
    folder: &str,
    entry: &str,
) -> rune_psychoscript::Sources {
    let entry = if entry.is_empty() {
        rune_psychoscript::ENTRY
    } else {
        entry
    };
    files
        .iter()
        .filter(|(p, _)| p.ends_with(".js") || p.ends_with(".json"))
        .fold(rune_psychoscript::Sources::new(), |s, (p, text)| {
            s.with(p, text.as_str())
        })
        .folder(folder)
        .entry(entry)
}

pub fn content_hash(files: &[(String, String)]) -> String {
    let mut h = Sha256::new();
    for (path, text) in files {
        h.update(path.as_bytes());
        h.update([0]);
        h.update(text.as_bytes());
        h.update([0]);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}