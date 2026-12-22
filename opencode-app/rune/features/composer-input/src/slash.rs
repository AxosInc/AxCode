
use std::cell::RefCell;
use std::collections::HashMap;

use opencode_kit::client::Server;
use opencode_kit::integration::location_query;
use opencode_kit::servers::ServerKey;
use rune::machine::{Attempt, Seq};
use rune::{Chord, Cx, El, Latest, TextEdit, Tx, Waker};
use serde_json::Value;
use session_view::palette::Pal;

use crate::suggestions::machine::Popover;
use crate::suggestions::popover::{PopoverRow, PopoverSpec, boundary, data_list, popup, suggest_search};
use crate::suggestions::{Suggest, SuggestionsHost};

#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub name: String,
    pub description: String,
    pub source: Option<String>,
    pub plugin: Option<String>,
    pub argument_hint: Option<String>,
}

const ORDER: [&str; 14] = ["new", "undo", "redo", "compact", "fork", "export", "open", "terminal", "mcp", "model", "connect", "reload", "agent", "btw"];

#[derive(Clone, Debug, PartialEq)]
pub struct BuiltinSlashCommand {
    pub id: &'static str,
    pub name: String,
    pub title: String,
    pub description: String,
    pub keys: Vec<Chord>,
    pub args: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub title: String,
    pub description: String,
    pub keys: Vec<Chord>,
    pub builtin: Option<&'static str>,
    pub args: bool,
    pub source: Option<String>,
    pub plugin: Option<String>,
    pub argument_hint: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
enum SlotState {
    #[default]
    Idle,
    Stale { commands: Vec<Command> },
    Loading { attempt: Attempt, commands: Vec<Command> },
    Loaded { commands: Vec<Command> },
    Failed { commands: Vec<Command> },
}

impl SlotState {
    fn commands(&self) -> &[Command] {
        match self {
            Self::Idle => &[],
            Self::Stale { commands }
            | Self::Loading { commands, .. }
            | Self::Loaded { commands }
            | Self::Failed { commands } => commands,
        }
    }

    fn take_commands(self) -> Vec<Command> {
        match self {
            Self::Idle => Vec::new(),
            Self::Stale { commands }
            | Self::Loading { commands, .. }
            | Self::Loaded { commands }
            | Self::Failed { commands } => commands,
        }
    }
}

enum SlotEvent {
    Ensure { retry_failed: bool },
    Answered { attempt: Attempt, result: Option<Vec<Command>> },
    Invalidated,
    Superseded,
}

fn step_slot(seq: &mut Seq, state: &mut SlotState, event: SlotEvent) -> Option<Attempt> {
    match event {
        SlotEvent::Ensure { retry_failed } => {
            let ask = match state {
                SlotState::Idle | SlotState::Stale { .. } => true,
                SlotState::Failed { .. } => retry_failed,
                SlotState::Loading { .. } | SlotState::Loaded { .. } => false,
            };
            if !ask {
                return None;
            }
            let commands = std::mem::take(state).take_commands();
            let attempt = seq.next();
            *state = SlotState::Loading { attempt, commands };
            Some(attempt)
        }
        SlotEvent::Answered { attempt, result } => {
            if !matches!(state, SlotState::Loading { attempt: a, .. } if *a == attempt) {
                return None;
            }
            let prev = std::mem::take(state).take_commands();
            *state = match result {
                Some(commands) => SlotState::Loaded { commands },
                None => SlotState::Failed { commands: prev },
            };
            None
        }
        SlotEvent::Invalidated => {
            let prev = std::mem::take(state).take_commands();
            let _ = seq.next();
            *state = if prev.is_empty() { SlotState::Idle } else { SlotState::Stale { commands: prev } };
            None
        }
        SlotEvent::Superseded => {
            if matches!(state, SlotState::Loading { .. }) {
                let prev = std::mem::take(state).take_commands();
                *state = if prev.is_empty() { SlotState::Idle } else { SlotState::Stale { commands: prev } };
            }
            None
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum PopoverState {
    #[default]
    Closed,
    Open,
}

impl PopoverState {
    fn observe(&mut self, open: bool) -> bool {
        let just_opened = *self == Self::Closed && open;
        *self = if open { Self::Open } else { Self::Closed };
        just_opened
    }
}

#[derive(Default)]
pub struct Slash {
    fixture: Vec<Command>,
    slots: HashMap<(ServerKey, String), SlotState>,
    seq: Seq,
    popover: PopoverState,
    fetch: Latest<(ServerKey, String, Attempt, Option<Vec<Command>>)>,
    projection: RefCell<Option<(Vec<Item>, opencode_search::SearchArena)>>,
}

impl Slash {
    pub fn set_waker(&mut self, waker: Waker) {
        self.fetch = Latest::new(waker);
    }

    pub fn load_fixture(&mut self, commands: Vec<Command>) {
        self.fixture = commands;
        *self.projection.get_mut() = None;
    }

    pub fn invalidate(&mut self, server: &ServerKey, dir: Option<&str>) {
        match dir.filter(|d| !d.is_empty()) {
            Some(d) => {
                if let Some(slot) = self.slots.get_mut(&(server.clone(), d.to_owned())) {
                    step_slot(&mut self.seq, slot, SlotEvent::Invalidated);
                }
            }
            None => {
                for ((k, _), slot) in &mut self.slots {
                    if k == server {
                        step_slot(&mut self.seq, slot, SlotEvent::Invalidated);
                    }
                }
            }
        }
    }

    pub fn forget_server(&mut self, server: &ServerKey) {
        self.slots.retain(|(k, _), _| k != server);
        *self.projection.get_mut() = None;
    }

    fn active_commands(&self, live: bool, server: &ServerKey, dir: &str) -> &[Command] {
        if !live {
            return &self.fixture;
        }
        self.slots.get(&(server.clone(), dir.to_owned())).map_or(&[], SlotState::commands)
    }
}

pub trait SlashHost {
    fn slash(&self) -> &Slash;
    fn slash_mut(&mut self) -> &mut Slash;

    fn slash_suggest(&self) -> &Suggest;

    fn slash_composer_mut(&mut self) -> &mut TextEdit;

    fn slash_server_key(&self) -> ServerKey {
        ServerKey::sidecar()
    }
    fn slash_directory(&self) -> String;
    fn slash_is_live(&self) -> bool {
        self.slash_live_server().is_some()
    }
    fn slash_prefetch_ready(&self) -> bool {
        false
    }
    fn slash_live_server(&self) -> Option<Server> {
        None
    }

    fn builtin_slash_commands(&self) -> Vec<BuiltinSlashCommand> {
        Vec::new()
    }
    fn run_builtin_command(&mut self, id: &str, tx: &mut Tx) {
        let _ = (id, tx);
    }
    fn run_slash_command(&mut self, id: &str, args: &str, tx: &mut Tx) {
        let _ = (id, args, tx);
    }
    fn refresh_slash_suggestions(&mut self, tx: &mut Tx) {
        let _ = tx;
    }
}

pub fn commands(v: &Value) -> Vec<Command> {
    data_list(v)
        .filter_map(|c| {
            Some(Command {
                name: c["name"].as_str()?.to_owned(),
                description: c["description"].as_str().unwrap_or("").to_owned(),
                source: c["source"].as_str().map(str::to_owned),
                plugin: c["plugin"].as_str().map(str::to_owned),
                argument_hint: c["argumentHint"].as_str().map(str::to_owned),
            })
        })
        .collect()
}

pub fn parse_slash(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix('/')?;
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    Some((&rest[..end], rest[end..].trim()))
}

pub fn slash_query(host: &dyn SlashHost) -> Option<String> {
    host.slash_suggest().state.commands().map(|l| l.query.clone())
}

pub fn slash_list(host: &dyn SlashHost) -> Vec<Item> {
    let server_key = host.slash_server_key();
    let dir = host.slash_directory();
    let server = host.slash().active_commands(host.slash_is_live(), &server_key, &dir).iter().map(|c| Item {
        id: c.name.clone(),
        name: c.name.clone(),
        title: c.name.clone(),
        description: c.description.clone(),
        keys: Vec::new(),
        builtin: None,
        args: false,
        source: c.source.clone(),
        plugin: c.plugin.clone(),
        argument_hint: c.argument_hint.clone(),
    });
    let mut own: Vec<Item> = host
        .builtin_slash_commands()
        .into_iter()
        .map(|c| Item {
            id: format!("builtin.{}", c.id),
            name: c.name,
            title: c.title,
            description: c.description,
            keys: c.keys,
            builtin: Some(c.id),
            args: c.args,
            source: None,
            plugin: None,
            argument_hint: None,
        })
        .collect();
    own.sort_by_key(|c| ORDER.iter().position(|n| *n == c.name).unwrap_or(ORDER.len()));
    server.chain(own).collect()
}

pub fn slash_items(host: &dyn SlashHost) -> Vec<Item> {
    let Some(query) = slash_query(host) else { return Vec::new() };
    let list = slash_list(host);
    if query.is_empty() {
        return list;
    }
    let mut cache = host.slash().projection.borrow_mut();
    if cache.as_ref().is_none_or(|(last, _)| *last != list) {
        let mut arena = opencode_search::SearchArena::default();
        for row in &list {
            arena.push(&row.name);
            arena.push(&row.title);
        }
        *cache = Some((list, arena));
    }
    let Some((list, arena)) = cache.as_ref() else { return Vec::new() };
    let mut seen = vec![false; list.len()];
    arena
        .query(&query, list.len() * 2)
        .into_iter()
        .map(|r| r / 2)
        .filter(|&i| !std::mem::replace(&mut seen[i], true))
        .map(|i| list[i].clone())
        .collect()
}

pub fn slash_active(host: &dyn SlashHost) -> Option<String> {
    host.slash_suggest().state.commands().and_then(|l| l.active.id()).map(str::to_owned)
}

pub fn pick_command(host: &mut dyn SlashHost, id: &str, menu: bool, tx: &mut Tx) {
    let Some(item) = slash_list(host).into_iter().find(|c| c.id == id) else { return };
    if let Some(command) = item.builtin.filter(|_| !item.args) {
        if !menu {
            let composer = host.slash_composer_mut();
            let len = composer.text.len();
            composer.set_selection(0, len);
            composer.insert("");
        }
        host.run_builtin_command(command, tx);
        return;
    }
    let composer = host.slash_composer_mut();
    let draft = composer.text.trim().to_owned();
    let text = if menu && !draft.is_empty() {
        format!("/{} {draft}", item.name)
    } else {
        format!("/{} ", item.name)
    };
    let len = composer.text.len();
    composer.set_selection(0, len);
    composer.insert(&text);
}

pub fn run_slash(host: &mut dyn SlashHost, text: &str, tx: &mut Tx) -> bool {
    let Some((name, words)) = parse_slash(text.trim()) else { return false };
    let server_key = host.slash_server_key();
    let dir = host.slash_directory();
    if host.slash().active_commands(host.slash_is_live(), &server_key, &dir).iter().any(|c| c.name == name) {
        return false;
    }
    let Some(item) = slash_list(host).into_iter().find(|c| c.builtin.is_some() && c.name == name) else {
        return false;
    };
    if item.args {
        let Some(command) = item.builtin else { return false };
        let composer = host.slash_composer_mut();
        let len = composer.text.len();
        composer.set_selection(0, len);
        composer.insert("");
        host.run_slash_command(command, words, tx);
        return true;
    }
    if !words.is_empty() {
        return false;
    }
    pick_command(host, &item.id, false, tx);
    true
}

pub fn poll_commands(host: &mut dyn SlashHost, tx: &mut Tx) -> bool {
    let mut changed = false;
    let active_server = host.slash_server_key();
    let active_dir = host.slash_directory();
    let open = slash_query(host).is_some();
    if let Some((srv, directory, attempt, result)) = host.slash().fetch.take() {
        let updated = result.is_some();
        let matched = {
            let slash = host.slash_mut();
            if let Some(slot) = slash.slots.get_mut(&(srv.clone(), directory.clone())) {
                let matched = matches!(slot, SlotState::Loading { attempt: a, .. } if *a == attempt);
                step_slot(&mut slash.seq, slot, SlotEvent::Answered { attempt, result });
                if matched && updated {
                    *slash.projection.get_mut() = None;
                }
                matched
            } else {
                false
            }
        };
        if matched && updated && srv == active_server && directory == active_dir {
            changed = true;
            if open {
                tx.instant();
                host.refresh_slash_suggestions(tx);
            }
        }
    }
    let just_opened = if open != (host.slash().popover == PopoverState::Open) {
        host.slash_mut().popover.observe(open)
    } else {
        false
    };
    if !open && !host.slash_prefetch_ready() {
        return changed;
    }
    let Some(server) = host.slash_live_server() else { return changed };
    let key = (active_server.clone(), active_dir.clone());
    let needs_fetch = match host.slash().slots.get(&key) {
        None | Some(SlotState::Idle | SlotState::Stale { .. }) => true,
        Some(SlotState::Failed { .. }) => just_opened,
        Some(SlotState::Loading { .. } | SlotState::Loaded { .. }) => false,
    };
    if !needs_fetch {
        return changed;
    }
    let slash = host.slash_mut();
    for (k, slot) in &mut slash.slots {
        if *k != key {
            step_slot(&mut slash.seq, slot, SlotEvent::Superseded);
        }
    }
    let slot = slash.slots.entry(key).or_default();
    let Some(attempt) = step_slot(&mut slash.seq, slot, SlotEvent::Ensure { retry_failed: just_opened }) else {
        return changed;
    };
    slash.fetch.request(active_dir, move |directory| {
        let path = format!("/api/command{}", location_query((!directory.is_empty()).then_some(directory.as_str())));
        let result = server.get(&path).ok().map(|v| commands(&v));
        (active_server, directory, attempt, result)
    });
    changed
}

pub fn slash_command(host: &dyn SlashHost, text: &str) -> Option<(String, String)> {
    let (name, args) = parse_slash(text)?;
    let server_key = host.slash_server_key();
    let dir = host.slash_directory();
    host.slash()
        .active_commands(host.slash_is_live(), &server_key, &dir)
        .iter()
        .any(|c| c.name == name)
        .then(|| (name.to_owned(), args.to_owned()))
}

fn prepare_commands_view(host: &dyn SlashHost, width: f32, boundary: Option<f32>) -> Option<(PopoverSpec, Vec<PopoverRow>, Option<String>, bool)> {
    slash_query(host)?;
    let items = slash_items(host);
    let active = slash_active(host);
    let rows = items
        .iter()
        .map(|c| PopoverRow {
            id: c.id.clone(),
            key: format!("command-{}", c.id),
            label: format!("/{}", c.name),
            lead: None,
            description: c.description.clone(),
            trail: (!c.keys.is_empty())
                .then(|| c.keys.iter().map(|chord| opencode_ui::keymap::caps(*chord).join("+")).collect::<Vec<_>>().join(" "))
                .or_else(|| c.plugin.clone())
                .or_else(|| c.source.clone()),
        })
        .collect();
    let label = opencode_i18n::t!("ui.promptInput.commands");
    let has_search = matches!(host.slash_suggest().state, Popover::CommandMenu(_));
    let spec = PopoverSpec {
        key: "commands",
        label,
        empty: opencode_i18n::t!("ui.promptInput.noMatchingItems"),
        width,
        boundary,
        search: None,
    };
    Some((spec, rows, active, has_search))
}

pub fn commands_view<H: SlashHost + SuggestionsHost + 'static>(s: &H, p: &Pal, cx: &Cx<H>) -> Option<El> {
    s.slash_suggest().state.commands()?;
    let width = cx.layout_size("composer").map_or(0.0, |[w, _]| w);
    let (mut spec, rows, active, has_search) = prepare_commands_view(s, width, boundary(cx))?;
    if has_search {
        spec.search = Some(suggest_search::<H>(p, &s.slash_suggest().search, spec.label, "/"));
    }
    Some(popup::<H>(p, spec, rows, active.as_deref()))
}