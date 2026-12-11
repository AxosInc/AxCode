
use std::path::{Path, PathBuf};

use rune::{Anim, Curve, Easing, El, Icon, LiveRegion, Tx};
use rune_kit::ToastStack;
use rune_kit::toast_stack::{CONTENT_FADE_SECS, FADE_SECS, MOVE_SECS};
use crate::palette::Pal;

mod state;
mod view;

pub use state::{
    dismiss, dismiss_id, fail, fail_details, from_server, hotkey, key, noted, plain, poll, say,
    show, succeed, uploads_shown, visibility, waiting, write_title,
};
pub use view::{neutral_lift, view};

pub const DURATION: f64 = 5.0;

pub(super) const MOVE: Anim = Anim::new(Curve::tween(MOVE_SECS, Easing::cubic(0.2, 0.0, 0.0, 1.0)));
pub(super) const FADE: Anim = Anim::new(Curve::tween(FADE_SECS, Easing::EASE_OUT));
pub(super) const CONTENT_FADE: Anim = Anim::new(Curve::tween(CONTENT_FADE_SECS, Easing::EASE));

pub(super) const STACK: &str = "toast-stack";

#[derive(Clone, Debug)]
pub struct ActionMeta {
    pub key: &'static str,
    pub label: String,
    pub dedup: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ComposerClearance {
    #[default]
    None,
    Session,
    Draft,
}

#[derive(Clone, Copy, Debug)]
pub struct FailureNotice<'a> {
    pub what: &'a str,
    pub why: &'a str,
    pub quote: Option<&'a str>,
    pub next: Option<&'a str>,
    pub details: &'a str,
    pub status_summary: &'a str,
}

#[derive(Clone, Debug)]
pub enum ToastAction<C = ()> {
    CopyDetails(String),
    Reveal(String, PathBuf),
    Custom(C),
}

#[derive(Clone, Debug)]
pub struct ToastButton<C = ()> {
    pub key: Option<&'static str>,
    pub label: String,
    pub secondary: bool,
    pub action: C,
}

impl<C> ToastButton<C> {
    pub fn primary(label: impl Into<String>, action: C) -> Self {
        Self { key: None, label: label.into(), secondary: false, action }
    }

    pub fn secondary(label: impl Into<String>, action: C) -> Self {
        Self { key: None, label: label.into(), secondary: true, action }
    }

    pub fn with_key(mut self, key: &'static str) -> Self {
        self.key = Some(key);
        self
    }
}

#[derive(Clone, Debug)]
pub struct Entry<C = ()> {
    pub id: u64,
    pub title: String,
    pub description: Option<String>,
    pub quote: Option<String>,
    pub next: Option<String>,
    pub action: Option<ToastAction<C>>,
    pub icon: Option<&'static Icon>,
    pub persistent: bool,
    pub buttons: Vec<ToastButton<C>>,
    pub handle: Option<u64>,
}

impl<C> Entry<C> {
    pub fn new(title: impl Into<String>, description: Option<String>, persistent: bool) -> Self {
        Self {
            id: 0,
            title: title.into(),
            description,
            quote: None,
            next: None,
            action: None,
            icon: None,
            persistent,
            buttons: Vec::new(),
            handle: None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Shown<C = ()> {
    Status(Box<Entry<C>>),
    Uploads,
}

pub struct StatusToast<C = ()> {
    pub stack: ToastStack<Shown<C>>,
    pulse: state::Pulse,
}

impl<C> Default for StatusToast<C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C> StatusToast<C> {
    pub fn new() -> Self {
        Self { stack: ToastStack::default(), pulse: state::Pulse::default() }
    }

    pub fn current(&self) -> Option<&Entry<C>> {
        self.stack.entries().iter().rev().find_map(|e| match &e.options {
            Shown::Status(entry) => Some(entry.as_ref()),
            Shown::Uploads => None,
        })
    }

    pub fn current_mut(&mut self) -> Option<&mut Entry<C>> {
        self.stack.entries_mut().iter_mut().rev().find_map(|e| match &mut e.options {
            Shown::Status(entry) => Some(entry.as_mut()),
            Shown::Uploads => None,
        })
    }

    pub fn id_for_handle(&self, handle: u64) -> Option<u64> {
        self.stack.entries().iter().find_map(|e| match &e.options {
            Shown::Status(entry) if entry.handle == Some(handle) => Some(e.id),
            _ => None,
        })
    }

    pub fn by_handle_mut(&mut self, handle: u64) -> Option<&mut Entry<C>> {
        self.stack.entries_mut().iter_mut().find_map(|e| match &mut e.options {
            Shown::Status(entry) if entry.handle == Some(handle) => Some(entry.as_mut()),
            _ => None,
        })
    }
}

pub trait ToastHost: Sized + 'static {
    type CustomAction: Clone + 'static;

    fn toast(&self) -> &StatusToast<Self::CustomAction>;

    fn toast_mut(&mut self) -> &mut StatusToast<Self::CustomAction>;

    fn clock(&self) -> f64;

    fn reduced_motion(&self) -> bool {
        false
    }

    fn viewport_width(&self) -> f32 {
        0.0
    }

    fn composer_clearance(&self) -> ComposerClearance {
        ComposerClearance::None
    }

    fn set_status(&mut self, _status: String) {}

    fn announce(&mut self, _words: String, _region: LiveRegion) {}

    fn announce_urgent(&mut self) {}

    fn on_focus_taken(&mut self) {}

    fn has_uploads(&self) -> bool {
        false
    }

    fn uploads_card(&self, _p: &Pal, _content_shows: bool) -> Option<El> {
        None
    }

    fn custom_action_meta(&self, _action: &Self::CustomAction) -> ActionMeta {
        ActionMeta { key: "toast-custom", label: String::new(), dedup: String::new() }
    }

    fn custom_action_blocks_escape(&self, _action: &Self::CustomAction) -> bool {
        false
    }

    fn on_custom_action(&mut self, _id: u64, _action: Self::CustomAction, _tx: &mut Tx) {}

    fn on_dismissed(&mut self, _id: u64, _tx: &mut Tx) {}

    fn on_closed(&mut self, _id: u64) {}

    fn reveal_path(&mut self, _path: &Path) {}
}