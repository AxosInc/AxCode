
use rune::{TaskbarProgress, WindowHandle};

use crate::{App, TabStatus};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub waiting: u32,
    pub unread: u32,
    pub failed: bool,
    pub busy: bool,
    pub plugin_badge: u32,
}

impl Summary {
    fn progress(self) -> TaskbarProgress {
        if self.waiting > 0 {
            return TaskbarProgress::Paused;
        }
        if self.failed {
            return TaskbarProgress::Error;
        }
        if self.busy {
            return TaskbarProgress::Busy;
        }
        TaskbarProgress::None
    }

    fn count(self) -> u32 {
        self.waiting.saturating_add(self.unread).saturating_add(self.plugin_badge)
    }

    fn shown(self) -> rune::Taskbar {
        let n = self.count();
        let description = opencode_i18n::plural!("notification.taskbar.badge", n);
        rune::Taskbar::new().progress(self.progress()).badge(n, description)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Taskbar {
    #[default]
    Blank,
    Showing { summary: Summary, lit: bool },
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    Polled { summary: Summary, focused: bool, announced: bool },
    Focused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Show(rune::Taskbar),
    Flash(bool),
}

impl Taskbar {
    pub fn step(self, event: Event) -> (Taskbar, Vec<Effect>) {
        match (self, event) {
            (Taskbar::Blank, Event::Polled { summary, .. }) if summary == Summary::default() => (Taskbar::Blank, Vec::new()),
            (Taskbar::Blank, Event::Focused) => (Taskbar::Blank, Vec::new()),
            (Taskbar::Showing { summary, .. }, Event::Focused) => (Taskbar::Showing { summary, lit: false }, Vec::new()),
            (state, Event::Polled { summary, focused, announced }) => {
                let (before, lit) = match state {
                    Taskbar::Blank => (Summary::default(), false),
                    Taskbar::Showing { summary, lit } => (summary, lit),
                };
                let mut effects = Vec::new();
                if (before.progress(), before.count()) != (summary.progress(), summary.count()) {
                    effects.push(Effect::Show(summary.shown()));
                }
                let asked = summary.waiting > before.waiting && !focused && !announced;
                let lit = match (lit, asked, summary.waiting) {
                    (_, true, _) => {
                        effects.push(Effect::Flash(true));
                        true
                    }
                    (true, false, 0) => {
                        effects.push(Effect::Flash(false));
                        false
                    }
                    (lit, false, _) => lit,
                };
                (Taskbar::Showing { summary, lit }, effects)
            }
        }
    }
}

impl App {
    fn taskbar_summary(&self) -> Summary {
        let server = crate::servers::runtime::active(self);
        let mut sum = self.tabs.iter().filter(|t| !t.is_draft()).fold(Summary::default(), |mut sum, t| {
            let (mut attention, mut unread, busy, failed) = if t.server == *server {
                let marks = self.marks(&t.id);
                (marks.attention, marks.unread, marks.busy, self.session(&t.id).is_some_and(|s| s.outcome.as_deref() == Some("failed")))
            } else {
                match self.checkout.snap(&t.server, &t.id) {
                    Some(TabStatus::Busy) => (false, false, true, false),
                    Some(TabStatus::Attention) => (true, true, false, false),
                    Some(TabStatus::Unread) => (false, true, false, false),
                    Some(TabStatus::Failed) => (false, true, false, true),
                    None => (false, false, false, false),
                }
            };
            if crate::session_menu::preferences::muted(&t.server, &t.id) {
                (attention, unread) = (false, false);
            }
            let ended = unread && !attention && !busy;
            sum.waiting += u32::from(attention);
            sum.unread += u32::from(ended);
            sum.failed |= ended && failed;
            sum.busy |= busy;
            sum
        });
        sum.plugin_badge = crate::plugin_host::services::app_meta::plugin_badge_count();
        sum
    }

    pub(crate) fn poll_taskbar(&mut self) {
        if !matches!(self.checkout.boot, crate::servers::runtime::Boot::Ready) {
            return;
        }
        let Some(handle) = super::handle(&self.window.id) else { return };
        let k = self.settings.notify;
        let announced = k.permissions && k.questions && crate::notifications::shows(self);
        let focused = super::app_focused(self);
        let event = Event::Polled { summary: self.taskbar_summary(), focused, announced };
        self.step_taskbar(&handle, event);
    }

    pub(crate) fn taskbar_focused(&mut self) {
        if let Some(handle) = super::handle(&self.window.id) {
            self.step_taskbar(&handle, Event::Focused);
        }
    }

    fn step_taskbar(&mut self, handle: &WindowHandle, event: Event) {
        let (next, effects) = self.window.taskbar.step(event);
        if self.window.taskbar != next {
            self.window.taskbar = next;
        }
        for effect in effects {
            match effect {
                Effect::Show(state) => handle.set_taskbar(state),
                Effect::Flash(on) => handle.flash(on),
            }
        }
    }
}