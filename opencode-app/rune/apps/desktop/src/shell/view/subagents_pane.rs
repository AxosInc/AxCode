use opencode_i18n::t;

use super::*;

const TITLE: TextStyle = TextStyle::new(13.0, 500.0).lh(16.0);
const LABEL: TextStyle = TextStyle::new(13.0, 440.0).lh(16.0);
const META: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);
const AGENT: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);

fn cap(agent: &str) -> String {
    let mut chars = agent.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

struct PaneRow {
    id: String,
    label: String,
    agent: String,
    running: bool,
}

fn rows(s: &App, id: &str) -> Vec<PaneRow> {
    let mut list: Vec<PaneRow> = s
        .running
        .iter()
        .filter_map(|cid| {
            let info = s.session(cid)?;
            (info.parent.as_deref() == Some(id)).then(|| PaneRow {
                id: info.id.clone(),
                label: if info.title.is_empty() { info.id.clone() } else { info.title.clone() },
                agent: info.agent.clone(),
                running: true,
            })
        })
        .collect();
    list.sort_by(|a, b| a.label.cmp(&b.label));
    let mut recent: Vec<&SessionInfo> = s.sessions.iter().filter(|i| i.parent.as_deref() == Some(id) && !s.running.contains(&i.id)).collect();
    recent.sort_by(|a, b| b.active_ms().cmp(&a.active_ms()));
    list.extend(recent.into_iter().take(12).map(|info| PaneRow {
        id: info.id.clone(),
        label: if info.title.is_empty() { info.id.clone() } else { info.title.clone() },
        agent: info.agent.clone(),
        running: false,
    }));
    list
}

fn cancel(s: &mut App, id: &str) {
    if matches!(*s.source, crate::Source::Fixture) {
        s.running.remove(id);
        return;
    }
    let _ = s.write_quiet(opencode_kit::client::Write::Interrupt(id.to_owned()));
    s.running.remove(id);
}

pub(crate) fn pane(s: &App, p: &Pal, id: &str) -> El {
    let list = rows(s, id);
    let header = col()
        .key("subagent-pane-header")
        .w_full()
        .child(
            row()
                .key("subagent-pane-header-row")
                .w_full()
                .h(36.0)
                .px(12.0)
                .center_y()
                .child(text(t!("subagent.pane.title")).font(TITLE).color(p.text).grow(1.0))
                .child(text(list.len().to_string()).font(META).color(p.faint)),
        )
        .child(el().key("subagent-pane-rule").w_full().h(0.5).fill(p.border_muted));

    let body: El = if list.is_empty() {
        col().key("subagent-pane-list").w_full().grow(1.0).min_h(0.0).px(4.0).py(4.0)
            .child(el().key("subagent-pane-empty").px(12.0).py(12.0).child(text(t!("subagent.pane.empty")).font(META).color(p.faint)))
    } else {
        let mut col_list = col().key("subagent-pane-list").w_full().grow(1.0).min_h(0.0).px(4.0).py(4.0).gap(1.0);
        for item in list {
            let running = item.running;
            let cid = item.id.clone();
            let glyph = if running {
                row().key("subagent-pane-glyph").size(14.0, 14.0).center().child(session_view::style::activity_ring_sized(p, 14.0))
            } else {
                row().key("subagent-pane-glyph").size(14.0, 14.0).center()
                    .child(el().key("subagent-pane-idle-dot").size(6.0, 6.0).radius(3.0).fill(p.faint))
            };
            let meta = row()
                .key("subagent-pane-meta")
                .gap(6.0)
                .center_y()
                .children((!item.agent.is_empty()).then(|| text(cap(&item.agent)).font(AGENT).color(p.muted).shrink()))
                .child(text(if running { t!("subagent.pane.status.running") } else { t!("subagent.pane.status.idle") }).font(META).color(p.faint).shrink());
            let open = row()
                .key("subagent-pane-open")
                .role("button")
                .label(format!("{}: {}", t!("subagent.pane.open"), item.label))
                .grow(1.0)
                .min_w(0.0)
                .px(6.0)
                .py(4.0)
                .gap(8.0)
                .center_y()
                .radius(6.0)
                .hover(p.hover)
                .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                    tx.instant();
                    s.open(&cid, tx);
                })
                .child(glyph)
                .child(
                    col()
                        .key("subagent-pane-text")
                        .min_w(0.0)
                        .gap(1.0)
                        .child(text(item.label).font(LABEL).color(p.text).truncate().shrink())
                        .child(meta),
                );
            let cancel_id = item.id.clone();
            let close = running.then(|| {
                row()
                    .key("subagent-pane-cancel")
                    .role("button")
                    .label(t!("subagent.pane.cancel"))
                    .size(24.0, 24.0)
                    .center()
                    .radius(6.0)
                    .hover(p.hover)
                    .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                        tx.instant();
                        cancel(s, &cancel_id);
                    })
                    .child(icon(&ic::XMARK_SMALL, 14.0).color(p.icon_muted))
            });
            col_list = col_list.child(
                row()
                    .key("subagent-pane-row")
                    .w_full()
                    .gap(2.0)
                    .center_y()
                    .radius(8.0)
                    .hover(p.hover)
                    .child(open)
                    .children(close),
            );
        }
        col_list
    };

    col()
        .key("subagent-pane")
        .w(272.0)
        .shrink()
        .h_full()
        .radius(10.0)
        .fill(p.bg_base)
        .border(0.5, p.border)
        .elevate(p.raised)
        .clip_soft(0.0)
        .child(header)
        .child(body)
}