use rune::{Color, El, FileDialogOptions, Tx, col, el, row, rule, text};
use rune_kit::{ButtonVariant, TextInput};

use opencode_ui::palette::{Pal, kit};
use opencode_ui::widgets::{BODY, BODY_MED, button};
use crate::InfiniteHost;
use super::{SMALL, chip, widgets::card_box, widgets::status_dot_note};

pub(crate) fn advanced_settings_body<H: InfiniteHost + 'static>(s: &H, p: &Pal) -> El {
    let st = s.infinite();
    let busy = st.busy;

    let mut warp_col = col().key("inf-warp-engine-col").w_full().gap(10.0);
    for (val, title, hint) in [
        ("auto", "Automatic", "The Cloudflare app when it is installed, the built-in tunnel otherwise."),
        ("builtin", "Built into OpenCode", "Nothing to install: the tunnel registers itself and changes the IP on rotation."),
        ("client", "Cloudflare app", "Uses the installed WARP client and its proxy on port 40000; falls back to the built-in tunnel if it is absent."),
    ] {
        let active = st.warp_engine == val;
        let engine = val;
        warp_col = warp_col.child(
            row()
                .key(format!("inf-warp-{val}"))
                .role("button")
                .w_full()
                .px(16.0)
                .py(12.0)
                .gap(12.0)
                .radius(10.0)
                .fill(p.layer2)
                .hover(p.hover)
                .press(p.pressed)
                .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                    tx.instant();
                    crate::set_warp_engine(s, engine);
                })
                .child(
                    el().size(16.0, 16.0)
                        .mt(2.0)
                        .radius(8.0)
                        .fill(if active { p.bg_accent } else { Color::TRANSPARENT })
                        .border(1.0, if active { p.bg_accent } else { p.border_muted }),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text(title.to_owned()).font(BODY_MED).color(p.text))
                        .child(text(hint.to_owned()).font(SMALL).color(p.faint).w_full().wrap()),
                ),
        );
    }
    if let Some(note) = &st.warp_note {
        warp_col = warp_col.child(text(note.clone()).font(SMALL).color(p.muted).wrap());
    }
    if st.warp_engine == "builtin" {
        warp_col = warp_col.child(crate::pool::panel(s, p));
    }

    let proxy_file_btn = button("Choose fileâ€¦", ButtonVariant::Ghost)
        .disabled(busy)
        .on_press_tx(|_s: &mut H, tx: &mut Tx| {
            let options = FileDialogOptions {
                title: "Select proxy list (.txt, .csv, .list)".into(),
                ..Default::default()
            }
            .filter("Proxy lists", &["txt", "csv", "list"]);
            tx.open_file(options, |s: &mut H, result, _| {
                if let Ok(Some(path)) = result {
                    crate::load_proxy_file(s, &path);
                }
            });
        })
        .build(kit(p));

    let fetch_url_btn = button("Add", ButtonVariant::Ghost)
        .disabled(busy || st.proxy_url_input.text.trim().is_empty())
        .on_press_tx(|s: &mut H, tx: &mut Tx| {
            tx.instant();
            crate::fetch_proxy_url(s);
        })
        .build(kit(p));

    let proxy_save_btn = chip::<H>(p, "inf-proxy-save", "Save", true, busy, "").on_press_tx(|s: &mut H, tx: &mut Tx| {
        tx.instant();
        crate::save_proxies_section(s);
    });
    let free_list_btn = button("Use free list", ButtonVariant::Ghost)
        .disabled(busy)
        .on_press_tx(|s: &mut H, tx: &mut Tx| {
            tx.instant();
            crate::use_free_proxy_list(s);
        })
        .build(kit(p));

    let mut proxy_actions = row().w_full().gap(10.0).wrap().center_y().child(proxy_save_btn).child(free_list_btn);
    if let Some((ok, msg)) = &st.proxy_note {
        proxy_actions = proxy_actions.child(status_dot_note(p, *ok, msg));
    }

    let mut rotate_actions = row().w_full().gap(10.0).wrap().center_y().child(
        chip::<H>(p, "inf-rot-save", "Save", true, busy, "").on_press_tx(|s: &mut H, tx: &mut Tx| {
            tx.instant();
            crate::save_rotate_url_section(s);
        }),
    );
    if let Some(msg) = &st.rotate_url_note {
        rotate_actions = rotate_actions.child(text(msg.clone()).font(SMALL).color(p.faint));
    }

    let mut socks_actions = row().w_full().gap(10.0).wrap().center_y().child(
        chip::<H>(p, "inf-socks-save", "Save", true, busy, "").on_press_tx(|s: &mut H, tx: &mut Tx| {
            tx.instant();
            crate::save_socks_section(s);
        }),
    );
    if let Some(msg) = &st.socks_note {
        socks_actions = socks_actions.child(text(msg.clone()).font(SMALL).color(p.muted));
    }

    let used_ips_actions = row()
        .w_full()
        .gap(10.0)
        .wrap()
        .center_y()
        .child(
            button(
                format!(
                    "Forget {} used {}",
                    st.burned_count,
                    if st.burned_count == 1 { "IP" } else { "IPs" }
                ),
                ButtonVariant::Ghost,
            )
            .disabled(busy || st.burned_count == 0)
            .on_press_tx(|s: &mut H, tx: &mut Tx| {
                tx.instant();
                crate::clear_burned_now(s);
            })
            .build(kit(p)),
        );

    let mut vpn_actions = row().w_full().gap(10.0).wrap().center_y().child(
        chip::<H>(p, "inf-vpn-save", "Save", true, busy, "").on_press_tx(|s: &mut H, tx: &mut Tx| {
            tx.instant();
            crate::save_vpn_section(s);
        }),
    );
    if let Some(msg) = &st.vpn_note {
        vpn_actions = vpn_actions.child(text(msg.clone()).font(SMALL).color(p.faint));
    }

    col()
        .key("inf-advanced-body")
        .w_full()
        .gap(18.0)
        .child(card_box(
            p,
            "inf-card-warp",
            "WARP",
            "Two ways to reach Cloudflare: their app, or the tunnel that ships inside OpenCode.",
            warp_col,
        ))
        .child(card_box(
            p,
            "inf-card-proxies",
            "Proxies",
            "One proxy or a whole list: host:port, host:port:user:password or http://user:password@host:port, separated by lines, spaces or commas. HTTP proxies only; SOCKS5 goes in its own box below. A rotating proxy goes in the list too. Empty means the free list. Used by the Proxy choice in the bottom bar.",
            col()
                .w_full()
                .gap(12.0)
                .child(text("From a file").font(BODY_MED).color(p.text))
                .child(row().gap(10.0).center_y().child(proxy_file_btn).child(text(".txt, .csv or .list, one proxy per line").font(SMALL).color(p.faint)))
                .child(text("From a URL").font(BODY_MED).color(p.text))
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(
                            col().grow(1.0).min_w(0.0).child(
                                TextInput::new(&st.proxy_url_input)
                                    .placeholder("https://example.com/proxies.txt  or  http://host:3128")
                                    .label("Proxy list URL")
                                    .width(None)
                                    .height(34.0)
                                    .on_edit(|s: &mut H| &mut s.infinite_mut().proxy_url_input)
                                    .build(kit(p)),
                            ),
                        )
                        .child(fetch_url_btn),
                )
                .child(text("Your list").font(BODY_MED).color(p.text))
                .child(
                    TextInput::new(&st.proxy_input)
                        .placeholder("127.0.0.1:8080\nhttp://user:password@host:3128")
                        .label("Your proxy list")
                        .width(None)
                        .height(92.0)
                        .on_edit(|s: &mut H| &mut s.infinite_mut().proxy_input)
                        .build(kit(p)),
                )
                .child(proxy_actions)
                .child(text("With a list, Auto-rotate moves to another proxy of it. A single proxy cannot change the IP unless the provider rotates it.").font(SMALL).color(p.faint).w_full().wrap())
                .child(rule(0.5, p.border_muted))
                .child(text("Change-IP URL (optional)").font(BODY_MED).color(p.text))
                .child(text("Some providers change the IP when a URL is opened. Leave empty if your proxy already changes the IP per request.").font(BODY).color(p.muted).w_full().wrap())
                .child(
                    TextInput::new(&st.rotate_url_input)
                        .placeholder("https://provider.example/rotate?key=â€¦")
                        .label("Change IP URL")
                        .width(None)
                        .height(34.0)
                        .on_edit(|s: &mut H| &mut s.infinite_mut().rotate_url_input)
                        .build(kit(p)),
                )
                .child(rotate_actions),
        ))
        .child(card_box(
            p,
            "inf-card-socks",
            "SOCKS5 servers",
            "What the SOCKS5 choice in the bottom bar connects through: host:port, host:port:user:password, socks5://host:port or socks5://user:password@host:port, one per line. They are only reachable from this computer.",
            col()
                .w_full()
                .gap(10.0)
                .child(
                    TextInput::new(&st.socks_input)
                        .placeholder("host:port\nsocks5://user:password@host:1080")
                        .label("SOCKS5 servers")
                        .width(None)
                        .height(78.0)
                        .on_edit(|s: &mut H| &mut s.infinite_mut().socks_input)
                        .build(kit(p)),
                )
                .child(socks_actions),
        ))
        .child(card_box(
            p,
            "inf-card-used-ips",
            "Used IPs",
            "Moving to another route when this one runs out of clean IPs is what Auto does.",
            col()
                .w_full()
                .gap(10.0)
                .child(used_ips_actions)
                .child(text("A rotation never hands out an IP this run already used. Short lists start over on their own once every entry was used; forget them here to allow a known good one right away.").font(SMALL).color(p.muted).w_full().wrap()),
        ))
        .child(card_box(
            p,
            "inf-card-vpn",
            "VPN locations",
            "Mullvad or Windscribe locations to switch between, separated by commas. Empty means the defaults.",
            col()
                .w_full()
                .gap(10.0)
                .child(
                    TextInput::new(&st.vpn_locations_input)
                        .placeholder("Mullvad: se, de, nl   Windscribe: US-East, UK")
                        .label("VPN locations")
                        .width(None)
                        .height(34.0)
                        .on_edit(|s: &mut H| &mut s.infinite_mut().vpn_locations_input)
                        .build(kit(p)),
                )
                .child(vpn_actions),
        ))
}

