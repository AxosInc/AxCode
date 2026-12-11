
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod native;

use crate::boot_packet::{BootPacket, Kind, Writer};
use crate::cache::Lookup;
use crate::{Cmd, Done, Storage};

pub(crate) const VALUE_CAP: usize = 8 * 1024;
pub(crate) const SLICE_CAP: usize = 16 * 1024;
pub const HOST_KEY_PREFIX: &str = "rune.";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginRecord {
    pub enabled: Option<bool>,
    pub trusted: Option<String>,
}

pub struct PluginStore<'a> {
    pub(crate) storage: &'a Storage,
}

impl PluginStore<'_> {
    pub fn enabled(&self, id: &str) -> Option<bool> {
        self.storage.cache().plugins.get(id).copied()
    }

    pub fn overrides(&self) -> Vec<(String, bool)> {
        self.storage.cache().plugins.iter().map(|(id, on)| (id.clone(), *on)).collect()
    }

    pub fn trusted(&self, id: &str) -> Option<String> {
        self.storage.cache().trust.get(id).cloned()
    }

    pub fn trusted_all(&self) -> Vec<(String, String)> {
        self.storage.cache().trust.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    pub fn record(&self, id: &str, record: PluginRecord, done: Option<Done>) {
        {
            let mut cache = self.storage.cache();
            match record.enabled {
                Some(on) => cache.plugins.insert(id.to_owned(), on),
                None => cache.plugins.remove(id),
            };
            match &record.trusted {
                Some(sha) => cache.trust.insert(id.to_owned(), sha.clone()),
                None => cache.trust.remove(id),
            };
        }
        self.storage.send(Cmd::PluginRecord { id: id.to_owned(), record, done });
    }
}

fn session_of_key(key: &str) -> Option<&str> {
    let (_, scoped) = key.split_once('@')?;
    scoped.rsplit('/').next()
}

pub(crate) fn wanted(name: &str, key: &str, shown: &[&str]) -> bool {
    name.starts_with("plugin.")
        && !crate::is_boot_namespace(name)
        && !crate::is_lazy_plugin_namespace(name)
        && !key.starts_with(HOST_KEY_PREFIX)
        && session_of_key(key).is_none_or(|s| shown.contains(&s))
}

pub(crate) fn boot_slice<'a>(w: &mut Writer, covered: bool, shown: &[&str], rows: impl Iterator<Item = (&'a str, &'a str, Option<&'a str>)>) {
    if covered {
        w.push(Kind::Covered, "plugins", "", &[]);
    }
    for s in shown {
        w.push(Kind::Shown, s, "", &[]);
    }
    let mut used = 0;
    for (name, key, value) in rows {
        if let Some(value) = value
            && value.len() <= VALUE_CAP
            && used + value.len() <= SLICE_CAP
        {
            used += value.len();
            w.push(Kind::PluginValue, name, key, value.as_bytes());
        } else {
            w.push(Kind::Omitted, name, key, &[]);
        }
    }
}

impl BootPacket {
    pub fn plugins_covered(&self) -> bool {
        self.of(Kind::Covered).next().is_some()
    }

    pub fn plugin_value(&self, name: &str, key: &str) -> Lookup {
        if !self.plugins_covered() {
            return Lookup::Pending;
        }
        if crate::is_boot_namespace(name) {
            return Lookup::Ready(self.state(name, key).map(Into::into));
        }
        if let Some(e) = self.of(Kind::PluginValue).find(|e| self.str_of(&e.a) == name && self.str_of(&e.b) == key) {
            return Lookup::Ready(Some(self.str_of(&e.value).into()));
        }
        let shown: Vec<&str> = self.of(Kind::Shown).map(|e| self.str_of(&e.a)).collect();
        let omitted = self.of(Kind::Omitted).any(|e| self.str_of(&e.a) == name && self.str_of(&e.b) == key);
        if omitted || !wanted(name, key, &shown) {
            return Lookup::Pending;
        }
        Lookup::Ready(None)
    }

    pub fn plugin_bytes(&self) -> usize {
        self.of(Kind::PluginValue).map(|e| e.a.len() + e.b.len() + e.value.len() + 12).sum()
    }

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn plugin_values(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        self.of(Kind::PluginValue).map(|e| (self.str_of(&e.a), self.str_of(&e.b), self.str_of(&e.value)))
    }
}