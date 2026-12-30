#![forbid(unsafe_code)]

#[cfg(not(target_arch = "wasm32"))]
pub mod view;
#[cfg(not(target_arch = "wasm32"))]
mod pool;
#[cfg(not(target_arch = "wasm32"))]
mod worker;
#[cfg(not(target_arch = "wasm32"))]
mod actions;
#[cfg(not(target_arch = "wasm32"))]
mod connection;
#[cfg(not(target_arch = "wasm32"))]
mod diagnostics;
#[cfg(not(target_arch = "wasm32"))]
mod host;
#[cfg(not(target_arch = "wasm32"))]
mod lifecycle;
#[cfg(not(target_arch = "wasm32"))]
mod look;
#[cfg(not(target_arch = "wasm32"))]
mod look_actions;
#[cfg(not(target_arch = "wasm32"))]
mod model;
#[cfg(not(target_arch = "wasm32"))]
mod pool_actions;
#[cfg(not(target_arch = "wasm32"))]
mod state;
#[cfg(not(target_arch = "wasm32"))]
pub use infinite_core::host::{HostPaths, set_host_paths};
#[cfg(not(target_arch = "wasm32"))]
pub use worker::{HistoryEntry, LookSettings};
#[cfg(not(target_arch = "wasm32"))]
#[cfg(not(target_arch = "wasm32"))]

use opencode_ui::palette::Pal;
use rune::{El, Key, KeyEvent, TextEdit, Tx};

pub const OVERLAY_ID: &str = "dialog.infinite";

pub use host::InfiniteHost;
#[cfg(not(target_arch = "wasm32"))]
pub use model::{DialogKind, MODES, format_compact, format_exact, mode_label, parse_hex_color};
#[cfg(not(target_arch = "wasm32"))]
pub use look::is_video_path;
#[cfg(not(target_arch = "wasm32"))]
pub use state::InfiniteState;
#[cfg(not(target_arch = "wasm32"))]
pub use lifecycle::{boot, shutdown, poll};
#[cfg(not(target_arch = "wasm32"))]
pub use pool_actions::{rotate_pool};
#[cfg(not(target_arch = "wasm32"))]
pub use connection::{select_mode, rotate_now, new_ip_now, fix_connection, stop_connection_lock, check_ip_now};
#[cfg(not(target_arch = "wasm32"))]
pub use diagnostics::{diagnostics_text, toggle_auto_jb, toggle_auto_rotate};
#[cfg(not(target_arch = "wasm32"))]
pub use actions::{toggle_fast_rotate, set_warp_engine, save_proxies_section, save_rotate_url_section, save_socks_section, save_vpn_section, save_text_options, clear_burned_now, ensure_providers_now, refresh_tokens_now, start_recovering, finish_recovering, toggle_win_dictation, dictate_now, fetch_proxy_url, load_proxy_file, use_free_proxy_list, providers_login_deepai, providers_save_now};
#[cfg(not(target_arch = "wasm32"))]
pub use look_actions::{toggle_show_all_modes, toggle_verbose_status, set_rainbow_target, apply_fonts, save_country, restore_defaults_now, load_background_file, clear_background, step_dialog_opacity, step_bg_opacity, toggle_bg_paused, set_accent_color, reset_look, export_look, import_look, step_bg_blur, set_bg_fit, step_composer_opacity, step_recovery_opacity, apply_modal_size, reset_modal_size, set_composer_border, set_look_colors};

#[cfg(not(target_arch = "wasm32"))]
pub fn recovery_banner<H: InfiniteHost + 'static>(s: &H, p: &Pal) -> Option<El> {
    view::recovery_banner(s, p)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn dictate_button<H: InfiniteHost + 'static>(s: &H, p: &Pal, on_before_dictate: impl Fn(&mut H, &mut Tx) + 'static) -> Option<El> {
    view::dictate_button(s, p, on_before_dictate)
}

pub fn open_dialog(host: &mut dyn InfiniteHost, kind: DialogKind) {
    let was_closed = host.infinite().dialog == DialogKind::Closed;
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (ui_f, code_f, term_f) = host.appearance_fonts();
        let st = host.infinite_mut();
        st.dialog = kind;
        if kind == DialogKind::Personalization {
            st.ui_font_input = TextEdit::new(&ui_f);
            st.code_font_input = TextEdit::new(&code_f);
            st.terminal_font_input = TextEdit::new(&term_f);
        }

    }
    #[cfg(target_arch = "wasm32")]
    {
        host.infinite_mut().dialog = kind;
    }
    if was_closed && kind != DialogKind::Closed {
        host.on_overlay_opened(OVERLAY_ID, None);
    }
    #[cfg(not(target_arch = "wasm32"))]
    if kind != DialogKind::Closed {
        refresh_tokens_now(host);
        let waker = host.waker();
        let tx = host.infinite().tx.clone();
        worker::spawn_refresh_status(tx, waker);
    }
}



pub fn close_dialog(host: &mut dyn InfiniteHost, tx: &mut Tx) {
    if host.infinite().dialog == DialogKind::Closed {
        return;
    }
    tx.instant();
    host.infinite_mut().dialog = DialogKind::Closed;
    host.on_overlay_closed(OVERLAY_ID);
}

pub fn dialog_key(host: &mut dyn InfiniteHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if host.infinite().dialog == DialogKind::Closed {
        return false;
    }
    if ev.key == Key::Escape {
        close_dialog(host, tx);
        return true;
    }
    false
}

#[cfg(not(target_arch = "wasm32"))]
pub fn bottom_bar<H: InfiniteHost + 'static>(s: &H, p: &Pal) -> El {
    view::bottom_bar(s, p)
}

#[cfg(target_arch = "wasm32")]
pub fn bottom_bar<H: InfiniteHost + 'static>(_s: &H, _p: &Pal) -> El {
    rune::col()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn header_tokens<H: InfiniteHost + opencode_ui::popup::PopupHost + 'static>(
    s: &H,
    p: &Pal,
    compact: bool,
) -> El {
    view::header_tokens(s, p, compact)
}

#[cfg(target_arch = "wasm32")]
pub fn header_tokens<H: InfiniteHost + opencode_ui::popup::PopupHost + 'static>(
    _s: &H,
    _p: &Pal,
    _compact: bool,
) -> El {
    rune::col()
}
