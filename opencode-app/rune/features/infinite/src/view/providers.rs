use rune::{El, Tx, col, row, text};
use rune_kit::{ButtonVariant, TextInput};

use opencode_ui::palette::{Pal, kit};
use opencode_ui::widgets::{BODY, button};
use crate::InfiniteHost;
use super::{chip, widgets::card_box};

pub(crate) fn providers_body<H: InfiniteHost + 'static>(s: &H, p: &Pal) -> El {
    let st = s.infinite();
    let busy = st.providers_busy;
    let prov = &st.provider_status;
    let deep_listed = prov["deepai"].as_bool() == Some(true);
    let deep_key = prov["deepaiKey"].as_bool() == Some(true);
    let omni_listed = prov["omniroute"].as_bool() == Some(true);
    let omni_key = prov["omnirouteKey"].as_bool() == Some(true);

    let deep_label = if !deep_listed {
        "not listed"
    } else if deep_key {
        "connected"
    } else {
        "listed â€” sign in"
    };
    let omni_label = if !omni_listed {
        "not listed"
    } else if omni_key {
        "configured"
    } else {
        "listed â€” add a key"
    };

    let login_btn = chip::<H>(
        p,
        "inf-prov-login",
        if busy {
            "Waiting for DeepAIâ€¦"
        } else if deep_key {
            "Sign in again"
        } else {
            "Login with DeepAI"
        },
        true,
        busy,
        "",
    )
    .on_press_tx(|s: &mut H, tx: &mut Tx| {
        tx.instant();
        crate::providers_login_deepai(s);
    });

    let manual_btn = button(
        if st.deepai_manual_key { "Hide API key" } else { "Use an API key instead" },
        ButtonVariant::Ghost,
    )
    .disabled(busy)
    .on_press_tx(|s: &mut H, tx: &mut Tx| {
        tx.instant();
        s.infinite_mut().deepai_manual_key = !s.infinite().deepai_manual_key;
    })
    .build(kit(p));

    let save_btn = chip::<H>(
        p,
        "inf-prov-save",
        if busy { "Savingâ€¦" } else { "Save providers" },
        true,
        busy,
        "",
    )
    .on_press_tx(|s: &mut H, tx: &mut Tx| {
        tx.instant();
        crate::providers_save_now(s);
    });

    let mut deep_col = col()
        .w_full()
        .gap(10.0)
        .child(row().gap(10.0).wrap().child(login_btn).child(manual_btn));
    if st.deepai_manual_key {
        deep_col = deep_col.child(
            TextInput::new(&st.deepai_key_input)
                .secure()
                .placeholder(if deep_key { "Leave empty to keep the saved key" } else { "DeepAI API key" })
                .label("DeepAI API key")
                .width(None)
                .height(34.0)
                .on_edit(|s: &mut H| &mut s.infinite_mut().deepai_key_input)
                .build(kit(p)),
        );
    }

    let mut bottom_row = row().w_full().gap(12.0).wrap().center_y().child(save_btn);
    if let Some((ok, msg)) = &st.providers_note {
        bottom_row = bottom_row.child(
            text(msg.clone())
                .font(BODY)
                .color(if *ok { p.muted } else { p.danger })
                .wrap(),
        );
    }

    col()
        .key("inf-providers-body")
        .w_full()
        .gap(18.0)
        .child(card_box(
            p,
            "inf-prov-deepai",
            &format!("DeepAI  Â·  {deep_label}"),
            "Sign in with your DeepAI account. The browser opens DeepAI, you approve access, and this window saves the resulting account key automatically. No API key is needed.",
            deep_col,
        ))
        .child(card_box(
            p,
            "inf-prov-omniroute",
            &format!("OmniRoute  Â·  {omni_label}"),
            "Put any OpenAI-compatible address: a local OmniRoute such as http://127.0.0.1:20128/v1 or a server. When you save, the app asks that address for its real model list and stores it.",
            col()
                .w_full()
                .gap(10.0)
                .child(
                    TextInput::new(&st.omniroute_url_input)
                        .placeholder("http://127.0.0.1:20128/v1")
                        .label("OmniRoute URL")
                        .width(None)
                        .height(34.0)
                        .on_edit(|s: &mut H| &mut s.infinite_mut().omniroute_url_input)
                        .build(kit(p)),
                )
                .child(
                    TextInput::new(&st.omniroute_key_input)
                        .secure()
                        .placeholder(if omni_key { "Leave empty to keep the saved key" } else { "OmniRoute API key" })
                        .label("OmniRoute API key")
                        .width(None)
                        .height(34.0)
                        .on_edit(|s: &mut H| &mut s.infinite_mut().omniroute_key_input)
                        .build(kit(p)),
                ),
        ))
        .child(bottom_row)
}

