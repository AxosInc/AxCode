use rune::{TextEdit};
use std::sync::{Arc};

use crate::{InfiniteState, LookSettings};

#[cfg(not(target_arch = "wasm32"))]
pub fn is_video_path(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ["mp4", "m4v", "mov"].iter().any(|v| ext.eq_ignore_ascii_case(v)))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn apply_look(st: &mut InfiniteState, look: LookSettings, waker: Option<rune::Waker>) {
    st.modal_w_input = TextEdit::new(&(look.modal_w as u32).to_string());
    st.modal_h_input = TextEdit::new(&(look.modal_h as u32).to_string());
    st.text_color_input = TextEdit::new(&look.text_color);
    st.composer_color_input = TextEdit::new(&look.composer_color);
    st.composer_border_input = TextEdit::new(&look.composer_border);
    st.recovery_color_input = TextEdit::new(&look.recovery_color);
    st.accent_color_input = TextEdit::new(&look.accent_color);
    st.look = look;
    reload_bg_image(st, waker);
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn reload_bg_image(st: &mut InfiniteState, waker: Option<rune::Waker>) {
    let path = st.look.bg_path.trim().to_string();
    st.bg_video = None;
    if is_video_path(&path) && std::path::Path::new(&path).is_file() {
        st.bg_image = None;
        let player = rune::Player::file(&path);
        player.set_looping(true);
        if !st.look.bg_paused {
            player.play();
        }
        st.bg_video = Some(player);
        return;
    }
    if path.is_empty() {
        st.bg_image = None;
        return;
    }
    let Ok(bytes) = std::fs::read(&path) else {
        st.bg_image = None;
        return;
    };
    let cache = st.bg_cache.get_or_insert_with(|| {
        let w = waker.unwrap_or_else(|| Arc::new(|| {}));
        Arc::new(rune::ImageCache::new(w))
    });
    st.bg_image = Some(cache.load(bytes));
}
