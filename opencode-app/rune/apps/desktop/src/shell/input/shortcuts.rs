
#[allow(unused_imports)]
pub use opencode_runtime::ZOOM_LEVELS;
pub use opencode_runtime::{ZOOM_MAX, ZOOM_MIN, step_zoom};

use rune::{KeyEvent, Tx};

use crate::App;
use crate::keymap::Bind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    WindowAccelerator,
    BeforePlugins,
    AfterPlugins,
    Global,
}

#[derive(Clone, Copy)]
enum Target {
    Command,
    Direct(fn(&mut App, &mut Tx) -> bool),
}

#[derive(Clone, Copy)]
struct Entry {
    bind: Bind,
    phase: Phase,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    claims_from_browser: bool,
    target: Target,
}

const fn cmd(bind: Bind, phase: Phase, claims_from_browser: bool) -> Entry {
    Entry { bind, phase, claims_from_browser, target: Target::Command }
}

const fn direct(
    bind: Bind,
    phase: Phase,
    claims_from_browser: bool,
    f: fn(&mut App, &mut Tx) -> bool,
) -> Entry {
    Entry { bind, phase, claims_from_browser, target: Target::Direct(f) }
}

const TABLE: &[Entry] = &[
    direct(Bind::WindowNew, Phase::WindowAccelerator, false, |s, _| {
        crate::windows::new_window(s);
        true
    }),
    direct(Bind::WindowClose, Phase::WindowAccelerator, false, |s, tx| {
        s.close_window(tx);
        true
    }),
    direct(Bind::WindowFullScreen, Phase::WindowAccelerator, false, |_, tx| {
        tx.toggle_full_screen();
        true
    }),
    cmd(Bind::FocusInput, Phase::BeforePlugins, false),
    cmd(Bind::AddSelection, Phase::BeforePlugins, false),
    cmd(Bind::PromptModeToggle, Phase::BeforePlugins, false),
    cmd(Bind::JumpToMessage, Phase::BeforePlugins, false),
    cmd(Bind::MessagePrev, Phase::BeforePlugins, false),
    cmd(Bind::MessageNext, Phase::BeforePlugins, false),
    cmd(Bind::SessionPrev, Phase::AfterPlugins, true),
    cmd(Bind::SessionNext, Phase::AfterPlugins, true),
    cmd(Bind::UnseenPrev, Phase::AfterPlugins, true),
    cmd(Bind::UnseenNext, Phase::AfterPlugins, true),
    direct(Bind::TabPrev, Phase::AfterPlugins, true, |s, tx| {
        s.select_adjacent(-1, tx);
        true
    }),
    direct(Bind::TabNext, Phase::AfterPlugins, true, |s, tx| {
        s.select_adjacent(1, tx);
        true
    }),
    cmd(Bind::ZoomIn, Phase::AfterPlugins, false),
    cmd(Bind::ZoomOut, Phase::AfterPlugins, false),
    cmd(Bind::ZoomReset, Phase::AfterPlugins, false),
    direct(Bind::AutoAccept, Phase::AfterPlugins, true, |s, tx| {
        s.toggle_auto_accept(tx);
        true
    }),
    cmd(Bind::Settings, Phase::AfterPlugins, true),
    cmd(Bind::TabReopen, Phase::AfterPlugins, true),
    direct(Bind::TabNew, Phase::AfterPlugins, true, |s, tx| {
        s.new_session(tx);
        true
    }),
    cmd(Bind::QuickOpen, Phase::AfterPlugins, true),
    cmd(Bind::SelectProject, Phase::AfterPlugins, true),
    direct(Bind::TabClose, Phase::AfterPlugins, true, |s, tx| {
        s.close_tab_key(tx);
        true
    }),
    direct(Bind::TabCloseSession, Phase::AfterPlugins, true, |s, tx| {
        s.close_tab_key(tx);
        true
    }),
    cmd(Bind::ArchiveSession, Phase::AfterPlugins, true),
    direct(Bind::Tab1, Phase::AfterPlugins, true, |s, tx| {
        s.select_nth(0, tx);
        true
    }),
    direct(Bind::Tab2, Phase::AfterPlugins, true, |s, tx| {
        s.select_nth(1, tx);
        true
    }),
    direct(Bind::Tab3, Phase::AfterPlugins, true, |s, tx| {
        s.select_nth(2, tx);
        true
    }),
    direct(Bind::Tab4, Phase::AfterPlugins, true, |s, tx| {
        s.select_nth(3, tx);
        true
    }),
    direct(Bind::Tab5, Phase::AfterPlugins, true, |s, tx| {
        s.select_nth(4, tx);
        true
    }),
    direct(Bind::Tab6, Phase::AfterPlugins, true, |s, tx| {
        s.select_nth(5, tx);
        true
    }),
    direct(Bind::Tab7, Phase::AfterPlugins, true, |s, tx| {
        s.select_nth(6, tx);
        true
    }),
    direct(Bind::Tab8, Phase::AfterPlugins, true, |s, tx| {
        s.select_nth(7, tx);
        true
    }),
    direct(Bind::Tab9, Phase::AfterPlugins, true, |s, tx| {
        s.select_nth(8, tx);
        true
    }),
    direct(Bind::Sidebar, Phase::Global, false, |s, tx| s.shows_sidebar() && s.toggle_sidebar(tx)),
    direct(Bind::Home, Phase::Global, false, |s, tx| {
        if s.toggle_home(tx) {
            s.focus_home_search(tx);
        }
        true
    }),
];

const _: () = {
    let mut i = 0;
    while i < TABLE.len() {
        let mut j = i + 1;
        while j < TABLE.len() {
            assert!(TABLE[i].bind as usize != TABLE[j].bind as usize, "shortcuts::TABLE contains a duplicate Bind");
            j += 1;
        }
        i += 1;
    }
};

fn dispatch(s: &mut App, entry: Entry, tx: &mut Tx) -> bool {
    match entry.target {
        Target::Command => crate::commands::run_bind(s, entry.bind, tx),
        Target::Direct(handler) => handler(s, tx),
    }
}

pub(crate) fn validate(commands: &opencode_kernel::CommandRegistry<App>) {
    for &entry in TABLE {
        if matches!(entry.target, Target::Command) {
            let bind_id = entry.bind.id();
            assert!(
                commands.iter().any(|c| c.bind_id == Some(bind_id)),
                "shortcuts::TABLE: Target::Command for {:?} ('{bind_id}') has no registered command with matching bind_id",
                entry.bind
            );
        }
    }
}

pub(crate) fn run_window_accelerators(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(&entry) = TABLE.iter().find(|e| e.phase == Phase::WindowAccelerator && e.bind.matches_tx(ev, tx)) else {
        return false;
    };
    dispatch(s, entry, tx)
}

pub(crate) fn match_before_plugins(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> Option<bool> {
    let &entry = TABLE.iter().find(|e| e.phase == Phase::BeforePlugins && e.bind.matches_tx(ev, tx))?;
    Some(dispatch(s, entry, tx))
}

pub fn run(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(&entry) = TABLE.iter().find(|e| e.phase == Phase::AfterPlugins && e.bind.matches_tx(ev, tx)) else {
        return false;
    };
    dispatch(s, entry, tx)
}

pub(crate) fn run_global(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    for &entry in TABLE {
        if entry.phase == Phase::Global && entry.bind.matches_tx(ev, tx) && dispatch(s, entry, tx) {
            return true;
        }
    }
    false
}

#[cfg(not(target_arch = "wasm32"))]
pub fn claims_from_browser(ev: &KeyEvent) -> bool {
    TABLE
        .iter()
        .find(|e| e.phase == Phase::AfterPlugins && e.bind.matches(ev))
        .is_some_and(|e| e.claims_from_browser)
}

pub fn adjacent(order: &[&str], current: Option<&str>, offset: i32, include: impl Fn(&str) -> bool) -> Option<String> {
    let n = order.len() as i32;
    let Some(index) = current.and_then(|c| order.iter().position(|k| *k == c)) else {
        let mut all: Vec<&str> = order.to_vec();
        if offset < 0 {
            all.reverse();
        }
        return all.into_iter().find(|k| include(k)).map(str::to_owned);
    };
    (1..n).map(|step| order[(index as i32 + offset * step).rem_euclid(n) as usize]).find(|k| include(k)).map(str::to_owned)
}