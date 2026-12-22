use rune::{El, Tx, col, el, row, text};
use rune_kit::{ButtonVariant};

use opencode_ui::palette::{Pal, kit};
use opencode_ui::widgets::{BODY, BODY_MED, button};
use crate::{DialogKind, InfiniteHost};
use super::{SMALL, chip};

pub(crate) fn status_body<H: InfiniteHost + 'static>(s: &H, p: &Pal) -> El {
    let st = s.infinite();
    let busy = st.busy;

    let fix_btn = chip::<H>(p, "inf-conn-fix", "Fix connection", true, busy, "")
        .on_press_tx(|s: &mut H, tx: &mut Tx| {
            tx.instant();
            crate::fix_connection(s);
        });
    let stop_btn = chip::<H>(
        p,
        "inf-conn-stop",
        "Stop",
        false,
        false,
        "Stops the running connection change so another WARP, Tor or proxy can be chosen without waiting for the four-minute lock.",
    )
    .on_press_tx(|s: &mut H, tx: &mut Tx| {
        tx.instant();
        crate::stop_connection_lock(s);
    });
    let copy_btn = chip::<H>(
        p,
        "inf-status-copy",
        "Copy diagnostics",
        false,
        false,
        "Copies the mode, the options and this route list as text, ready to paste in a report.",
    )
    .on_press_tx(|s: &mut H, tx: &mut Tx| {
        tx.instant();
        let text = crate::diagnostics_text(s.infinite());
        tx.copy_rich(rune::ClipboardContent::new(text));
        let st = s.infinite_mut();
        st.status_message = "Diagnostics copied.".into();
        st.status_ok = Some(true);
    });

    let mut top_row = row()
        .key("inf-status-actions")
        .w_full()
        .gap(10.0)
        .wrap()
        .center_y()
        .child(fix_btn)
        .child(stop_btn)
        .child(copy_btn);
    if !st.status_message.is_empty() {
        let ok = st.status_ok != Some(false);
        top_row = top_row.child(
            text(st.status_message.clone())
                .font(BODY)
                .color(if ok { p.muted } else { p.danger })
                .wrap(),
        );
    }

    let mut routes_col = col().key("inf-route-list").w_full().gap(8.0);
    for r in &st.routes {
        if r.advanced && !st.show_all_modes {
            continue;
        }
        let active = st.mode == r.id;
        let id = r.id.clone();
        let mut head = row()
            .gap(8.0)
            .center_y()
            .child(text(r.label.clone()).font(BODY_MED).color(p.text));
        if active {
            head = head.child(text("in use").font(SMALL).color(p.success));
        }
        let action = if active {
            el()
        } else if r.ready {
            button("Use", ButtonVariant::Ghost)
                .disabled(busy)
                .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                    tx.instant();
                    crate::select_mode(s, id.clone());
                })
                .build(kit(p))
        } else if matches!(r.id.as_str(), "MULLVAD" | "WINDSCRIBE" | "PSIPHON" | "LANTERN") {
            text("Not installed").font(SMALL).color(p.faint)
        } else {
            button("Settings", ButtonVariant::Ghost)
                .on_press_tx(|s: &mut H, tx: &mut Tx| {
                    tx.instant();
                    crate::open_dialog(s, DialogKind::SettingsAdvanced);
                })
                .build(kit(p))
        };
        routes_col = routes_col.child(
            row()
                .key(format!("inf-diag-{}", r.id))
                .w_full()
                .px(16.0)
                .py(12.0)
                .gap(12.0)
                .radius(12.0)
                .fill(p.layer1)
                .border(0.5, p.border_muted)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(head)
                        .child(text(r.detail.clone()).font(SMALL).color(p.faint).w_full().wrap()),
                )
                .child(action),
        );
    }

    let mut out = col()
        .key("inf-status-body")
        .w_full()
        .gap(18.0)
        .child(top_row)
        .child(routes_col);
    if !st.show_all_modes {
        out = out.child(
            text("More options (your own proxies, SOCKS5, Psiphon, Lantern, URnetwork, Mullvad, Windscribe) show with Settings, Advanced mode.")
                .font(SMALL)
                .color(p.faint)
                .w_full()
                .wrap(),
        );
    }
    out
}

