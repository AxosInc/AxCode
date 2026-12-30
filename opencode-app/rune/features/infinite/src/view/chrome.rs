use rune::{Color, El, Tx, col, el, row, rule, text};

use opencode_ui::palette::{Pal};
use opencode_ui::popup::{Item, Menu, MenuButton as _, PopupHost};
use crate::{DialogKind, InfiniteHost, MODES, format_compact, format_exact, mode_label};
use super::{PILL_TEXT, SMALL, bar_btn, chip};

use opencode_ui::focus::FocusExt;
use opencode_ui::popup::{self};
pub fn header_tokens<H: InfiniteHost + PopupHost + 'static>(
    s: &H,
    p: &Pal,
    compact: bool,
) -> El {
    let st = s.infinite();
    let stats = &st.token_stats;
    let all_compact = format_compact(stats.all_time.total);
    let ip_compact = format_compact(stats.ip_tokens.total);
    let label = if compact {
        format!("{all_compact} · {ip_compact}")
    } else {
        format!("Total {all_compact} · IP {ip_compact}")
    };
    let ip_label = if stats.ip.is_empty() {
        "IP".to_string()
    } else {
        format!("IP ({})", stats.ip)
    };
    let tip = format!(
        "Total: {} · {ip_label}: {}",
        format_exact(stats.all_time.total),
        format_exact(stats.ip_tokens.total)
    );
    let open = s.popup().open_at("infinite-tokens");

    row()
        .key("infinite-tokens")
        .role("button")
        .label(tip.clone())
        .help(tip)
        .h(26.0)
        .px(7.0)
        .radius(6.0)
        .center_y()
        .focus_default(p)
        .fill(if open { p.pressed } else { Color::TRANSPARENT })
        .hover(if open { Color::TRANSPARENT } else { p.hover })
        .press(p.pressed)
        .menu_button("infinite-tokens", |s: &mut H, tx: &mut Tx| {
            crate::refresh_tokens_now(s);
            let stats = s.infinite().token_stats.clone();
            let ip_title = if stats.ip.is_empty() {
                "Current IP".to_string()
            } else {
                format!("IP ({})", stats.ip)
            };
            let menu = Menu::new("Token usage")
                .min_width(248.0)
                .item_end(12.0)
                .align(rune::Align::End)
                .item(Item::new("hdr-all", "Total (All-time)").medium().note(format_exact(stats.all_time.total)).detail())
                .item(Item::new("all-in", "Input").note(format_exact(stats.all_time.input)).detail())
                .item(Item::new("all-out", "Output").note(format_exact(stats.all_time.output)).detail())
                .item(Item::new("all-reas", "Reasoning").note(format_exact(stats.all_time.reasoning)).detail())
                .item(Item::new("all-cache", "Cache read").note(format_exact(stats.all_time.cache_read)).detail())
                .separator()
                .item(Item::new("hdr-ip", ip_title).medium().note(format_exact(stats.ip_tokens.total)).detail())
                .item(Item::new("ip-in", "Input").note(format_exact(stats.ip_tokens.input)).detail())
                .item(Item::new("ip-out", "Output").note(format_exact(stats.ip_tokens.output)).detail())
                .item(Item::new("ip-reas", "Reasoning").note(format_exact(stats.ip_tokens.reasoning)).detail())
                .item(Item::new("ip-cache", "Cache read").note(format_exact(stats.ip_tokens.cache_read)).detail())
                .item(Item::new("ip-count", "Tracked IPs").note(format_exact(stats.ip_count)).detail())
                .hug();
            popup::open_drawn(s, menu, "infinite-tokens", tx, |_, _, _| {});
        })
        .child(text(label).font(PILL_TEXT.features("\"tnum\"")).color(p.faint))
}

fn mini_switch(p: &Pal, key: &str, on: bool) -> El {
    // Sizes and colours follow packages/app/src/shell/infinite-bar.css (26×14 track, 10px thumb).
    row()
        .key(key)
        .size(26.0, 14.0)
        .radius(7.0)
        .center_y()
        .shrink()
        .fill(if on { p.success } else { p.pressed })
        .child(
            el()
                .key(format!("{key}-thumb"))
                .ml(if on { 14.0 } else { 2.0 })
                .size(10.0, 10.0)
                .radius(5.0)
                .fill(if on { Color::WHITE } else { p.icon_faint }),
        )
}

pub fn bottom_bar<H: InfiniteHost + 'static>(s: &H, p: &Pal) -> El {
    let st = s.infinite();
    let busy = st.busy;
    let show_all = st.show_all_modes;

    let mut modes_row = row()
        .key("infinite-mode-group")
        .shrink()
        .min_w(0.0)
        .flex_wrap()
        .gaps(4.0, 3.0)
        .padding(2.0)
        .radius(8.0)
        .fill(p.layer1)
        .center_y();

    for (id, label, help) in MODES {
        if !show_all && *id != "AUTO" && *id != "NONE" {
            continue;
        }
        let active = st.selected == *id || (*id != "AUTO" && st.selected != "AUTO" && st.mode == *id);
        let choice = (*id).to_string();
        let locked = busy && *id != "NONE";
        let mut c = chip::<H>(p, &format!("inf-mode-{id}"), label, active, locked, help);
        if !locked {
            c = c.on_press_tx(move |s: &mut H, tx: &mut Tx| {
                tx.instant();
                crate::select_mode(s, choice.clone());
            });
        }
        modes_row = modes_row.child(c);
    }

    let adv_btn = bar_btn(
        p,
        "inf-adv-toggle",
        if show_all { "Fewer" } else { "Advanced" },
        false,
    )
    .help(if show_all {
        "Show only Auto and None".to_string()
    } else {
        "Show every connection mode here, not only in Status".to_string()
    })
    .on_press_tx(|s: &mut H, tx: &mut Tx| {
        tx.instant();
        crate::toggle_show_all_modes(s);
    });

    let status_btn = bar_btn(p, "inf-status-btn", "Status", false)
        .help("What works on this computer, and the fix if something does not.".to_string())
        .on_press_tx(|s: &mut H, tx: &mut Tx| {
            tx.instant();
            crate::open_dialog(s, DialogKind::Status);
        });

    let mut new_ip_btn = bar_btn(p, "inf-newip-btn", "Change IP", busy).help(
        "Free limit reached? Same connection, a different IP, checked before it is used. Keeps your chat and your sign-in."
            .to_string(),
    );
    if !busy {
        new_ip_btn = new_ip_btn.on_press_tx(|s: &mut H, tx: &mut Tx| {
            tx.instant();
            crate::new_ip_now(s);
        });
    }

    let auto_on = st.auto_rotate;
    let auto_btn = row()
        .key("inf-auto-toggle")
        .role("button")
        .label("Auto-rotate")
        .help("Rotates the IP when a limit error shows up or the connection drops. Keeps your session.".to_string())
        .h(26.0)
        .px(10.0)
        .radius(6.0)
        .gap(6.0)
        .center_y()
        .focus_inset(p)
        .fill(p.layer2)
        .hover(p.hover)
        .press(p.pressed)
        .on_press_tx(|s: &mut H, tx: &mut Tx| {
            tx.instant();
            crate::toggle_auto_rotate(s);
        })
        .child(mini_switch(p, "inf-auto-switch", auto_on))
        .child(text("Auto-rotate").font(SMALL).color(p.text));

    let jb_on = st.auto_jb;
    let auto_jb_btn = row()
        .key("inf-autojb-toggle")
        .role("button")
        .label("Auto JB")
        .help("Auto JB: carries the instruction set chosen in Settings › Auto JB on every request while this is on.".to_string())
        .h(26.0)
        .px(10.0)
        .radius(6.0)
        .gap(6.0)
        .center_y()
        .focus_inset(p)
        .fill(p.layer2)
        .hover(p.hover)
        .press(p.pressed)
        .on_press_tx(|s: &mut H, tx: &mut Tx| {
            tx.instant();
            crate::toggle_auto_jb(s);
        })
        .child(mini_switch(p, "inf-autojb-switch", jb_on))
        .child(text("Auto JB").font(SMALL).color(p.text));

    let settings_btn = bar_btn(p, "inf-settings-btn", "Settings", false)
        .help("Connection options, appearance and window size.".to_string())
        .on_press_tx(|s: &mut H, tx: &mut Tx| {
        tx.instant();
        crate::open_dialog(s, DialogKind::SettingsBasic);
    });

    let dot_color = if busy {
        p.warning
    } else if st.status_ok == Some(false) {
        p.danger
    } else {
        p.success
    };
    let mode_text = if st.selected == "AUTO" {
        format!("Auto · {}", mode_label(&st.mode))
    } else {
        mode_label(&st.mode).to_string()
    };
    let busy_word = if st.status_message.starts_with("Switching connection")
        || st.status_message == "Finding a working route…"
    {
        "Connecting…"
    } else {
        "Changing IP…"
    };
    let summary = if st.verbose_status {
        let mut parts = vec![mode_text];
        if !st.current_ip.is_empty() {
            parts.push(format!("IP {}", st.current_ip));
        }
        if busy {
            parts.push(busy_word.to_string());
        } else if !st.status_message.is_empty() {
            parts.push(st.status_message.clone());
        }
        parts.join(" · ")
    } else {
        let state_word = if busy {
            busy_word
        } else if st.status_ok == Some(false) {
            "Not connected"
        } else {
            "Working"
        };
        format!("{mode_text} · {state_word}")
    };

    let status_pill = row()
        .key("infinite-bar-status")
        .gap(6.0)
        .center_y()
        .shrink()
        .min_w(0.0)
        .child(el().key("infinite-status-dot").size(8.0, 8.0).radius(4.0).fill(dot_color))
        .child(text(summary).font(SMALL).color(p.faint).truncate().shrink());

    let status_slot = row()
        .key("infinite-bar-status-slot")
        .grow(1.0)
        .min_w(140.0)
        .justify_end()
        .center_y()
        .child(status_pill);

    let content = row()
        .key("infinite-bar-row")
        .w_full()
        .min_h(34.0)
        .px(12.0)
        .py(6.0)
        .gaps(6.0, 8.0)
        .flex_wrap()
        .center_y()
        .fill(p.bg_deep)
        .child(modes_row)
        .child(adv_btn)
        .child(status_btn)
        .child(new_ip_btn)
        .child(auto_btn)
        .child(auto_jb_btn)
        .child(settings_btn)
        .child(status_slot);

    col()
        .key("infinite-bar")
        .w_full()
        .child(rule(0.5, p.border_muted))
        .child(content)
}

