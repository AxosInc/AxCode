
use std::time::Duration;

#[derive(Clone, Debug)]
pub(crate) struct CommitBaseline {
    pub document: u64,
    pub contexts_cleared: u64,
    pub frame_navigations: u64,
    pub is_new_tab: bool,
}

pub(crate) struct HistoryFrom {
    pub url: String,
    pub contexts_cleared: u64,
    pub frame_navigations: u64,
    pub same_document: u64,
}

#[derive(Clone, Copy)]
pub(crate) struct TabNow<'a> {
    pub url: &'a str,
    pub loading: bool,
    pub document: u64,
}

#[derive(Clone, Copy)]
pub(crate) struct FramesNow {
    pub contexts_cleared: u64,
    pub frame_navigations: u64,
    pub same_document: u64,
    pub main_context: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Settle {
    Wait,
    Done,
    Closed,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum DeadlineOutcome {
    StillLoading,
    TimedOut,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LoadErrorDisposition {
    WaitReplacement,
    CommittedOk,
    AbortedNoCommit,
    Failed,
}

pub(crate) struct Waiting<'a> {
    pub history: Option<&'a HistoryFrom>,
    pub saw_loading: bool,
    pub elapsed: Duration,
    pub deadline: Duration,
}

pub(crate) fn is_committed(base: &CommitBaseline, tab: TabNow<'_>, frames: Option<FramesNow>) -> bool {
    if tab.document > base.document {
        return true;
    }
    if let Some(f) = frames {
        if f.frame_navigations > base.frame_navigations {
            return true;
        }
        if f.contexts_cleared > base.contexts_cleared && f.main_context {
            return true;
        }
    }
    if base.is_new_tab && !tab.url.is_empty() && tab.url != "about:blank" {
        return tab.document > 0 || frames.is_some_and(|f| f.frame_navigations > 0);
    }
    false
}

pub(crate) fn deadline_outcome(
    base: &CommitBaseline,
    tab: TabNow<'_>,
    frames: Option<FramesNow>,
) -> DeadlineOutcome {
    if is_committed(base, tab, frames) {
        DeadlineOutcome::StillLoading
    } else {
        DeadlineOutcome::TimedOut
    }
}

pub(crate) fn is_aborted_load_error(err: &str) -> bool {
    let trimmed = err.trim();
    trimmed.eq_ignore_ascii_case("ERR_ABORTED")
        || trimmed.contains("ERR_ABORTED")
        || trimmed == "-3"
}

pub(crate) fn classify_load_error(
    err: &str,
    base: &CommitBaseline,
    tab: TabNow<'_>,
    frames: Option<FramesNow>,
) -> LoadErrorDisposition {
    if !is_aborted_load_error(err) {
        return LoadErrorDisposition::Failed;
    }
    if is_committed(base, tab, frames) {
        return LoadErrorDisposition::CommittedOk;
    }
    if tab.loading {
        return LoadErrorDisposition::WaitReplacement;
    }
    LoadErrorDisposition::AbortedNoCommit
}

pub(crate) fn settle(w: &Waiting, tab: Option<TabNow>, frames: Option<FramesNow>, extensions_active: bool, grace: Duration) -> Settle {
    let Some(tab) = tab else { return Settle::Closed };
    if w.elapsed >= w.deadline {
        return Settle::Done;
    }
    if tab.loading {
        return Settle::Wait;
    }
    let ended = match w.history {
        Some(from) => tab.url != from.url && frames.is_some_and(|f| committed(from, &f, extensions_active) || same_document(from, &f)),
        None => w.saw_loading,
    };
    if ended || w.elapsed >= grace { Settle::Done } else { Settle::Wait }
}

fn committed(from: &HistoryFrom, f: &FramesNow, extensions_active: bool) -> bool {
    f.contexts_cleared > from.contexts_cleared
        && ((extensions_active && from.frame_navigations == 0) || f.frame_navigations > from.frame_navigations)
        && f.main_context
}

fn same_document(from: &HistoryFrom, f: &FramesNow) -> bool {
    f.same_document > from.same_document
        && f.contexts_cleared == from.contexts_cleared
        && f.frame_navigations == from.frame_navigations
        && f.main_context
}