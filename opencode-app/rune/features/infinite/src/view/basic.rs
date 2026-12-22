use rune::{El, Tx, col, row, text};
use rune_kit::{ButtonVariant, TextInput};

use opencode_ui::palette::{Pal, kit};
use opencode_ui::widgets::{button};
use crate::InfiniteHost;
use super::{SMALL, widgets::card_box, widgets::status_dot_note, widgets::toggle_row};

pub(crate) fn basic_settings_body<H: InfiniteHost + 'static>(s: &H, p: &Pal) -> El {
    let st = s.infinite();
    let busy = st.busy;

    let mut history_col = col().key("inf-history-list").w_full().gap(4.0);
    if st.history.is_empty() {
        history_col = history_col.child(text("No changes yet.").font(SMALL).color(p.faint));
    } else {
        for (idx, h) in st.history.iter().enumerate() {
            let outcome = if h.ok { "ok" } else { "failed" };
            let ip_part = if h.ip.is_empty() { String::new() } else { format!(" Â· IP {}", h.ip) };
            history_col = history_col.child(
                text(format!("{} Â· {} Â· {}{}", h.time_label, h.mode, outcome, ip_part))
                    .key(format!("inf-hist-{idx}"))
                    .font(SMALL)
                    .color(if h.ok { p.muted } else { p.danger }),
            );
        }
    }

    let mut country_row = row()
        .w_full()
        .gap(10.0)
        .wrap()
        .center_y()
        .child(
            TextInput::new(&st.country_input)
                .placeholder("Any")
                .label("Country")
                .width(Some(96.0))
                .height(34.0)
                .on_edit(|s: &mut H| &mut s.infinite_mut().country_input)
                .build(kit(p)),
        )
        .child(
            button("Save", ButtonVariant::Ghost)
                .disabled(busy)
                .on_press_tx(|s: &mut H, tx: &mut Tx| {
                    tx.instant();
                    crate::save_country(s);
                })
                .build(kit(p)),
        );
    if let Some(note) = &st.country_note {
        country_row = country_row.child(text(note.clone()).font(SMALL).color(p.muted));
    }

    let attempts_row = row()
        .w_full()
        .gap(10.0)
        .wrap()
        .center_y()
        .child(
            TextInput::new(&st.attempts_input)
                .placeholder("15")
                .label("Attempts")
                .width(Some(80.0))
                .height(34.0)
                .on_edit(|s: &mut H| &mut s.infinite_mut().attempts_input)
                .build(kit(p)),
        )
        .child(text("IPs to try per rotation").font(SMALL).color(p.muted))
        .child(
            button("Save", ButtonVariant::Ghost)
                .disabled(busy)
                .on_press_tx(|s: &mut H, tx: &mut Tx| {
                    tx.instant();
                    crate::save_text_options(s);
                })
                .build(kit(p)),
        );


    let mut reset_row = row().w_full().gap(12.0).wrap().center_y().child(
        button("Restore defaults", ButtonVariant::Ghost)
            .disabled(busy)
            .on_press_tx(|s: &mut H, tx: &mut Tx| {
                tx.instant();
                crate::restore_defaults_now(s);
            })
            .build(kit(p)),
    );
    if let Some((ok, msg)) = &st.reset_note {
        reset_row = reset_row.child(status_dot_note(p, *ok, msg));
    }

    col()
        .key("inf-basic-body")
        .w_full()
        .gap(18.0)
        .child(card_box(
            p,
            "inf-card-modes",
            "Advanced mode",
            "Off: only Auto and None show in the bottom bar.",
            toggle_row::<H>(
                p,
                "inf-t-all",
                "Show every connection",
                "Adds WARP, Tor, Proxy, SOCKS5, Psiphon, Lantern, URnetwork, Mullvad and Windscribe, plus the Advanced tab.",
                st.show_all_modes,
                |s, tx| {
                    tx.instant();
                    crate::toggle_show_all_modes(s);
                },
            ),
        ))
        .child(card_box(
            p,
            "inf-card-country",
            "Exit country",
            "Two letters, like ES or DE, for proxies from that country. Leave empty for any country.",
            country_row,
        ))
        .child(card_box(
            p,
            "inf-card-speed",
            "Speed",
            "Fast mode sends \"continue\" as soon as the IP changes, without checking it first: about 3 to 4 s instead of about 7 s. If the new IP is already limited, the chat hits the limit again and rotates again.",
            toggle_row::<H>(
                p,
                "inf-t-fast",
                "Fast mode",
                "",
                st.fast_rotate,
                |s, tx| {
                    tx.instant();
                    crate::toggle_fast_rotate(s);
                },
            ),
        ))
        .child(card_box(
            p,
            "inf-card-attempts",
            "Auto-rotate attempts",
            "How many new IPs Auto-rotate tries, each checked on a temporary session, before it stops and tells you. More attempts find a free IP more often but can take longer. 15 to 50, default 15.",
            attempts_row,
        ))
        .child(card_box(
            p,
            "inf-card-history",
            "Recent connection changes",
            "The last ten changes on this computer. Nothing is sent anywhere.",
            history_col,
        ))
        .child(card_box(
            p,
            "inf-card-reset",
            "Reset",
            "Puts back the free proxy list, turns Auto-rotate on and Fast mode off, and removes your background and text color.",
            reset_row,
        ))
        .child(card_box(
            p,
            "inf-card-verbose",
            "Status detail",
            "The text in the bottom-right corner of the bottom bar.",
            toggle_row::<H>(
                p,
                "inf-t-verbose",
                "Full detail",
                "On: IP, timings and what was resumed. Off: the connection and a one-word state.",
                st.verbose_status,
                |s, tx| {
                    tx.instant();
                    crate::toggle_verbose_status(s);
                },
            ),
        ))
        .child(card_box(
            p,
            "inf-card-dictate",
            "Voice dictation",
            "Windows voice typing (Win+H) inside the message box. Press Enter yourself to send.",
            toggle_row::<H>(
                p,
                "inf-t-dictate",
                "Microphone next to Send",
                "Talk and your words are typed into the message you are writing.",
                st.win_dictation,
                |s, tx| {
                    tx.instant();
                    crate::toggle_win_dictation(s);
                },
            ),
        ))
}

