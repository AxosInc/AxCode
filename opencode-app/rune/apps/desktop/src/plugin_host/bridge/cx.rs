#![allow(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use crate::App;

pub use opencode_plugin_runtime::ui_nodes::{rendering, rendering_as};

thread_local! {
    static APP: Cell<*const App> = const { Cell::new(std::ptr::null()) };
    static READS: RefCell<Option<Vec<Dep>>> = const { RefCell::new(None) };
}

pub fn enter<R>(app: &App, f: impl FnOnce() -> R) -> R {
    struct Restore(*const App);
    impl Drop for Restore {
        fn drop(&mut self) {
            APP.set(self.0);
        }
    }
    let _restore = Restore(APP.replace(std::ptr::from_ref(app)));
    f()
}

pub fn with_app<R>(f: impl FnOnce(&App) -> R) -> Option<R> {
    let p = APP.get();
    if p.is_null() {
        return None;
    }
    let app = unsafe { &*p };
    Some(f(app))
}

pub enum Request {
    OpenPanel {
        panel: String,
        session: Option<String>,
        instance: Option<String>,
        background: bool,
        mode: Option<opencode_plugin_spec::OpenPanelMode>,
        instant: bool,
    },
    TogglePanel { panel: String, session: Option<String>, instance: Option<String>, instant: bool },
    ClosePanel { panel: String, instance: Option<String> },
    HidePanel { panel: String, session: Option<String>, instance: Option<String>, instant: bool },
    ResizeSide(f32),
    LayoutScroll { key: String, offset: f64 },
    OpenPopover { id: String, anchor: String, trigger: Option<String>, side: rune::Side, align: rune::Align, gap: f32, data: rune_psychoscript::Data, toggle: bool },
    ClosePopover,
    Focus(String),
    Flyout(crate::plugin_host::FlyoutEvent),
    OpenDialog { id: String, data: rune_psychoscript::Data },
    DrawerView { title: String, data: rune_psychoscript::Data },
    CloseDialog,
    Toast { variant: String, title: String, description: String, reveal: Option<(String, String)>, persistent: bool, buttons: Vec<crate::status_toast::PluginButton>, handle: u64 },
    DismissToast(u64),
    UpdateToast { handle: u64, variant: String, title: String, description: String, reveal: Option<(String, String)>, persistent: bool, buttons: Vec<crate::status_toast::PluginButton> },
    OpenIn { app: String, path: String },
    OpenSettings(Option<String>),
    NewDraft { directory: String, prompt: String },
    OpenDraft { server: Option<String>, directory: String, prompt: String },
    OpenProject { server: String, title: String },
    RunCommand { id: String, input: Option<String> },
    OpenLink { href: String, tool_sid: Option<Option<String>>, in_tool: bool },
    OpenExternal(String),
    Reveal(String),
    CopyText(String),
    ReadClipboardImage { done: rune_psychoscript::Completer },
    Notify(crate::plugin_host::services::notifications::NotifyRequest),
    Menu { anchor: crate::popup::PopupAnchor, menu: crate::popup::Menu, done: rune_psychoscript::Completer },
    PickFile { options: rune::FileDialogOptions, multiple: bool, done: rune_psychoscript::Completer },
    PickDirectory { options: rune::FileDialogOptions, done: rune_psychoscript::Completer },
    SaveFileAs { options: rune::FileDialogOptions, bytes: Vec<u8>, done: rune_psychoscript::Completer },
    EditorChanged(usize),
    Dev { name: String, value: rune_psychoscript::Data },
    ServersChanged,
    SetModelBadges { vm: u64, badges: std::collections::HashMap<String, (String, bool, Option<f64>)> },
    SetGoUsage { vm: u64, go: Option<session_view::pickers::GoUsage> },
    OpenTab { server: opencode_kit::servers::ServerKey, session_id: Option<String>, draft_id: Option<String>, directory: Option<String>, focus: bool },
    FocusTab(String),
    CloseTab(String),
    MoveTab { tab_id: String, index: i64 },
    PromptDialog(crate::plugin_host::ui::prompt_dialog::PromptDialogRequest),
    Embed(crate::plugin_host::native::embeds::EmbedAction),
    Window(crate::plugin_host::aux_windows::WindowAction),
    ScrollToMessage { session_id: String, message_id: String, highlight: bool },
    Announce { message: String, assertive: bool },
    ComposerGhostText { vm: u64, text: Option<String>, kind: opencode_plugin_spec::GhostTextKind },
    ComposerAttachFile { id: String, spec: crate::plugin_host::services::composer_state::ComposerFileAttachmentSpec },
    ComposerAttachNote { id: String, spec: crate::plugin_host::services::composer_state::ComposerNoteAttachmentSpec },
    ComposerUpdateAttachment { id: String, patch: crate::plugin_host::services::composer_state::ComposerAttachmentPatch },
    ComposerDetachAttachment { id: String },
    ComposerSendAttachment { id: String },
    CommentAdd { sid: String, id: String, spec: crate::plugin_host::services::comments::DraftCommentSpec },
    CommentUpdate { sid: String, id: String, comment: String },
    CommentRemove { sid: String, id: String },
    CommentSetFocused { sid: String, id: Option<String> },
    CustomDiffFlush,
    CustomDiffFocus { id: u64, path: String },
    CustomDiffClose(u64),
    Redraw,
}

pub fn ask(plugin: &Rc<str>, request: Request) {
    with_app(|app| app.plugins.pending_requests.borrow_mut().push((plugin.clone(), request)));
}

pub fn ask_in(app: &mut App, plugin: &Rc<str>, request: Request) {
    app.plugins.pending_requests.borrow_mut().push((plugin.clone(), request));
}

pub fn take_asked(app: &mut App) -> Vec<(Rc<str>, Request)> {
    std::mem::take(&mut *app.plugins.pending_requests.borrow_mut())
}

pub fn cancel_plugin_requests(app: &mut App, plugin: &str, only_prompts: bool) {
    let mut queue = app.plugins.pending_requests.borrow_mut();
    let drained = std::mem::take(&mut *queue);
    for (owner, req) in drained {
        let drop_it = owner.as_ref() == plugin
            && (!only_prompts || matches!(req, Request::PromptDialog(_)));
        if drop_it {
            match req {
                Request::PromptDialog(dialog_req) => dialog_req.cancel(),
                Request::SaveFileAs { done, .. } => done.complete(rune_psychoscript::Data::Bool(false)),
                _ => {}
            }
        } else {
            queue.push((owner, req));
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Dep {
    Session(String),
    Routed,
    Sessions,
    Model(String, String),
    Models,
    Resource(Rc<str>, String),
    Store(Rc<str>, Rc<str>),
    MemoryStore(Rc<str>, Rc<str>),
    Editor(Rc<str>, usize),
    Popover(Rc<str>, String),
    Flyout(Rc<str>),
    Dialog(Rc<str>, String),
    AnyDialog,
    Panel(Rc<str>, String),
    SideWidth,
    StoredPanels(String),
    LayoutScroll(Rc<str>, String),
    SplitPane(String),
    Narrow,
    Locale,
    ReducedMotion,
    HostWindowCount,
    Tooltip(String),
    Now,
    Server,
    Servers,
    Contract(String),
    Dev(String),
    Console,
    Diff(String),
    DiffMode,
    DiffTotals(String),
    DiffTree(String),
    DiffMeta(String),
    NarrowReview(String),
    Files(String),
    FilesMissing(String, String),
    FilesTree(String),
    FilesDoc(String, String),
    Terminals(String),
    TerminalScreen(String),
    Sidebar,
    Plugin(Rc<str>),
    Office(u64),
    Updater,
    Browser,
    EmbedEngine,
    Embed(Rc<str>, String),
    AuxWindow(Rc<str>, String),
    AuxWindows(Rc<str>),
    Image(Rc<str>, u32),
    Video(Rc<str>, String),
    VideoHandle(Rc<str>, u32),
    VideoControls(Rc<str>, u32),
    Composer,
    ComposerText,
    Tabs,
    PeerSessions(opencode_kit::servers::ServerKey),
    AllSessions,
    TimelineTurns(String),
    TimelineActive,
    ComposerFocus,
    Comments(String),
    CustomDiff(u64),
}

pub fn read(dep: Dep) {
    READS.with_borrow_mut(|r| {
        if let Some(r) = r
            && !r.contains(&dep)
        {
            r.push(dep);
        }
    });
}

pub fn recording<R>(f: impl FnOnce() -> R) -> (R, Vec<Dep>) {
    struct Restore(Option<Vec<Dep>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            READS.set(self.0.take());
        }
    }
    let mut restore = Restore(READS.replace(Some(Vec::new())));
    let out = f();
    let reads = READS.replace(restore.0.take()).unwrap_or_default();
    std::mem::forget(restore);
    (out, reads)
}

pub(crate) struct Answer {
    asked: (Option<u64>, u64, u64),
    reads: Vec<Dep>,
    read: u64,
    value: rune_psychoscript::Data,
}

pub fn answer(app: &App, asked: (Option<u64>, u64, u64), key: String, ask: impl FnOnce() -> rune_psychoscript::Data) -> rune_psychoscript::Data {
    let hit = app.plugins.command_answers.borrow().get(&key).filter(|a| a.asked == asked && stamp(app, &a.reads) == a.read).map(|a| a.value.clone());
    if let Some(value) = hit {
        return value;
    }
    let (value, reads) = recording(|| enter(app, ask));
    let read = stamp(app, &reads);
    app.plugins.command_answers.borrow_mut().insert(key, Answer { asked, reads, read, value: value.clone() });
    value
}

pub fn stamp(app: &App, deps: &[Dep]) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    for dep in deps {
        crate::plugin_host::services::dep_version(app, dep).hash(&mut h);
    }
    h.finish()
}