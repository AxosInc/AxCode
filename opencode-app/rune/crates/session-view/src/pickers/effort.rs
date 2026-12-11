
use opencode_kit::model::ModelRef;

use super::Pickers;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Effort {
    #[default]
    Chosen,
    Inherited,
}

impl Pickers {
    fn configured_effort(&self, agent: &str, key: &str, base: &str, draft: bool) -> Option<&str> {
        let names = |m: &&ModelRef| !m.variant.is_empty() && (m.key() == key || (draft && m.key() == base));
        [self.agent_models.get(agent), self.configured.as_ref()].into_iter().flatten().find(names).map(|m| m.variant.as_str())
    }

    pub(crate) fn inherited_effort(&self, agent: &str, key: &str, draft: bool) -> String {
        let Some(m) = self.models.iter().find(|m| m.key == key).filter(|m| !m.variants.is_empty()) else { return String::new() };
        let base = m.speed.as_ref().map_or_else(|| key.to_owned(), |s| format!("{}:{}", m.provider, s.base));
        let configured = self.configured_effort(agent, key, &base, draft);
        let saved = self.saved_effort(key, &base, !draft || configured.is_none());
        saved.or(configured).filter(|v| *v != "default" && m.variants.iter().any(|x| x.as_str() == *v)).unwrap_or_default().to_owned()
    }

    fn saved_effort(&self, key: &str, base: &str, siblings: bool) -> Option<&str> {
        let saved = self.prefs.variant(base).or_else(|| self.prefs.variant(key));
        if saved.is_some() || !siblings {
            return saved;
        }
        self.models.iter()
            .filter(|m| m.speed.as_ref().is_some_and(|s| format!("{}:{}", m.provider, s.base) == base))
            .find_map(|m| self.prefs.variant(&m.key))
    }
}