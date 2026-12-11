
use std::borrow::Cow;
use std::collections::HashSet;

use super::{Server, encode_component, list};
use crate::path::{SEPARATORS, absolute, encode_path};
use crate::prompt::{FileInput, Prompt};

impl Server {
    pub(crate) fn with_mentions<'a>(&self, directory: Option<&str>, session: &str, prompt: &'a Prompt) -> Cow<'a, Prompt> {
        let mentions = crate::quote::mentions(&prompt.comments);
        if mentions.is_empty() || prompt.command.is_some() {
            return Cow::Borrowed(prompt);
        }
        let Some(directory) = directory.map(str::to_owned).or_else(|| self.session_directory(session)) else {
            return Cow::Borrowed(prompt);
        };
        let existing = self.existing(&directory, &mentions);
        let mut used: HashSet<String> = prompt.files.iter().map(|f| f.uri.clone()).collect();
        let found: Vec<FileInput> = mentions
            .iter()
            .filter(|m| existing.contains(*m))
            .filter_map(|m| {
                let uri = format!("file://{}", encode_path(&absolute(&directory, m)));
                used.insert(uri.clone()).then(|| FileInput { uri, name: filename(m).to_owned(), mime: Some("text/plain".into()), ..Default::default() })
            })
            .collect();
        if found.is_empty() {
            return Cow::Borrowed(prompt);
        }
        let mut out = prompt.clone();
        let at = out.files.iter().position(|f| f.inline.is_some() || f.uri.starts_with("data:") || f.uri.starts_with("media:")).unwrap_or(out.files.len());
        out.files.splice(at..at, found);
        Cow::Owned(out)
    }

    fn existing(&self, directory: &str, mentions: &[String]) -> HashSet<String> {
        let unique: HashSet<&String> = mentions.iter().collect();
        #[cfg(target_arch = "wasm32")]
        return unique.into_iter().filter(|m| self.mention_exists(directory, m)).cloned().collect();
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::scope(|scope| {
            let checks: Vec<_> = unique.into_iter().map(|m| (m, scope.spawn(move || self.mention_exists(directory, m)))).collect();
            checks.into_iter().filter_map(|(m, check)| check.join().unwrap_or(false).then(|| m.clone())).collect()
        })
    }

    fn mention_exists(&self, directory: &str, mention: &str) -> bool {
        let target = mention.trim_end_matches(SEPARATORS);
        let mut url = format!("/api/fs/list?location%5Bdirectory%5D={}", encode_component(directory));
        if let Some((parent, _)) = target.rsplit_once(SEPARATORS) {
            url.push_str(&format!("&path={}", encode_component(&format!("{}/", parent.replace('\\', "/")))));
        }
        let name = filename(target);
        self.get(&url).is_ok_and(|v| list(&v).iter().any(|e| e["path"].as_str().is_some_and(|p| filename(p) == name)))
    }

    fn session_directory(&self, session: &str) -> Option<String> {
        let v = self.get(&format!("/api/session/{session}")).ok()?;
        v.get("data").unwrap_or(&v)["location"]["directory"].as_str().map(str::to_owned)
    }
}

fn filename(path: &str) -> &str {
    path.trim_end_matches(SEPARATORS).rsplit(SEPARATORS).next().unwrap_or_default()
}