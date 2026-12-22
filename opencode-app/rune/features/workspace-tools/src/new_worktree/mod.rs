
mod typeahead;

use std::collections::{HashMap, HashSet};

use opencode_kit::client::{Prompt, Request, Write};
use opencode_kit::model::{Project, project_git, project_sandboxes, set_project_sandboxes};
use opencode_kit::path;
use opencode_search::query::{Highlight, HighlightEvent};
use opencode_ui::focus::FocusExt as _;
use opencode_ui::keymap::Bind;
use rune::{Align, Color, El, Key, KeyEvent, Side, TextEdit, Transition, Tx, col, el, icon, row, text};
use rune_theme_opencode::icons as ic;
use opencode_ui::palette::{Elevate as _, Pal};
use opencode_ui::style::UI;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DraftWorktree {
    #[default]
    Default,
    New,
    LastUsed,
}

pub trait NewWorktreeHost {
    fn new_worktree(&self) -> &NewWorktree;
    fn new_worktree_mut(&mut self) -> &mut NewWorktree;

    fn draft_id(&self) -> Option<&str>;
    fn draft_dir(&self) -> &str;
    fn set_draft_dir(&mut self, directory: String);
    fn draft_project(&self) -> Option<&Project>;

    fn projects(&self) -> &[Project];
    fn project(&self, id: &str) -> Option<&Project>;
    fn project_at(&self, dir: &str) -> Option<&Project>;
    fn touch_project(&mut self, id: &str);

    fn checkout_branch(&self, _dir: &str) -> Option<&str> { None }
    fn settings_open(&self) -> bool { false }
    fn project_switcher_open(&self) -> bool { false }
    fn is_stage(&self) -> bool { false }

    fn set_composer_focused(&mut self, focused: bool);
    fn open_git_location(&mut self, base: bool, tx: &mut Tx);
    fn mark_worktree_onboarding_used(&mut self) {}
    fn invalidate_session_search(&mut self) {}

    fn draft_worktree(&self) -> DraftWorktree { DraftWorktree::Default }
    fn last_used_destination(&self, _project_id: &str) -> Option<&str> { None }
    fn set_last_used_destination(&mut self, _project_id: String, _place: &str) {}

    fn send_request(&self, req: Request);
}

#[derive(Default)]
pub struct NewWorktree {
    drafts: HashMap<String, Option<String>>,
    listed: HashMap<String, Vec<String>>,
    managed: HashMap<String, Vec<String>>,
    existing: HashMap<String, String>,
    refreshed: HashSet<String>,
    pub picker: BranchPicker,
}

impl NewWorktree {
    pub fn is_listed(&self, project: &str) -> bool {
        self.listed.contains_key(project)
    }

    pub fn mark_refreshed(&mut self, key: String) -> bool {
        self.refreshed.insert(key)
    }

    pub fn forget_refreshed(&mut self, server_prefix: &str) {
        self.refreshed.retain(|k| !k.starts_with(server_prefix));
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Place {
    Checkout,
    New,
    Existing(String),
}

#[derive(Default)]
pub struct BranchPicker {
    popover: Popover,
    pub search: TextEdit,
    directory: String,
    listed: Option<Vec<String>>,
    typeahead: typeahead::Typeahead,
    active: Highlight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Popover {
    #[default]
    Closed,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Close {
    Keys,
    Outside,
}

impl BranchPicker {
    pub fn is_open(&self) -> bool {
        self.popover == Popover::Open
    }

    fn rows(&self) -> (Vec<String>, bool) {
        (self.typeahead.shown.clone(), self.typeahead.stale)
    }
}

const TRIGGER: &str = "location-branch";
const CHECKOUT: &str = "\0checkout";

pub fn draft_creates(host: &dyn NewWorktreeHost) -> bool {
    host.draft_id().is_some_and(|id| host.new_worktree().drafts.contains_key(id))
}

pub fn draft_base(host: &dyn NewWorktreeHost) -> Option<&str> {
    let id = host.draft_id()?;
    host.new_worktree().drafts.get(id)?.as_deref()
}

pub fn set_draft_base(host: &mut dyn NewWorktreeHost, base: Option<String>) {
    let Some(id) = host.draft_id().map(str::to_owned) else { return };
    if let Some(selected) = host.new_worktree_mut().drafts.get_mut(&id) {
        *selected = base;
    }
}

pub fn choose_new_worktree(host: &mut dyn NewWorktreeHost, project: &str, directory: String) {
    host.set_draft_dir(directory);
    host.mark_worktree_onboarding_used();
    if let Some(id) = host.draft_id().map(str::to_owned) {
        host.new_worktree_mut().drafts.insert(id, None);
    }
    let dir = host.draft_dir().to_owned();
    note_destination(host, &dir, "workspace");
    host.touch_project(project);
}

pub fn draft_location_key(host: &mut dyn NewWorktreeHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if host.draft_id().is_none() || host.settings_open() || host.project_switcher_open() {
        return false;
    }
    let Some(project) = host.draft_project().filter(|p| project_git(&p.id)).map(|p| (p.id.clone(), p.directory.clone())) else {
        return false;
    };
    let base = Bind::BranchChoose.matches_tx(ev, tx);
    if base || Bind::LocationSelect.matches_tx(ev, tx) {
        host.open_git_location(base, tx);
        return true;
    }
    if Bind::LocationCycle.matches_tx(ev, tx) {
        tx.instant();
        cycle_location(host, &project.0, project.1);
        return true;
    }
    false
}

fn cycle_location(host: &mut dyn NewWorktreeHost, project: &str, root: String) {
    let place = draft_place(host, project, &root);
    if let Place::Existing(dir) = &place {
        note_existing_worktree(host, project, dir.clone());
    }
    let existing = host
        .new_worktree()
        .existing
        .get(project)
        .filter(|d| project_worktrees(host, project, &root).iter().any(|w| path::trim(w) == path::trim(d)))
        .cloned();
    if host.new_worktree().picker.is_open() {
        let picker = &mut host.new_worktree_mut().picker;
        picker.popover = Popover::Closed;
        picker.search.focused = false;
    }
    match (place, existing) {
        (Place::Checkout, _) => choose_new_worktree(host, project, root),
        (Place::New, Some(dir)) => host.set_draft_dir(dir),
        (Place::New, None) | (Place::Existing(_), _) => host.set_draft_dir(root),
    }
}

fn draft_place(host: &dyn NewWorktreeHost, project: &str, root: &str) -> Place {
    let dir = host.draft_dir();
    if draft_creates(host) {
        return Place::New;
    }
    if project_worktrees(host, project, root).iter().any(|w| path::trim(w) == path::trim(dir)) {
        return Place::Existing(dir.to_owned());
    }
    Place::Checkout
}

pub fn note_existing_worktree(host: &mut dyn NewWorktreeHost, project: &str, dir: String) {
    host.new_worktree_mut().existing.insert(project.to_owned(), dir);
}

pub fn note_destination(host: &mut dyn NewWorktreeHost, dir: &str, place: &str) {
    let Some(id) = host.project_at(dir).map(|p| p.id.clone()) else { return };
    if host.last_used_destination(&id) != Some(place) {
        host.set_last_used_destination(id, place);
    }
}

pub fn apply_default_destination(host: &mut dyn NewWorktreeHost) {
    let Some(id) = host.draft_id().map(str::to_owned) else { return };
    let dir = host.draft_dir().to_owned();
    let Some(project_id) = host.project_at(&dir).map(|p| p.id.clone()) else { return };
    let new = match host.draft_worktree() {
        DraftWorktree::New => true,
        DraftWorktree::Default => false,
        DraftWorktree::LastUsed => host.last_used_destination(&project_id) == Some("workspace"),
    };
    if new {
        host.new_worktree_mut().drafts.insert(id, None);
    }
}

pub fn forget_new_worktree(host: &mut dyn NewWorktreeHost) {
    if let Some(id) = host.draft_id().map(str::to_owned) {
        host.new_worktree_mut().drafts.remove(&id);
    }
}

pub fn start_write(host: &dyn NewWorktreeHost, session: String, prompt: Prompt) -> Write {
    match host.draft_project().filter(|_| draft_creates(host)) {
        Some(project) => Write::StartInNewWorktree {
            session,
            project: project.id.clone(),
            from: project.directory.clone(),
            branch: draft_base(host).map(str::to_owned),
            prompt,
        },
        None => Write::StartAs { session, directory: host.draft_dir().to_owned(), prompt },
    }
}

pub fn project_worktrees(host: &dyn NewWorktreeHost, project: &str, root: &str) -> Vec<String> {
    let listed = host.new_worktree().listed.get(project).cloned().unwrap_or_default();
    let mut out: Vec<String> = Vec::new();
    for dir in listed.into_iter().chain(project_sandboxes(project)) {
        if !path::same(path::trim(&dir), path::trim(root)) && !out.iter().any(|d| path::same(path::trim(d), path::trim(&dir))) {
            out.push(dir);
        }
    }
    out
}

pub fn managed_worktrees(host: &dyn NewWorktreeHost, project: &str) -> Vec<String> {
    host.new_worktree().managed.get(project).cloned().unwrap_or_default()
}

pub fn has_worktree_at(host: &dyn NewWorktreeHost, project: &Project, dir: &str) -> bool {
    let root = path::trim(&project.directory);
    let dir = path::trim(dir.trim());
    let matches = |s: &String| path::same(path::trim(s.trim()), dir) && !path::same(path::trim(s.trim()), root);
    host.new_worktree().listed.get(&project.id).is_some_and(|dirs| dirs.iter().any(matches))
        || project_sandboxes(&project.id).iter().any(matches)
}

pub fn list_worktrees(host: &dyn NewWorktreeHost, project: &str) {
    let Some(root) = host.project(project).map(|p| p.directory.clone()) else { return };
    host.send_request(Request::Worktrees { project: project.to_owned(), root });
}

pub fn list_unlisted_worktrees(host: &dyn NewWorktreeHost) {
    for p in host.projects().iter().filter(|p| project_git(&p.id) && !host.new_worktree().listed.contains_key(&p.id)) {
        list_worktrees(host, &p.id);
    }
}

pub fn worktrees_listed(host: &mut dyn NewWorktreeHost, project: String, directories: Vec<String>, managed: Vec<String>) {
    set_project_sandboxes(&project, directories.clone());
    host.new_worktree_mut().managed.insert(project.clone(), managed);
    host.new_worktree_mut().listed.insert(project, directories);
    host.invalidate_session_search();
}

pub fn worktree_updated(host: &dyn NewWorktreeHost, project: &str) {
    list_worktrees(host, project);
    host.send_request(Request::Projects);
}

pub fn branches_listed(host: &mut dyn NewWorktreeHost, directory: &str, search: &str, branches: Option<Vec<String>>) -> bool {
    let picker = &mut host.new_worktree_mut().picker;
    if directory != picker.directory {
        return false;
    }
    picker.typeahead.step(typeahead::Event::Answered { query: search, items: branches.clone() });
    if search.is_empty() && let Some(list) = branches {
        picker.typeahead.step(typeahead::Event::Synced(&list));
        picker.listed = Some(list);
    }
    let keys: Vec<&str> = picker.typeahead.shown.iter().map(String::as_str).collect();
    picker.active.step(HighlightEvent::Rows(&keys));
    picker.is_open()
}

pub fn open_branch_picker(host: &mut dyn NewWorktreeHost, tx: &mut Tx) {
    tx.instant();
    let directory = host.draft_dir().to_owned();
    let (initial, effects) = {
        let picker = &mut host.new_worktree_mut().picker;
        if picker.directory != directory {
            picker.listed = None;
            picker.directory = directory;
        }
        picker.popover = Popover::Open;
        picker.search = TextEdit::new("");
        picker.search.focused = true;
        picker.active.clear();
        let initial = picker.listed.clone();
        let effects = picker.typeahead.step(typeahead::Event::Opened { initial: initial.as_deref(), failed: false, now: tx.clock() });
        (initial, effects)
    };
    host.set_composer_focused(false);
    branch_effects(host, effects, tx);
    if initial.is_some() {
        ask_branches(host, String::new());
    }
}

pub fn close_branch_picker(host: &mut dyn NewWorktreeHost, tx: &mut Tx) {
    close_branch_picker_for(host, Close::Keys, tx);
}

fn close_branch_picker_for(host: &mut dyn NewWorktreeHost, why: Close, tx: &mut Tx) {
    tx.instant();
    {
        let picker = &mut host.new_worktree_mut().picker;
        picker.popover = Popover::Closed;
        picker.search.focused = false;
    }
    if why == Close::Keys && !host.is_stage() {
        host.set_composer_focused(true);
    }
}

pub fn poll_branch_picker(host: &mut dyn NewWorktreeHost, now: f64, tx: &mut Tx) -> bool {
    if !host.new_worktree().picker.typeahead.pending() {
        return false;
    }
    let (before, effects, after) = {
        let ta = &mut host.new_worktree_mut().picker.typeahead;
        let before = ta.phase.clone();
        let effects = ta.step(typeahead::Event::Tick { now });
        (before, effects, ta.phase.clone())
    };
    branch_effects(host, effects, tx);
    before != after
}

fn branch_effects(host: &dyn NewWorktreeHost, effects: rune::machine::Effects<typeahead::Effect>, tx: &mut Tx) {
    for effect in effects {
        match effect {
            typeahead::Effect::WakeAt(due) => tx.wake_at(due),
            typeahead::Effect::Request(query) => ask_branches(host, query),
        }
    }
}

fn ask_branches(host: &dyn NewWorktreeHost, search: String) {
    host.send_request(Request::Branches { directory: host.new_worktree().picker.directory.clone(), search });
}

fn branch_rows(host: &dyn NewWorktreeHost) -> Vec<String> {
    let picker = &host.new_worktree().picker;
    let mut rows = picker.rows().0;
    if picker.search.text.is_empty() {
        rows.insert(0, CHECKOUT.to_owned());
    }
    rows
}

fn active_branch(host: &dyn NewWorktreeHost, rows: &[String]) -> Option<String> {
    host.new_worktree().picker.active.resolve(rows.iter().map(String::as_str))
}

fn choose_branch(host: &mut dyn NewWorktreeHost, branch: String, tx: &mut Tx) {
    if branch == CHECKOUT {
        if let Some(dir) = host.draft_project().map(|p| p.directory.clone()) {
            host.set_draft_dir(dir);
        }
    } else if let Some(id) = host.draft_id().map(str::to_owned) {
        host.new_worktree_mut().drafts.insert(id, Some(branch));
    }
    close_branch_picker(host, tx);
}

fn branch_picker_key(host: &mut dyn NewWorktreeHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let rows = branch_rows(host);
    let at = active_branch(host, &rows).and_then(|a| rows.iter().position(|r| *r == a));
    let step = |d: isize| at.map_or(0, |i| (i as isize + d).rem_euclid(rows.len().max(1) as isize) as usize);
    match ev.key {
        Key::Escape => close_branch_picker(host, tx),
        Key::Down | Key::Up if !rows.is_empty() => {
            tx.instant();
            let i = step(if ev.key == Key::Down { 1 } else { -1 });
            tx.scroll_into_view_in("branch-picker-scroll", format!("branch-{}", rows[i]));
            host.new_worktree_mut().picker.active.set(rows[i].clone());
        }
        Key::Enter => {
            if let Some(i) = at.filter(|&i| rows[i] == CHECKOUT || !host.new_worktree().picker.typeahead.stale) {
                choose_branch(host, rows[i].clone(), tx);
            }
        }
        _ => return false,
    }
    true
}

fn branch_search_changed(host: &mut dyn NewWorktreeHost, tx: &mut Tx) {
    tx.instant();
    let effects = {
        let picker = &mut host.new_worktree_mut().picker;
        let input = picker.search.text.clone();
        let effects = picker.typeahead.step(typeahead::Event::Input { input: &input, now: tx.clock() });
        let keys: Vec<&str> = picker.typeahead.shown.iter().map(String::as_str).collect();
        picker.active.step(HighlightEvent::Rows(&keys));
        effects
    };
    branch_effects(host, effects, tx);
}

fn toggle_branch_picker(host: &mut dyn NewWorktreeHost, tx: &mut Tx) {
    if host.new_worktree().picker.is_open() {
        close_branch_picker(host, tx);
    } else {
        open_branch_picker(host, tx);
    }
}

fn clear_branch_search(host: &mut dyn NewWorktreeHost, tx: &mut Tx) {
    let picker = &mut host.new_worktree_mut().picker;
    picker.search = TextEdit::new("");
    picker.search.focused = true;
    branch_search_changed(host, tx);
}

fn hover_branch(host: &mut dyn NewWorktreeHost, branch: &str, inside: bool, tx: &mut Tx) {
    if inside {
        tx.instant();
        host.new_worktree_mut().picker.active.step(HighlightEvent::Pointer(branch.to_owned()));
    }
}

fn close_branch_picker_outside(host: &mut dyn NewWorktreeHost, tx: &mut Tx) {
    close_branch_picker_for(host, Close::Outside, tx);
}

fn trigger_shell(host: &dyn NewWorktreeHost, p: &Pal, current: &str) -> El {
    let open = host.new_worktree().picker.is_open();
    let branch = draft_base(host).unwrap_or(current);
    let el = row()
        .key(TRIGGER).role("button").label_static(opencode_i18n::t!("rune.branch.choose")).expanded(open)
        .focus_inset(p)
        .hover_group().h(28.0).max_w(220.0).shrink().min_w(0.0).px(6.0).gap(6.0).center_y().radius(4.0)
        .fill(if open { p.pressed } else { Color::TRANSPARENT })
        .hover(if open { Color::TRANSPARENT } else { p.hover })
        .child(icon(&ic::BRANCH_OUT, 16.0).color(p.icon_muted))
        .child(text(opencode_i18n::t!("session.new.workspace.fromBranch", branch = branch)).font(UI).color(if open { p.text } else { p.muted }).group_color(p.text).truncate_fade())
        .child(icon(&ic::CHEVRON_DOWN, 14.0).ml(-2.0).color(p.icon_muted));
    if open {
        return el;
    }
    el.help(opencode_i18n::t!("session.location.worktree")).help_keys(Bind::LocationSelect.keycaps())
        .help_row(opencode_i18n::t!("command.session.branch.choose")).help_keys(Bind::BranchChoose.keycaps())
}

pub fn trigger<H: NewWorktreeHost + 'static>(s: &H, p: &Pal, current: &str) -> El {
    trigger_shell(s, p, current).on_press_tx(|s: &mut H, tx: &mut Tx| toggle_branch_picker(s, tx))
}

fn picker_input_shell(edit: &TextEdit, p: &Pal) -> El {
    opencode_ui::style::field(edit, UI)
        .key("branch-picker-input").single_line().grow(1.0).shrink().min_w(0.0).color(p.text)
        .placeholder(opencode_i18n::t!("session.new.workspace.branch.search.placeholder"), p.faint)
        .caret(p.text, p.selection).selection_style(p.field_selection)
}

fn picker_clear_shell(p: &Pal) -> El {
    el().key("branch-picker-clear").role("button").label_static(opencode_i18n::t!("ui.list.clearFilter"))
        .size(20.0, 20.0).radius(4.0).center().focus_inset(p).hover(p.hover)
        .child(icon(&ic::CIRCLE_XMARK, 14.0).color(p.icon_faint))
}

fn picker_row_shell(p: &Pal, b: &str, active: Option<&str>, stale: bool, selected: Option<&str>, checkout_branch: &str) -> El {
    let checkout = b == CHECKOUT;
    let title = if checkout { opencode_i18n::t!("session.new.workspace.useMainCheckout") } else { b };
    row()
        .key(format!("branch-{b}")).role("option").label(title.to_owned())
        .w_full().h(28.0).px(8.0).gap(8.0).center_y().radius(4.0)
        .fill(if active == Some(b) { p.hover } else { Color::TRANSPARENT })
        .opacity(if stale { 0.5 } else { 1.0 })
        .child(if checkout { text(title.to_owned()).font(UI).color(p.text).truncate() }
            else { text(title.to_owned()).font(UI).color(p.text).shrink().min_w(0.0).truncate() })
        .children(checkout.then(|| text(checkout_branch.to_owned()).font(UI).color(p.muted).shrink().min_w(0.0).truncate()))
        .child(rune::spacer())
        .children((selected == Some(b)).then(|| icon(&ic::CHECK, 14.0).color(p.icon_muted)))
}

pub fn picker<H: NewWorktreeHost + 'static>(s: &H, p: &Pal) -> Option<[El; 2]> {
    let host: &dyn NewWorktreeHost = s;
    if !host.new_worktree().picker.is_open() || host.draft_id().is_none() {
        return None;
    }
    let picker = &host.new_worktree().picker;
    let rows = branch_rows(host);
    let stale = picker.typeahead.stale;
    let active = active_branch(host, &rows);
    let checkout_branch = host.checkout_branch(host.draft_dir()).unwrap_or("");
    let selected = draft_base(host).map(str::to_owned).or_else(|| host.checkout_branch(host.draft_dir()).map(str::to_owned));
    let search = row()
        .key("branch-picker-search").h(32.0).pl(12.0).pr(8.0).gap(8.0).center_y()
        .child(icon(&ic::MAGNIFYING_GLASS, 14.0).color(p.icon_muted))
        .child(
            picker_input_shell(&picker.search, p)
                .on_edit(|s: &mut H| &mut s.new_worktree_mut().picker.search)
                .on_input_change(|s: &mut H, tx: &mut Tx| branch_search_changed(s, tx))
                .on_input_key(|s: &mut H, ev, tx| branch_picker_key(s, ev, tx)),
        )
        .children((!picker.search.text.is_empty()).then(|| picker_clear_shell(p).on_press_tx(|s: &mut H, tx: &mut Tx| clear_branch_search(s, tx))));
    let mut list = col().key("branch-picker-rows").w_full().padding(4.0);
    let list_h = 8.0 + if rows.is_empty() { 36.0 } else { 28.0 * rows.len() as f32 };
    if rows.is_empty() {
        let words = if picker.typeahead.failed() { opencode_i18n::t!("rune.branch.loadFailed") } else { opencode_i18n::t!("palette.empty") };
        list = list.child(row().key("branch-picker-empty").h(36.0).mx(4.0).px(8.0).py(4.0).center_y().child(text(words).font(UI).color(p.faint)));
    }
    for b in &rows {
        let (pick, hover) = (b.clone(), b.clone());
        list = list.child(
            picker_row_shell(p, b, active.as_deref(), stale, selected.as_deref(), checkout_branch)
                .on_hover_change(move |s: &mut H, inside, tx: &mut Tx| hover_branch(s, &hover, inside, tx))
                .on_press_tx(move |s: &mut H, tx: &mut Tx| choose_branch(s, pick.clone(), tx)),
        );
    }
    let surface = col()
        .key("branch-picker").role("dialog").label_static(opencode_i18n::t!("rune.branch.choose"))
        .w(243.0).radius(8.0).fill(p.layer1).elevate(p.floating).clip_soft(0.0)
        .transition(Transition::none()).motion(rune::Spring::NONE)
        .on_press(|_: &mut H| {})
        .child(search)
        .child(el().key("branch-picker-divider").h(0.5).w_full().fill(p.border))
        .child(opencode_ui::scroller::scroller("branch-picker-scroll").bar(opencode_ui::scroller::Bar::MenuScroll).build::<H>(p, col().w_full().h(list_h.min(224.0)), list));
    let scrim = el()
        .key("branch-picker-scrim").absolute(0.0, 0.0).w_full().h_full().transition(Transition::none())
        .on_background_press_tx(|s: &mut H, tx: &mut Tx| close_branch_picker_outside(s, tx));
    Some([scrim, surface.anchored_fit(TRIGGER.to_owned(), Side::Bottom, Align::Start, 4.0)])
}