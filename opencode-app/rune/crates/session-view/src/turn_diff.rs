
use rune::{El, TextStyle, Tx, col, row, text};
use serde_json::Value;

use crate::TimelineHost;
use crate::focus::FocusExt;
use crate::palette::Pal;

pub enum State<'a> {
    Loading,
    Ready(&'a [Value]),
    Failed,
}

const LIMIT: usize = 5;
const TITLE: TextStyle = TextStyle::new(14.0, 530.0).lh(21.0);
const ACTION: TextStyle = TextStyle::new(14.0, 440.0).lh(21.0);
const COUNT: TextStyle = TextStyle::new(11.0, 440.0).lh(11.0).tracking(0.05);
const NOTE: TextStyle = TextStyle::new(13.0, 440.0).lh(16.0);

pub fn view<S: TimelineHost>(s: &S, p: &Pal, session: &str, id: &str, from: &str, files: &[String], pt: f32) -> El {
    let state = s.turn_diff(session, from);
    let diffs = match state {
        State::Ready(d) => Some(d),
        _ => None,
    };
    let count = diffs.map_or(files.len(), <[Value]>::len);
    if count == 0 {
        return col();
    }
    let show_all = format!("turn-diff:{id}");
    let fold_key = format!("td-{id}");
    let shutting = crate::disclosure::is_shutting(s, &show_all);
    let all = s.expanded().contains(&show_all);
    let failed = matches!(state, State::Failed);
    let (adds, dels) = diffs.into_iter().flatten().fold((0, 0), |(a, d), f| (a + f["additions"].as_u64().unwrap_or(0), d + f["deletions"].as_u64().unwrap_or(0)));
    let mut head = row().key("turn-diff-head").w_full().h(24.0).gap(8.0).center_y()
        .child(text(opencode_i18n::plural!("ui.sessionTurn.diffs.changed", count)).font(TITLE.features("'tnum' 1")).color(p.text));
    if adds + dels > 0 {
        head = head.child(row().key("changes").gap(8.0).center_y()
            .child(text(format!("+{adds}")).dir(rune::Direction::Ltr).font(COUNT).color(p.success))
            .child(text(format!("-{dels}")).dir(rune::Direction::Ltr).font(COUNT).color(p.danger)));
    }
    if failed {
        head = head.child(text(opencode_i18n::t!("ui.sessionTurn.diffs.failed")).key("turn-diff-error").font(NOTE).color(p.faint).truncate().shrink().min_w(0.0));
    }
    let overflow = count > LIMIT;
    if failed || overflow {
        let (session, from) = (session.to_owned(), from.to_owned());
        let retry = failed.then(|| text(opencode_i18n::t!("ui.sessionTurn.diffs.retry")).key("turn-diff-retry").role("button").label_static(opencode_i18n::t!("ui.sessionTurn.diffs.retry")).font(ACTION).color(p.accent).radius(4.0).focus_default(p)
            .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                tx.instant();
                s.retry_turn_diff(&session, &from);
            }));
        let more = overflow.then(|| text(if all { opencode_i18n::t!("ui.sessionTurn.diffs.showLess") } else { opencode_i18n::t!("ui.sessionTurn.diffs.showAll") }).key("turn-diff-all").role("button").font(ACTION).color(p.accent).radius(4.0).focus_default(p)
            .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                crate::disclosure::press_fold(s, tx, &show_all, &fold_key, &fold_key, 0.0);
            }));
        head = head.child(rune::spacer()).child(row().gap(12.0).center_y().children(retry).children(more));
    }
    let mut c = col().key("session-turn-diffs").w_full().gap(8.0).pt(pt).child(head);
    if let Some(d) = diffs {
        let files: Vec<Value> = if all || shutting { d.to_vec() } else { d.iter().take(LIMIT).cloned().collect() };
        let metadata = serde_json::json!({ "files": files });
        let call_id = format!("turn-diff-{id}");
        let call = crate::tools::Call { id: &call_id, name: "patch", status: &opencode_kit::model::ToolStatus::Completed, input: &Value::Null, metadata: &metadata };
        let cx = crate::tools::Ctx { session, live: false, sticky: crate::style::sticky_top() };
        c = c.child(crate::tools::shut_group(s, p, cx, &[call], LIMIT, shutting && !all));
    }
    c
}