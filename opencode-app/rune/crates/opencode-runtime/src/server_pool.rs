
use std::collections::HashMap;
use std::collections::hash_map;

use opencode_kit::servers::ServerKey;

#[derive(Clone, Debug)]
pub struct ServerPool<T> {
    active: ServerKey,
    entries: HashMap<ServerKey, T>,
}

impl<T> Default for ServerPool<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> ServerPool<T> {
    pub fn new() -> Self {
        Self { active: ServerKey::sidecar(), entries: HashMap::new() }
    }

    pub fn with_active(active: ServerKey) -> Self {
        Self { active, entries: HashMap::new() }
    }

    pub fn active_key(&self) -> &ServerKey {
        &self.active
    }

    pub fn set_active(&mut self, key: ServerKey) -> bool {
        if self.active == key {
            return false;
        }
        self.active = key;
        true
    }

    pub fn get(&self, key: &ServerKey) -> Option<&T> {
        self.entries.get(key)
    }

    pub fn get_mut(&mut self, key: &ServerKey) -> Option<&mut T> {
        self.entries.get_mut(key)
    }

    pub fn active(&self) -> Option<&T> {
        self.entries.get(&self.active)
    }

    pub fn active_mut(&mut self) -> Option<&mut T> {
        self.entries.get_mut(&self.active)
    }

    pub fn entry_or_default(&mut self, key: &ServerKey) -> &mut T
    where
        T: Default,
    {
        if !self.entries.contains_key(key) {
            self.entries.insert(key.clone(), T::default());
        }
        match self.entries.get_mut(key) {
            Some(entry) => entry,
            None => unreachable!("key was inserted above"),
        }
    }

    pub fn active_or_default(&mut self) -> &mut T
    where
        T: Default,
    {
        if !self.entries.contains_key(&self.active) {
            self.entries.insert(self.active.clone(), T::default());
        }
        match self.entries.get_mut(&self.active) {
            Some(entry) => entry,
            None => unreachable!("active key was inserted above"),
        }
    }

    pub fn insert(&mut self, key: ServerKey, value: T) -> Option<T> {
        self.entries.insert(key, value)
    }

    pub fn remove(&mut self, key: &ServerKey) -> Option<T> {
        self.entries.remove(key)
    }

    pub fn contains(&self, key: &ServerKey) -> bool {
        self.entries.contains_key(key)
    }

    pub fn keys(&self) -> hash_map::Keys<'_, ServerKey, T> {
        self.entries.keys()
    }

    pub fn iter(&self) -> hash_map::Iter<'_, ServerKey, T> {
        self.entries.iter()
    }

    pub fn iter_mut(&mut self) -> hash_map::IterMut<'_, ServerKey, T> {
        self.entries.iter_mut()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

impl<'a, T> IntoIterator for &'a ServerPool<T> {
    type Item = (&'a ServerKey, &'a T);
    type IntoIter = hash_map::Iter<'a, ServerKey, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a, T> IntoIterator for &'a mut ServerPool<T> {
    type Item = (&'a ServerKey, &'a mut T);
    type IntoIter = hash_map::IterMut<'a, ServerKey, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}