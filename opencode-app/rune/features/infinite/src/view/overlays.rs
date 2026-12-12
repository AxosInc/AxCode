use rune::{El, Tx, col, el, icon, row, text};

use opencode_ui::palette::{Pal};
use opencode_ui::widgets::{BODY_MED};
use crate::InfiniteHost;
use super::{SMALL, scale_alpha};

use opencode_ui::focus::FocusExt;
pub(crate) const WIN_MIC: rune::Icon = rune::Icon {
    name: "infinite-win-mic",
    view: 16.0,
    body: r#"<path d="M8 1.5C6.89543 1.5 6 2.39543 6 3.5V8C6 9.10457 6.89543 10 8 10C9.10457 10 10 9.10457 10 8V3.5C10 2.39543 9.10457 1.5 8 1.5Z" stroke="currentColor"/><path d="M3.5 7.5V8C3.5 10.4853 5.51472 12.5 8 12.5C10.4853 12.5 12.5 10.4853 12.5 8V7.5" stroke="currentColor" stroke-linecap="square"/><path d="M8 12.5V14.5" stroke="currentColor" stroke-linecap="square"/>"#,
};

pub fn recovery_banner<H: InfiniteHost + 'static>(s: &H, p: &Pal) -> Option<El> {
    let st = s.infinite();
    if !st.recovering {
        return None;
    }
    let base_bg = crate::parse_hex_color(&st.look.recovery_color).unwrap_or(p.bg_accent);
    let fill_c = scale_alpha(base_bg, st.look.recovery_opacity);
    let border_c = crate::parse_hex_color(&st.look.recovery_color).unwrap_or(p.danger);
    let detail = if st.recovery_message.is_empty() {
        "Free limit reached. Changing the IPâ€¦".to_string()
    } else {
        st.recovery_message.clone()
    };
    Some(
        col()
            .key("infinite-recovery-banner")
            .w_full()
            .max_w(720.0)
            .mb(8.0)
            .gap(4.0)
            .child(
                row()
                    .w_full()
                    .center()
                    .gap(6.0)
                    .child(el().size(8.0, 8.0).radius(4.0).fill(p.danger))
                    .child(text("Changing exit IPâ€¦").font(BODY_MED).color(p.text)),
            )
            .child(
                row()
                    .w_full()
                    .px(12.0)
                    .py(8.0)
                    .radius(8.0)
                    .center()
                    .fill(fill_c)
                    .border(0.5, border_c)
                    .child(text(detail).font(SMALL).color(p.text).wrap()),
            ),
    )
}

pub fn dictate_button<H: InfiniteHost + 'static>(
    s: &H,
    p: &Pal,
    on_before_dictate: impl Fn(&mut H, &mut Tx) + 'static,
) -> Option<El> {
    if !s.infinite().win_dictation || !cfg!(target_os = "windows") {
        return None;
    }
    Some(
        row()
            .key("infinite-win-dictate")
            .role("button")
            .label("Dictate with Windows voice typing")
            .help("Dictate with Win+H, then press Enter to send")
            .help_above()
            .size(28.0, 28.0)
            .radius(6.0)
            .center()
            .focus_inset(p)
            .hover(p.hover)
            .press(p.pressed)
            .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                on_before_dictate(s, tx);
                crate::dictate_now(s);
            })
            .child(icon(&WIN_MIC, 16.0).color(p.icon_muted)),
    )
}
