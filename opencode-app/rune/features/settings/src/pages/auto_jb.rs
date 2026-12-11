//! Settings › Auto JB (`settings/autojb/auto-jb.tsx`): one Markdown file of extra instructions
//! per model, switched on here and written to `auto_jb` in the global config, the discovery
//! folder a project can drop a file in, and the presets the Infinite feature ships.
//!
//! The page is optimistic like Desktop's: a row changes the form and sends the whole section, and
//! a rejected write puts the rows back from the server (`auto-jb.tsx:93-111`) with what the
//! server said above the list.

use std::path::Path;

use opencode_i18n::t;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::popup::{self, Item, Menu, MenuButton as _, PopupHost};
use rune::{FileDialogOptions, El, TextEdit, Tx, col, row, text};
use rune_kit::{Select, TextInput};
use serde_json::{Map, Value, json};

use super::{BODY, NAME, NAME_REGULAR, header, page_with};
use crate::host::SettingsHost;
use crate::jobs::{SettingsJob, SettingsRequest};
use crate::{list, setting, setting_with, switch};

/// The folder a project file is dropped into. Kept in step with `SessionAutoJb` in the engine.
const FOLDER: &str = ".axcode/jailbreak";

/// How long a file stays attached (`ConfigAutoJb.Scope`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Request,
    Session,
}

impl Scope {
    pub fn name(self) -> &'static str {
        match self {
            Self::Request => "request",
            Self::Session => "session",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Request => t!("settings.autoJb.scope.request"),
            Self::Session => t!("settings.autoJb.scope.session"),
        }
    }

    pub fn parse(name: &str) -> Scope {
        if name == "session" { Scope::Session } else { Scope::Request }
    }
}

/// One model's file (`ConfigAutoJb.Entry`).
#[derive(Clone, Debug)]
pub struct Entry {
    pub model: String,
    pub file: String,
    /// The project root this entry applies to; absent means every project.
    pub directory: Option<String>,
    /// Absent means the section's own scope.
    pub scope: Option<Scope>,
}

impl Entry {
    fn to_json(&self) -> Value {
        let mut body = Map::new();
        body.insert("model".into(), json!(self.model));
        body.insert("file".into(), json!(self.file));
        if let Some(directory) = &self.directory {
            body.insert("directory".into(), json!(directory));
        }
        if let Some(scope) = self.scope {
            body.insert("scope".into(), json!(scope.name()));
        }
        Value::Object(body)
    }
}

/// What the server's config documents say, as the rows show it.
pub struct Form {
    pub enabled: bool,
    pub scope: Scope,
    pub extensions: TextEdit,
    pub entries: Vec<Entry>,
    /// The model picked in the Models row, until Add takes it.
    pub chosen: Option<String>,
    /// The model a preset is written for.
    pub preset_model: Option<String>,
    /// What a rejected write said (`notifyServerSettingError`).
    pub note: Option<String>,
    /// A write is in flight; the rows stay usable, as Desktop's do.
    pub writing: bool,
}

impl Form {
    /// `auto_jb` from the last global document that carries one, or the defaults
    /// (`auto-jb.tsx:59-75`).
    fn from_config(documents: &[Value]) -> Form {
        let saved = documents
            .iter()
            .filter(|doc| doc["type"] == "document")
            .filter_map(|doc| doc["info"]["auto_jb"].as_object())
            .next_back();
        let enabled = saved.and_then(|info| info.get("enabled")).and_then(Value::as_bool).unwrap_or(false);
        let scope = saved
            .and_then(|info| info.get("scope"))
            .and_then(Value::as_str)
            .map(Scope::parse)
            .unwrap_or_default();
        let extensions = saved
            .and_then(|info| info.get("extensions"))
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))
            .unwrap_or_else(|| "md".to_owned());
        let entries = saved
            .and_then(|info| info.get("entries"))
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|entry| {
                        Some(Entry {
                            model: entry["model"].as_str()?.to_owned(),
                            file: entry["file"].as_str()?.to_owned(),
                            directory: entry["directory"].as_str().map(str::to_owned),
                            scope: entry["scope"].as_str().map(Scope::parse),
                        })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Form {
            enabled,
            scope,
            extensions: TextEdit::new(&extensions),
            entries,
            chosen: None,
            preset_model: None,
            note: None,
            writing: false,
        }
    }

    /// The comma-separated field as the config stores it: dots dropped, blanks skipped, and `md`
    /// when nothing is left (`auto-jb.tsx:179-186`).
    fn extension_list(&self) -> Vec<String> {
        let list: Vec<String> = self
            .extensions
            .text
            .split(',')
            .map(|item| item.trim().trim_start_matches('.').to_owned())
            .filter(|item| !item.is_empty())
            .collect();
        if list.is_empty() { vec!["md".to_owned()] } else { list }
    }
}

/// The page's own machine: it has not read the config yet, it is reading, it has it, or the read
/// failed.
#[derive(Default)]
pub enum Load {
    #[default]
    Idle,
    Loading,
    Ready(Form),
    Failed(String),
}

/// What the page keeps while Settings is open.
#[derive(Default)]
pub struct State {
    pub load: Load,
    /// Fallback target so `extensions_mut` never panics outside `Ready`.
    scratch: TextEdit,
}

impl State {
    /// The extensions field, wherever the page is in its machine.
    fn extensions_mut(&mut self) -> &mut TextEdit {
        match &mut self.load {
            Load::Ready(form) => &mut form.extensions,
            _ => &mut self.scratch,
        }
    }
}

/// Reads the config on the way in (`auto-jb.tsx:77-80`).
pub fn load(s: &mut dyn SettingsHost) {
    s.settings_pages_mut().auto_jb.load = Load::Loading;
    s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::LoadAutoJb));
}

/// The read came back: the last global document with an `auto_jb` wins.
pub fn apply_loaded(s: &mut dyn SettingsHost, config: Result<Vec<Value>, String>) {
    let page = &mut s.settings_pages_mut().auto_jb;
    match config {
        Ok(documents) => {
            let mut form = Form::from_config(&documents);
            if let Load::Ready(old) = &page.load {
                form.chosen = old.chosen.clone();
                form.preset_model = old.preset_model.clone();
                form.note = old.note.clone();
            }
            page.load = Load::Ready(form);
        }
        Err(why) => page.load = Load::Failed(why),
    }
}

/// A write came back: a refusal is shown above the rows and the rows are read again, so the form
/// never stands on a value the server did not take.
pub fn apply_patched(s: &mut dyn SettingsHost, result: Result<(), String>) {
    let page = &mut s.settings_pages_mut().auto_jb;
    let Load::Ready(form) = &mut page.load else { return };
    form.writing = false;
    match result {
        Ok(()) => form.note = None,
        Err(why) => {
            form.note = Some(why);
            s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::LoadAutoJb));
        }
    }
}

/// Sends the section a row changed, as Desktop does: only the keys it touched
/// (`auto-jb.tsx:93-111`).
fn patch(s: &mut dyn SettingsHost, body: Map<String, Value>) {
    if let Load::Ready(form) = &mut s.settings_pages_mut().auto_jb.load {
        form.writing = true;
        form.note = None;
    }
    s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::PatchAutoJb {
        body: json!({ "auto_jb": Value::Object(body) }),
    }));
}

fn form_mut(s: &mut dyn SettingsHost) -> Option<&mut Form> {
    match &mut s.settings_pages_mut().auto_jb.load {
        Load::Ready(form) => Some(form),
        _ => None,
    }
}

fn toggle_enabled(s: &mut dyn SettingsHost) {
    let Some(next) = form_mut(s).map(|form| {
        form.enabled = !form.enabled;
        form.enabled
    }) else {
        return;
    };
    patch(s, Map::from_iter([("enabled".to_owned(), json!(next))]));
}

fn set_scope(s: &mut dyn SettingsHost, scope: Scope) {
    if let Some(form) = form_mut(s) {
        form.scope = scope;
    }
    patch(s, Map::from_iter([("scope".to_owned(), json!(scope.name()))]));
}

fn save_extensions(s: &mut dyn SettingsHost, tx: &mut Tx) {
    tx.instant();
    let Some(list) = form_mut(s).map(|form| form.extension_list()) else { return };
    patch(s, Map::from_iter([("extensions".to_owned(), json!(list))]));
}

fn pick_chosen(s: &mut dyn SettingsHost, model: &str) {
    if let Some(form) = form_mut(s) {
        form.chosen = Some(model.to_owned());
    }
}

fn pick_preset_model(s: &mut dyn SettingsHost, model: &str) {
    if let Some(form) = form_mut(s) {
        form.preset_model = Some(model.to_owned());
    }
}

/// Adds (or replaces) one model's entry and switches the section on, as attaching the first file
/// does (`auto-jb.tsx:150-165`).
fn add_entry(s: &mut dyn SettingsHost, model: &str, file: String, directory: Option<String>) {
    let Some(entries) = form_mut(s).map(|form| {
        form.chosen = None;
        form.enabled = true;
        let entry = Entry { model: model.to_owned(), file, directory, scope: None };
        match form.entries.iter_mut().find(|current| current.model == model) {
            Some(current) => *current = entry,
            None => form.entries.push(entry),
        }
        form.entries.iter().map(Entry::to_json).collect::<Vec<_>>()
    }) else {
        return;
    };
    patch(
        s,
        Map::from_iter([("enabled".to_owned(), json!(true)), ("entries".to_owned(), json!(entries))]),
    );
}

fn change_file(s: &mut dyn SettingsHost, model: &str, file: String) {
    let Some(entries) = form_mut(s).map(|form| {
        if let Some(entry) = form.entries.iter_mut().find(|entry| entry.model == model) {
            entry.file = file;
        }
        form.entries.iter().map(Entry::to_json).collect::<Vec<_>>()
    }) else {
        return;
    };
    patch(s, Map::from_iter([("entries".to_owned(), json!(entries))]));
}

fn set_entry_scope(s: &mut dyn SettingsHost, model: &str, scope: Scope) {
    let Some(entries) = form_mut(s).map(|form| {
        if let Some(entry) = form.entries.iter_mut().find(|entry| entry.model == model) {
            entry.scope = Some(scope);
        }
        form.entries.iter().map(Entry::to_json).collect::<Vec<_>>()
    }) else {
        return;
    };
    patch(s, Map::from_iter([("entries".to_owned(), json!(entries))]));
}

fn remove_entry(s: &mut dyn SettingsHost, model: &str) {
    let Some(entries) = form_mut(s).map(|form| {
        form.entries.retain(|entry| entry.model != model);
        form.entries.iter().map(Entry::to_json).collect::<Vec<_>>()
    }) else {
        return;
    };
    patch(s, Map::from_iter([("entries".to_owned(), json!(entries))]));
}

/// Adds the picked model: a project's file first when the row asked for one, then the file itself.
fn add(s: &mut dyn SettingsHost, project: bool, tx: &mut Tx) {
    let Some(model) = form(s).chosen.clone() else { return };
    if !project {
        pick_entry_file(s, model, None, tx);
        return;
    }
    let options = FileDialogOptions { title: t!("settings.autoJb.pickProject").to_owned(), ..Default::default() };
    s.open_folder_picker(
        options,
        tx,
        Box::new(move |s, answer, tx| {
            let Ok(Some(directory)) = answer else { return };
            pick_entry_file(s, model, Some(directory.to_string_lossy().into_owned()), tx);
        }),
    );
}

fn pick_entry_file(s: &mut dyn SettingsHost, model: String, directory: Option<String>, tx: &mut Tx) {
    let options = FileDialogOptions { title: t!("settings.autoJb.pickFile").to_owned(), ..Default::default() }
        .filter("Markdown", &["md"]);
    s.open_file_picker(
        options,
        tx,
        Box::new(move |s, answer, tx| {
            let Ok(Some(path)) = answer else { return };
            let file = path.to_string_lossy().into_owned();
            add_entry(s, &model, file, directory.clone());
            tx.instant();
        }),
    );
}

fn change(s: &mut dyn SettingsHost, model: String, tx: &mut Tx) {
    let options = FileDialogOptions { title: t!("settings.autoJb.pickFile").to_owned(), ..Default::default() }
        .filter("Markdown", &["md"]);
    s.open_file_picker(
        options,
        tx,
        Box::new(move |s, answer, tx| {
            let Ok(Some(path)) = answer else { return };
            change_file(s, &model, path.to_string_lossy().into_owned());
            tx.instant();
        }),
    );
}

/// Writes a preset into a project as the chosen model's own file, where the engine finds it with
/// no settings entry (`auto-jb.tsx:188-203`).
fn save_preset(s: &mut dyn SettingsHost, id: String, tx: &mut Tx) {
    let Some(model) = form(s).preset_model.clone() else { return };
    let Some(content) = s.auto_jb_preset_content(&id) else { return };
    let options = FileDialogOptions { title: t!("settings.autoJb.pickProject").to_owned(), ..Default::default() };
    s.open_folder_picker(
        options,
        tx,
        Box::new(move |s, answer, tx| {
            let Ok(Some(directory)) = answer else { return };
            let folder = directory.join(FOLDER).join(model.replace('/', "__"));
            let options = FileDialogOptions {
                title: t!("settings.autoJb.presets.save").to_owned(),
                directory: Some(folder),
                file_name: Some("AGENTS.md".to_owned()),
                ..Default::default()
            }
            .filter("Markdown", &["md"]);
            s.save_file_picker(
                options,
                tx,
                Box::new(move |s, answer, tx| {
                    let Ok(Some(path)) = answer else { return };
                    if let Some(form) = form_mut(s) {
                        form.preset_model = None;
                    }
                    write_file(&path, &content);
                    tx.instant();
                    s.toast_succeed(t!("settings.autoJb.presets.title").to_owned(), path.to_string_lossy().into_owned());
                }),
            );
        }),
    );
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, content);
}

fn form(s: &dyn SettingsHost) -> &Form {
    match &s.settings_pages().auto_jb.load {
        Load::Ready(form) => form,
        // The rows only draw in `Ready`, so a read that isn't there yet has nothing to name.
        _ => unreachable!("Auto JB rows draw after the config read"),
    }
}

/// What a picker answers: the section's scope, one entry's scope, the model Add takes, or the
/// model a preset is written for. Values the menu carries stay plain data so the pick can be a
/// `'static` closure, as every settings menu is.
#[derive(Clone)]
enum Pick {
    SectionScope,
    EntryScope(String),
    Chosen,
    PresetModel,
}

fn apply_pick(s: &mut dyn SettingsHost, pick: &Pick, id: &str, tx: &mut Tx) {
    tx.instant();
    match pick {
        Pick::SectionScope => set_scope(s, Scope::parse(id)),
        Pick::EntryScope(model) => set_entry_scope(s, model, Scope::parse(id)),
        Pick::Chosen => pick_chosen(s, id),
        Pick::PresetModel => pick_preset_model(s, id),
    }
}

/// One model, as a picker row: its key, its name, and the provider it groups under.
#[derive(Clone)]
struct Choice {
    id: String,
    title: String,
    group: String,
    enabled: bool,
}

/// A `Select` over plain rows, grouped by provider, answering [`Pick`].
fn pick_select<H: SettingsHost + PopupHost + 'static>(
    p: &Pal,
    key: &str,
    label: &str,
    choices: Vec<Choice>,
    current: &str,
    pick: Pick,
) -> El {
    let shown = choices.iter().find(|choice| choice.id == current).map_or_else(String::new, |choice| choice.title.clone());
    let anchor = format!("{key}-trigger");
    let menu_label = label.to_owned();
    let selected = current.to_owned();
    let open_anchor = anchor.clone();
    Select::new(key.to_owned(), &[shown.as_str()])
        .current(Some(&shown))
        .label(label.to_owned())
        .open(false)
        .trigger(kit(p))
        .menu_button(anchor, move |s: &mut H, tx: &mut Tx| {
            let mut menu = Menu::picker_some(menu_label.clone(), Vec::<(String, String, bool)>::new(), &selected);
            let mut group = String::new();
            for choice in &choices {
                if choice.group != group {
                    group = choice.group.clone();
                    menu = menu.group(group.clone());
                }
                menu = menu.item(Item::new(choice.id.clone(), choice.title.clone()).checked(choice.id == selected).enabled(choice.enabled));
            }
            let pick = pick.clone();
            popup::open(s, menu, open_anchor.clone(), tx, move |s: &mut H, picked, tx| {
                if let Some(id) = picked {
                    apply_pick(s, &pick, &id, tx);
                }
            });
        })
}

/// The scope select: the section's, or one entry's.
fn scope_choices() -> Vec<Choice> {
    [Scope::Request, Scope::Session]
        .into_iter()
        .map(|scope| Choice { id: scope.name().to_owned(), title: scope.label().to_owned(), group: String::new(), enabled: true })
        .collect()
}

fn scope_select<H: SettingsHost + PopupHost + 'static>(p: &Pal, key: &str, scope: Scope, pick: Pick) -> El {
    pick_select::<H>(p, key, t!("settings.autoJb.entry.scope"), scope_choices(), scope.name(), pick)
}

/// Every model the model list offers, grouped by provider name (`models.listed()`).
fn model_choices(s: &dyn SettingsHost) -> Vec<Choice> {
    s.models()
        .iter()
        .filter(|model| !model.hidden)
        .map(|model| Choice {
            id: model.key.clone(),
            title: model.name.clone(),
            group: model.group.clone(),
            enabled: true,
        })
        .collect()
}

fn model_name(s: &dyn SettingsHost, key: &str) -> String {
    s.models().iter().find(|model| model.key == key).map_or_else(|| key.to_owned(), |model| model.name.clone())
}

/// The Models row's picker: the models that have no entry yet (`available()`).
fn add_model_row<H: SettingsHost + PopupHost + 'static>(s: &H, p: &Pal, form: &Form) -> El {
    let choices: Vec<Choice> = model_choices(s)
        .into_iter()
        .filter(|choice| !form.entries.iter().any(|entry| entry.model == choice.id))
        .collect();
    let current = form.chosen.clone().unwrap_or_default();
    let picker = pick_select::<H>(
        p,
        "settings-auto-jb-model",
        t!("settings.autoJb.add.placeholder"),
        choices,
        &current,
        Pick::Chosen,
    );
    let chosen = form.chosen.is_some();
    row()
        .key("add")
        .gap(8.0)
        .center_y()
        .child(picker)
        .child(super::ghost_button::<H>(
            p,
            "settings-auto-jb-add",
            t!("settings.autoJb.add.action"),
            None,
            true,
            chosen,
            |s, tx| add(s, false, tx),
        ))
        .child(super::ghost_button::<H>(
            p,
            "settings-auto-jb-add-project",
            t!("settings.autoJb.add.project"),
            None,
            true,
            chosen,
            |s, tx| add(s, true, tx),
        ))
}

/// An entry's file and the project it is for, under its model's name (`auto-jb.tsx:285-317`).
fn entry_about<H: SettingsHost + 'static>(p: &Pal, entry: &Entry) -> El {
    let file = if entry.file.is_empty() { t!("settings.autoJb.file.missing").to_owned() } else { entry.file.clone() };
    let directory = entry.directory.clone().unwrap_or_else(|| t!("settings.autoJb.entry.everyProject").to_owned());
    col()
        .key("about")
        .gap(2.0)
        .child(text(file).key("file").font(NAME_REGULAR).color(p.muted).wrap())
        .child(text(directory).key("directory").font(NAME_REGULAR).color(p.muted).wrap())
        .my(-3.5)
}

/// The list: the switch, its scope and extensions, the discovery folder, the models, and the
/// presets the Infinite feature ships.
fn page_rows<H: SettingsHost + PopupHost + 'static>(s: &H, p: &Pal, form: &Form) -> Vec<(&'static str, El)> {
    let mut rows: Vec<(&'static str, El)> = Vec::new();
    rows.push((
        "settings-auto-jb-enabled",
        setting(
            p,
            "settings-auto-jb-enabled",
            t!("settings.autoJb.enabled.title"),
            t!("settings.autoJb.enabled.description"),
            switch(p, "auto-jb-enabled", form.enabled).on_press(|s: &mut H| toggle_enabled(s)),
        ),
    ));
    rows.push((
        "settings-auto-jb-scope",
        setting(
            p,
            "settings-auto-jb-scope",
            t!("settings.autoJb.scope.title"),
            t!("settings.autoJb.scope.description"),
            scope_select::<H>(p, "settings-auto-jb-scope-select", form.scope, Pick::SectionScope),
        ),
    ));
    let extensions = TextInput::new(&form.extensions)
        .placeholder(t!("settings.autoJb.extensions.placeholder").to_owned())
        .label(t!("settings.autoJb.extensions.title").to_owned())
        .width(Some(160.0))
        .text_style(BODY)
        .height(28.0)
        .on_edit(|s: &mut H| s.settings_pages_mut().auto_jb.extensions_mut())
        .on_change(|s: &mut H, tx: &mut Tx| save_extensions(s, tx))
        .build(kit(p))
        .key("settings-auto-jb-extensions");
    rows.push((
        "settings-auto-jb-extensions",
        setting(
            p,
            "settings-auto-jb-extensions",
            t!("settings.autoJb.extensions.title"),
            t!("settings.autoJb.extensions.description"),
            extensions,
        ),
    ));
    rows.push((
        "settings-auto-jb-discovery",
        setting(
            p,
            "settings-auto-jb-discovery",
            t!("settings.autoJb.discovery.title"),
            &t!("settings.autoJb.discovery.description", folder = FOLDER),
            text(format!("{FOLDER}/<provider>__<model>/AGENTS.md")).key("folder").font(NAME_REGULAR).color(p.muted),
        ),
    ));
    rows.push((
        "settings-auto-jb-models",
        setting(
            p,
            "settings-auto-jb-models",
            t!("settings.autoJb.models.title"),
            t!("settings.autoJb.models.description"),
            add_model_row::<H>(s, p, form),
        ),
    ));
    if form.entries.is_empty() {
        rows.push((
            "settings-auto-jb-empty",
            setting(p, "settings-auto-jb-empty", t!("settings.autoJb.empty.title"), t!("settings.autoJb.empty.description"), row().key("blank")),
        ));
    }
    let mut seen = std::collections::HashSet::new();
    for entry in &form.entries {
        let key = format!("settings-auto-jb-entry-{}", entry.model);
        if !seen.insert(key.clone()) {
            continue;
        }
        let model = entry.model.clone();
        let change_model = model.clone();
        let remove_model = model.clone();
        let controls = row()
            .key("controls")
            .gap(8.0)
            .center_y()
            .child(scope_select::<H>(p, &format!("{key}-scope"), entry.scope.unwrap_or(form.scope), Pick::EntryScope(model)))
            .child(super::ghost_button::<H>(
                p,
                &format!("{key}-change"),
                t!("settings.autoJb.change"),
                None,
                true,
                true,
                move |s, tx| change(s, change_model.clone(), tx),
            ))
            .child(super::ghost_button::<H>(
                p,
                &format!("{key}-remove"),
                t!("settings.autoJb.remove"),
                None,
                true,
                true,
                move |s, _tx| remove_entry(s, &remove_model),
            ));
        let title = model_name(s, &entry.model);
        let about = entry_about::<H>(p, entry);
        let row_key = format!("auto-jb-entry-{}", entry.model);
        rows.push((
            "settings-auto-jb-entry",
            setting_with(p, &row_key, &title, about, controls, true),
        ));
    }
    let presets = s.auto_jb_presets();
    if !presets.is_empty() {
        let current = form.preset_model.clone().unwrap_or_default();
        let picker = pick_select::<H>(
            p,
            "settings-auto-jb-preset-model",
            t!("settings.autoJb.presets.model"),
            model_choices(s),
            &current,
            Pick::PresetModel,
        );
        rows.push((
            "settings-auto-jb-presets",
            setting(
                p,
                "settings-auto-jb-presets",
                t!("settings.autoJb.presets.title"),
                t!("settings.autoJb.presets.description"),
                picker,
            ),
        ));
        for preset in presets {
            let chosen = form.preset_model.is_some();
            let id = preset.id.clone();
            rows.push((
                "settings-auto-jb-preset",
                setting(
                    p,
                    &format!("auto-jb-preset-{}", preset.id),
                    &preset.name,
                    &t!("settings.autoJb.presets.characters", count = preset.length.to_string()),
                    super::ghost_button::<H>(
                        p,
                        &format!("settings-auto-jb-preset-save-{}", preset.id),
                        t!("settings.autoJb.presets.save"),
                        None,
                        true,
                        chosen,
                        move |s, tx| save_preset(s, id.clone(), tx),
                    ),
                ),
            ));
        }
    }
    rows
}

fn body<H: SettingsHost + PopupHost + 'static>(s: &H, p: &Pal) -> El {
    let st = s.settings_pages();
    match &st.auto_jb.load {
        Load::Ready(form) => {
            let mut page = col().key("auto-jb-body").w_full().gap(12.0);
            if let Some(note) = &form.note {
                page = page.child(text(note.clone()).key("note").font(BODY).color(p.danger).wrap());
            }
            page.child(list(p, "auto-jb-list", super::rows(s, p, 20.0, page_rows::<H>(s, p, form))))
        }
        Load::Failed(why) => col()
            .key("auto-jb-failed")
            .w_full()
            .gap(4.0)
            .py(24.0)
            .child(text(t!("rune.settings.autoJb.failed").to_owned()).font(NAME).color(p.text))
            .child(text(why.clone()).key("why").font(BODY).color(p.muted).wrap()),
        Load::Loading | Load::Idle => col()
            .key("auto-jb-loading")
            .w_full()
            .py(24.0)
            .child(text(t!("rune.settings.autoJb.loading").to_owned()).font(BODY).color(p.muted)),
    }
}

pub fn view<H: SettingsHost + PopupHost + 'static>(s: &H, p: &Pal) -> El {
    page_with(
        p,
        "settings-auto-jb-page",
        header(p, t!("settings.autoJb.title"), t!("settings.autoJb.description")),
        body::<H>(s, p),
        true,
    )
}
