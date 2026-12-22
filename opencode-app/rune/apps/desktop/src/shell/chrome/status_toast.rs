
pub use opencode_ui::toast::{
    ActionMeta, ComposerClearance, DURATION, FailureNotice, ToastButton, ToastHost, dismiss,
    dismiss_id, fail, fail_details, from_server, hotkey, key, noted, plain, poll, say, show,
    succeed, uploads_shown, view, visibility, waiting, write_title,
};

use std::path::Path;

use rune::{El, LiveRegion, Tx};

use crate::App;
use crate::palette::Pal;
use crate::rewind::UndoRewind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeButton {
    OpenSkippedSession,
    ExportLogs,
}

#[derive(Clone)]
pub struct PluginButton {
    pub label: String,
    pub secondary: bool,
    pub plugin: std::rc::Rc<str>,
    pub run: Option<rune_psychoscript::JsFn>,
    pub url: Option<String>,
}

impl std::fmt::Debug for PluginButton {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginButton")
            .field("label", &self.label)
            .field("secondary", &self.secondary)
            .field("plugin", &self.plugin)
            .field("run", &self.run.as_ref().map(|_| "<JsFn>"))
            .field("url", &self.url)
            .finish()
    }
}

#[derive(Clone, Debug)]
pub enum DesktopToastAction {
    UndoRewind(UndoRewind),
    Undo,
    Tip(crate::tips::queue::Tip),
    Native(NativeButton),
    Plugin(PluginButton),
}

pub type StatusToast = opencode_ui::toast::StatusToast<DesktopToastAction>;
pub type Entry = opencode_ui::toast::Entry<DesktopToastAction>;
pub type ToastAction = opencode_ui::toast::ToastAction<DesktopToastAction>;

impl ToastHost for App {
    type CustomAction = DesktopToastAction;

    fn toast(&self) -> &StatusToast {
        &self.toast
    }

    fn toast_mut(&mut self) -> &mut StatusToast {
        &mut self.toast
    }

    fn clock(&self) -> f64 {
        *self.clock
    }

    fn reduced_motion(&self) -> bool {
        *self.appearance_state.reduced_motion
    }

    fn viewport_width(&self) -> f32 {
        self.layout.narrow.width()
    }

    fn composer_clearance(&self) -> ComposerClearance {
        if self.settings_open() {
            return ComposerClearance::None;
        }
        match &*self.route {
            crate::Route::Session { .. }
                if !self.narrow() || self.narrow_view() == crate::narrow::machine::CONVERSATION =>
            {
                ComposerClearance::Session
            }
            crate::Route::Draft(_) => ComposerClearance::Draft,
            _ => ComposerClearance::None,
        }
    }

    fn set_status(&mut self, status: String) {
        *self.diag.status = status;
    }

    fn announce(&mut self, words: String, region: LiveRegion) {
        self.kernel.slots.get_mut(&crate::speech::SPEECH).say(words, region);
    }

    fn announce_urgent(&mut self) {
        self.kernel.slots.get_mut(&crate::speech::SPEECH).urgent();
    }

    fn on_focus_taken(&mut self) {
        self.composer.focused = false;
    }

    fn has_uploads(&self) -> bool {
        !self.composer_ext.attach.uploads.is_empty()
    }

    fn uploads_card(&self, p: &Pal, content_shows: bool) -> Option<El> {
        Some(crate::attachments::toast::card(self, p, content_shows))
    }

    fn custom_action_meta(&self, action: &DesktopToastAction) -> ActionMeta {
        match action {
            DesktopToastAction::UndoRewind(_) | DesktopToastAction::Undo => ActionMeta {
                key: "toast-undo",
                label: opencode_i18n::t!("session.rewind.toast.undo").to_owned(),
                dedup: "undo".to_owned(),
            },
            DesktopToastAction::Tip(tip) => ActionMeta {
                key: "toast-tip-install",
                label: tip.install().to_owned(),
                dedup: tip.install().to_owned(),
            },
            DesktopToastAction::Native(_) | DesktopToastAction::Plugin(_) => {
                ActionMeta { key: "toast-action", label: String::new(), dedup: String::new() }
            }
        }
    }

    fn custom_action_blocks_escape(&self, action: &DesktopToastAction) -> bool {
        matches!(action, DesktopToastAction::Tip(_))
    }

    fn on_custom_action(&mut self, id: u64, action: DesktopToastAction, tx: &mut Tx) {
        match action {
            DesktopToastAction::Undo => {
                crate::undo::pressed(self, id, tx);
                dismiss_id(self, id);
            }
            DesktopToastAction::UndoRewind(undo) => {
                dismiss_id(self, id);
                self.undo_rewind(undo, tx);
            }
            DesktopToastAction::Tip(tip) => {
                dismiss_id(self, id);
                crate::tips::installed(self, id, tip, tx);
            }
            DesktopToastAction::Native(button) => match button {
                NativeButton::OpenSkippedSession => crate::crash_notice::open_anyway(self, id, tx),
                NativeButton::ExportLogs => self.export_logs(),
            },
            DesktopToastAction::Plugin(b) => {
                dismiss_id(self, id);
                if let Some(url) = &b.url {
                    let trimmed = url.trim();
                    let is_http = trimmed.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("http://"))
                        || trimmed.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://"));
                    if browser_policy::is_safe_os_external_url(trimmed) {
                        if !is_http || self.external_url_allowed_for_session(self.active_session_id(), trimmed) {
                            crate::open_in::open_external(tx, trimmed);
                        }
                    } else if browser_policy::classify_app_link(trimmed, browser_policy::AppSchemeSource::Conversation).is_some() {
                        tx.copy(trimmed.to_owned());
                        say(self, opencode_i18n::t!("common.copied").to_owned(), String::new());
                    }
                }
                let Some(run) = &b.run else { return };
                let Some(index) = self.plugins.running().find(|(_, pl)| pl.half.id == b.plugin).map(|(i, _)| i) else {
                    return;
                };
                crate::plugin_host::commands::spawn(self, index, run, &[], tx);
            }
        }
    }

    fn on_dismissed(&mut self, id: u64, tx: &mut Tx) {
        crate::tips::dismissed(self, id, tx);
    }

    fn on_closed(&mut self, id: u64) {
        crate::undo::toast_closed(self, id);
        crate::crash_notice::toast_closed(self, id);
    }

    fn reveal_path(&mut self, path: &Path) {
        crate::open_in::reveal_abs(self, path.to_string_lossy().into_owned());
    }
}

pub fn plugin_buttons(buttons: Vec<PluginButton>) -> Vec<ToastButton<DesktopToastAction>> {
    buttons
        .into_iter()
        .map(|b| {
            let label = b.label.clone();
            if b.secondary {
                ToastButton::secondary(label, DesktopToastAction::Plugin(b))
            } else {
                ToastButton::primary(label, DesktopToastAction::Plugin(b))
            }
        })
        .collect()
}

pub fn crash_notice(
    s: &mut App,
    title: String,
    description: String,
    restored_line: Option<String>,
    native_buttons: Vec<NativeButton>,
) -> u64 {
    let summary = match &restored_line {
        Some(r) => format!("{title}: {description} {r}"),
        None => format!("{title}: {description}"),
    };
    *s.diag.status = summary;
    let buttons = native_buttons
        .into_iter()
        .enumerate()
        .map(|(i, b)| {
            let (key, label) = match b {
                NativeButton::OpenSkippedSession => ("toast-open-anyway", opencode_i18n::t!("rune.crash.openAnyway")),
                NativeButton::ExportLogs => ("toast-export-logs", opencode_i18n::t!("command.logs.export")),
            };
            let btn = if i > 0 {
                ToastButton::secondary(label, DesktopToastAction::Native(b))
            } else {
                ToastButton::primary(label, DesktopToastAction::Native(b))
            };
            btn.with_key(key)
        })
        .collect();
    let id = show(
        s,
        Entry {
            next: restored_line,
            buttons,
            ..Entry::new(title, Some(description), true)
        },
        None,
    );
    s.kernel.slots.get_mut(&crate::speech::SPEECH).urgent();
    id
}

pub fn rewound(s: &mut App, undo: UndoRewind) -> u64 {
    let e = Entry {
        action: Some(ToastAction::Custom(DesktopToastAction::UndoRewind(undo))),
        ..Entry::new(opencode_i18n::t!("session.rewind.toast.title"), None, false)
    };
    show(s, e, Some(DURATION))
}

pub fn undoable(s: &mut App, title: &str) -> u64 {
    let e = Entry {
        action: Some(ToastAction::Custom(DesktopToastAction::Undo)),
        ..Entry::new(title, None, false)
    };
    show(s, e, Some(crate::undo::SECS))
}

pub fn tip(s: &mut App, tip: crate::tips::queue::Tip) -> u64 {
    let e = Entry {
        action: Some(ToastAction::Custom(DesktopToastAction::Tip(tip))),
        ..Entry::new(tip.title(), Some(tip.description().to_owned()), true)
    };
    show(s, e, None)
}

pub fn failed_wire(s: &mut App, what: &str, wire: &opencode_kit::wire_error::WireError) {
    let server = crate::servers::runtime::label(crate::servers::runtime::active(s));
    error(s, &crate::errors::UserError::from_wire(what, &server, wire));
}

pub fn from_wire(s: &mut App, e: opencode_kit::wire_error::WireError) {
    if e.method == "GET" {
        *s.diag.status = e.to_string();
        return;
    }
    let server = crate::servers::runtime::label(crate::servers::runtime::active(s));
    let title = if e.method.is_empty() { opencode_i18n::t!("common.requestFailed") } else { write_title(e.method, &e.path) };
    error(s, &crate::errors::UserError::from_wire(title, &server, &e));
}

pub fn error(s: &mut App, e: &crate::errors::UserError) {
    let status_summary = e.description().replace('\n', " ");
    fail_details(
        s,
        FailureNotice {
            what: &e.what,
            why: &e.why,
            quote: e.quote.as_deref(),
            next: e.next.as_deref(),
            details: &e.details,
            status_summary: &status_summary,
        },
    );
}