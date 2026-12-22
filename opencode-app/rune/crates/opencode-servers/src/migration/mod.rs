
pub mod global;
pub mod window;

use opencode_kit::servers::key::{ServerKey, normalize_server_url};
use opencode_kit::servers::loopback_origin;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Context {
    pub sidecar: Vec<String>,
    pub aliases: Vec<(String, ServerKey)>,
    pub saved: Vec<String>,
    pub active: Option<String>,
}

impl Context {
    pub fn key(&self, url: &str) -> ServerKey {
        let norm = normalize_server_url(url).unwrap_or_else(|| url.to_owned());
        let same = |other: &str| {
            let other = normalize_server_url(other).unwrap_or_else(|| other.to_owned());
            other == norm || loopback_origin(&other).is_some_and(|o| Some(o) == loopback_origin(&norm))
        };
        if self.sidecar.iter().any(|s| same(s)) {
            return ServerKey::sidecar();
        }
        if let Some((_, key)) = self.aliases.iter().find(|(u, _)| same(u)) {
            return key.clone();
        }
        ServerKey::new(norm)
    }

    fn rank(&self, url: &str) -> (u8, usize) {
        let key = self.key(url);
        if key.is_sidecar() {
            return (0, 0);
        }
        match self.saved.iter().position(|s| normalize_server_url(s).as_deref() == Some(key.as_str())) {
            Some(at) => (1, at),
            None => (2, 0),
        }
    }

    fn order(&self, mut urls: Vec<String>) -> Vec<String> {
        urls.sort_by_key(|u| self.rank(u));
        urls
    }

    fn active_of<'a>(&self, urls: &'a [String]) -> Option<&'a String> {
        let active = self.active.as_deref().and_then(normalize_server_url);
        let by_url = active.as_ref().and_then(|a| urls.iter().find(|u| normalize_server_url(u).as_ref() == Some(a)));
        let by_key = active.as_ref().and_then(|a| urls.iter().find(|u| self.key(u) == self.key(a)));
        by_url.or(by_key).or(urls.first())
    }
}

pub fn is_server_url(key: &str) -> bool {
    key.starts_with("http://") || key.starts_with("https://")
}