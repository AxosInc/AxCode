
use std::collections::HashMap;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandTitle {
    Key(opencode_i18n::Key),
    Static(&'static str),
}

impl CommandTitle {
    pub fn resolve(self) -> &'static str {
        match self {
            Self::Key(key) => opencode_i18n::I18N.text(key),
            Self::Static(text) => text,
        }
    }
}

impl From<opencode_i18n::Key> for CommandTitle {
    fn from(key: opencode_i18n::Key) -> Self {
        Self::Key(key)
    }
}

impl From<&'static str> for CommandTitle {
    fn from(text: &'static str) -> Self {
        Self::Static(text)
    }
}

pub struct CommandEntry<S> {
    pub id: &'static str,
    pub title: CommandTitle,
    pub description: Option<CommandTitle>,
    pub slash: Option<&'static str>,
    pub keybind: Option<&'static str>,
    pub bind_id: Option<&'static str>,
    pub section: Option<&'static str>,
    pub hidden: bool,
    pub order: u16,
    pub titled: Option<fn(&S) -> CommandTitle>,
    pub enabled: fn(&S) -> bool,
    pub run: fn(&mut S, &mut rune::Tx),
    pub words: Option<fn(&mut S, &str, &mut rune::Tx)>,
}

impl<S> Clone for CommandEntry<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for CommandEntry<S> {}

impl<S> fmt::Debug for CommandEntry<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommandEntry")
            .field("id", &self.id)
            .field("title", &self.title)
            .field("slash", &self.slash)
            .field("keybind", &self.keybind)
            .field("bind_id", &self.bind_id)
            .field("section", &self.section)
            .field("hidden", &self.hidden)
            .field("order", &self.order)
            .finish()
    }
}

fn always_enabled<S>(_: &S) -> bool {
    true
}

impl<S> CommandEntry<S> {
    pub fn new(
        id: &'static str,
        title: impl Into<CommandTitle>,
        order: u16,
        run: fn(&mut S, &mut rune::Tx),
    ) -> Self {
        Self {
            id,
            title: title.into(),
            description: None,
            slash: None,
            keybind: None,
            bind_id: None,
            section: None,
            hidden: false,
            order,
            titled: None,
            enabled: always_enabled,
            run,
            words: None,
        }
    }

    pub const fn from_key(
        id: &'static str,
        title: opencode_i18n::Key,
        order: u16,
        run: fn(&mut S, &mut rune::Tx),
    ) -> Self {
        Self {
            id,
            title: CommandTitle::Key(title),
            description: None,
            slash: None,
            keybind: None,
            bind_id: None,
            section: None,
            hidden: false,
            order,
            titled: None,
            enabled: always_enabled,
            run,
            words: None,
        }
    }

    pub const fn from_static(
        id: &'static str,
        title: &'static str,
        order: u16,
        run: fn(&mut S, &mut rune::Tx),
    ) -> Self {
        Self {
            id,
            title: CommandTitle::Static(title),
            description: None,
            slash: None,
            keybind: None,
            bind_id: None,
            section: None,
            hidden: false,
            order,
            titled: None,
            enabled: always_enabled,
            run,
            words: None,
        }
    }

    pub fn describe(mut self, description: impl Into<CommandTitle>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub const fn slash(mut self, name: &'static str) -> Self {
        self.slash = Some(name);
        self
    }

    pub const fn slash_words(mut self, words: fn(&mut S, &str, &mut rune::Tx)) -> Self {
        self.words = Some(words);
        self
    }

    pub const fn keybind(mut self, spec: &'static str) -> Self {
        self.keybind = Some(spec);
        self
    }

    pub const fn bind_id(mut self, id: &'static str) -> Self {
        self.bind_id = Some(id);
        self
    }

    pub const fn section(mut self, section: &'static str) -> Self {
        self.section = Some(section);
        self
    }

    pub const fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    pub const fn titled(mut self, titled: fn(&S) -> CommandTitle) -> Self {
        self.titled = Some(titled);
        self
    }

    pub const fn when(mut self, enabled: fn(&S) -> bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn title_text(&self) -> &'static str {
        self.title.resolve()
    }

    pub fn title_for(&self, state: &S) -> &'static str {
        self.titled.map_or(self.title, |f| f(state)).resolve()
    }

    pub fn description_text(&self) -> Option<&'static str> {
        self.description.map(CommandTitle::resolve)
    }

    pub fn parsed_keybind(&self) -> Option<rune::Keybind> {
        self.keybind
            .and_then(|spec| spec.parse::<rune::Keybind>().ok())
            .filter(|kb| !kb.chords().is_empty())
    }

    pub fn chord(&self) -> Option<rune::Chord> {
        self.parsed_keybind().and_then(|kb| kb.chords().first().copied())
    }

    pub fn is_enabled(&self, state: &S) -> bool {
        (self.enabled)(state)
    }
}

pub struct CommandRegistry<S> {
    entries: Vec<CommandEntry<S>>,
    keybinds: Vec<Option<rune::Keybind>>,
    by_id: HashMap<&'static str, usize>,
    by_slash: HashMap<&'static str, usize>,
}

impl<S> Default for CommandRegistry<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S> CommandRegistry<S> {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            keybinds: Vec::new(),
            by_id: HashMap::new(),
            by_slash: HashMap::new(),
        }
    }

    pub fn register(&mut self, entry: CommandEntry<S>) {
        let parsed = entry.parsed_keybind();
        if let Some(&old_idx) = self.by_id.get(entry.id) {
            self.entries.remove(old_idx);
            self.keybinds.remove(old_idx);
        }
        let idx = self.entries.partition_point(|existing| existing.order <= entry.order);
        self.entries.insert(idx, entry);
        self.keybinds.insert(idx, parsed);
        self.rebuild_indices();
    }

    pub fn unregister(&mut self, id: &str) -> Option<CommandEntry<S>> {
        let idx = self.by_id.remove(id)?;
        let removed = self.entries.remove(idx);
        self.keybinds.remove(idx);
        self.rebuild_indices();
        Some(removed)
    }

    pub fn get(&self, id: &str) -> Option<&CommandEntry<S>> {
        let &idx = self.by_id.get(id)?;
        self.entries.get(idx)
    }

    pub fn by_slash(&self, slash: &str) -> Option<&CommandEntry<S>> {
        let key = slash.strip_prefix('/').unwrap_or(slash);
        let &idx = self.by_slash.get(key)?;
        self.entries.get(idx)
    }

    pub fn execute(&self, id: &str, state: &mut S, tx: &mut rune::Tx) -> bool {
        let Some(entry) = self.get(id).copied() else {
            return false;
        };
        if !(entry.enabled)(state) {
            return false;
        }
        (entry.run)(state, tx);
        true
    }

    pub fn execute_slash(&self, slash: &str, state: &mut S, tx: &mut rune::Tx) -> bool {
        let Some(entry) = self.by_slash(slash).copied() else {
            return false;
        };
        if !(entry.enabled)(state) {
            return false;
        }
        (entry.run)(state, tx);
        true
    }

    pub fn iter(&self) -> std::slice::Iter<'_, CommandEntry<S>> {
        self.entries.iter()
    }

    pub fn iter_with_chords(&self) -> impl Iterator<Item = (&CommandEntry<S>, Option<rune::Chord>)> {
        self.entries
            .iter()
            .zip(self.keybinds.iter())
            .map(|(entry, kb)| (entry, kb.as_ref().and_then(|k| k.chords().first().copied())))
    }

    pub fn find_bind(&self, bind_id: &str, state: &S) -> Option<CommandEntry<S>> {
        let entry = self.entries.iter().find(|entry| entry.bind_id == Some(bind_id))?;
        entry.is_enabled(state).then_some(*entry)
    }

    pub fn find_key(&self, state: &S, ev: &rune::KeyEvent, tx: &rune::Tx) -> Option<CommandEntry<S>> {
        self.find_default_key(state, ev, tx, |_| false)
    }

    pub fn find_default_key(
        &self,
        state: &S,
        ev: &rune::KeyEvent,
        tx: &rune::Tx,
        has_override: impl Fn(&str) -> bool,
    ) -> Option<CommandEntry<S>> {
        let plain = !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.logo);
        if plain && tx.focused().is_some() {
            return None;
        }
        let (entry, _) = self
            .entries
            .iter()
            .zip(self.keybinds.iter())
            .find(|(entry, default_kb)| {
                entry.bind_id.is_none()
                    && !has_override(entry.id)
                    && default_kb.as_ref().is_some_and(|kb| kb.matches_tx(ev, tx))
            })?;
        entry.is_enabled(state).then_some(*entry)
    }

    pub fn enabled<'a>(&'a self, state: &'a S) -> impl Iterator<Item = &'a CommandEntry<S>> {
        self.entries.iter().filter(move |entry| (entry.enabled)(state))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn rebuild_indices(&mut self) {
        self.by_id.clear();
        self.by_slash.clear();
        for (idx, entry) in self.entries.iter().enumerate() {
            self.by_id.insert(entry.id, idx);
            if let Some(slash) = entry.slash {
                self.by_slash.insert(slash, idx);
            }
        }
    }
}

impl<S> fmt::Debug for CommandRegistry<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommandRegistry").field("len", &self.entries.len()).finish()
    }
}