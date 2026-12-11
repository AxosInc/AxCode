
use rune::{El, col, el};

use crate::TimelineHost;

use super::{RowContent, RowSpec, turn_words};

impl RowSpec {
    pub(super) fn folds(&self) -> bool {
        self.key.starts_with("c-")
            || self.key.starts_with("th-")
            || self.key.starts_with("p-")
            || self.key.starts_with("e-")
            || self.key.starts_with("n-")
            || self.key.starts_with("q-")
            || matches!(self.content, RowContent::Compaction { piece: crate::compaction::Piece::Quiet, .. })
    }

    pub(super) fn disclosure(&self) -> String {
        if let RowContent::Turn { fold, .. } = &self.content
            && !fold.is_empty()
        {
            return fold.clone();
        }
        let fit = |head: &str, next: &str| self.key.strip_prefix(head).map(|rest| format!("{next}{rest}"));
        fit("th-", "r-")
            .or_else(|| fit("q-", "question-"))
            .or_else(|| fit("p-", "tool:"))
            .or_else(|| fit("n-", "ev-"))
            .or_else(|| fit("td-", "turn-diff:"))
            .unwrap_or_else(|| self.key.clone())
    }

    fn shutting<S: TimelineHost>(&self, s: &S) -> bool {
        if crate::disclosure::is_shutting(s, &self.disclosure()) {
            return true;
        }
        if let Some(id) = self.key.strip_prefix("p-") {
            let base = crate::tools::key(id);
            return crate::disclosure::is_shutting(s, &format!("{base}/output"))
                || crate::disclosure::is_shutting(s, &format!("{base}-error"));
        }
        self.key.strip_prefix("q-").is_some_and(|id| crate::disclosure::is_shutting(s, &crate::tools::key(id)))
    }

    pub(super) fn prompt_fold<S: TimelineHost>(&self, s: &S) -> Option<bool> {
        let id = self.key.strip_prefix("u-")?;
        if !matches!(self.content, RowContent::User { .. } | RowContent::Pending { .. }) {
            return None;
        }
        let prompt = crate::fold::key(id);
        let prompt_present = s.expanded().get(&prompt).is_some();
        let prompt_shutting = prompt_present && crate::disclosure::is_shutting(s, &prompt);
        let prefix = format!("quote-open:{id}:");
        let quote_open = s.expanded().iter().any(|k| k.starts_with(&prefix));
        let quote_shutting = s.expanded().touched().any(|(k, _)| k.starts_with(&prefix) && crate::disclosure::is_shutting(s, k));
        (prompt_present || quote_open || quote_shutting).then_some(prompt_shutting || quote_shutting)
    }

    pub(super) fn wrap<S: TimelineHost>(&self, s: &S, el: El) -> El {
        self.wrap_row(s, None, el)
    }

    pub(super) fn wrap_turn<S: TimelineHost>(&self, s: &S, turn: (usize, usize), more: bool, text: &str, bubble: El) -> El {
        if !s.assistive() {
            return self.wrap(s, bubble);
        }
        let heading = el()
            .key("turn-heading")
            .absolute(0.0, 0.0)
            .w_full()
            .h(1.0)
            .role("heading")
            .level(2)
            .label(turn_words(turn, more, text));
        self.wrap_row(s, Some(heading), bubble)
    }

    fn wrap_row<S: TimelineHost>(&self, s: &S, heading: Option<El>, el: El) -> El {
        let row = col().w_full().max_w(crate::style::content_w()).pb(self.room_under(s)).children(heading).child(el);
        let row = if matches!(self.content, RowContent::User { .. } | RowContent::Pending { .. }) && s.smooth_timeline() {
            row.joined_row_face("bubble")
        } else { row };
        let k = s.knobs();
        if self.streaming {
            row.streaming(true).on_growth_settled_tx(crate::working::on_growth_settled::<S>)
        } else if matches!(self.content, RowContent::TurnTail { .. }) {
            row.fold_glide(crate::knobs::actions_tail(k))
        } else if let Some(closing) = self.prompt_fold(s) {
            let row = if closing { row.clip_soft(0.0) } else { row };
            row.fold_glide(crate::disclosure::fold(k)).fold_feather(0.0)
        } else if matches!(self.content, RowContent::PendingFooter) {
            row.fold_glide(opencode_ui::roll::SLIDE).fold_feather(12.0)
        } else if matches!(self.content, RowContent::User { .. } | RowContent::Pending { .. }) {
            row.fold_glide(opencode_ui::roll::SLIDE).fold_feather(0.0)
        } else if self.folds() {
            let closing = self.shutting(s);
            let row = if closing { row.clip_soft(0.0) } else { row };
            let feather = if closing { k.get(&crate::disclosure::FOLD_FEATHER) } else { 0.0 };
            row.fold_glide(crate::disclosure::fold(k)).fold_feather(feather)
        } else if matches!(self.content, RowContent::TurnDiff { .. }) {
            let closing = crate::disclosure::is_shutting(s, &self.disclosure());
            let row = if closing { row.clip_soft(0.0) } else { row };
            row.fold_glide(crate::disclosure::fold(k)).fold_feather(k.get(&crate::disclosure::FOLD_FEATHER))
        } else {
            row.arrives_whole()
        }
    }
}