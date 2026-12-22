use rune::{TextEdit, Tx};

use crate::{DialogKind, InfiniteHost, LookSettings, parse_hex_color};
use crate::worker;
use crate::look::{apply_look, reload_bg_image};
use crate::pool_actions::options_snapshot;

#[cfg(not(target_arch = "wasm32"))]
pub fn toggle_show_all_modes(host: &mut dyn InfiniteHost) {
    let st = host.infinite_mut();
    st.show_all_modes = !st.show_all_modes;
    st.look.show_all_modes = st.show_all_modes;
    if !st.show_all_modes && st.dialog == DialogKind::SettingsAdvanced {
        st.dialog = DialogKind::SettingsBasic;
    }
    worker::save_look(&st.look);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn toggle_verbose_status(host: &mut dyn InfiniteHost) {
    let st = host.infinite_mut();
    st.verbose_status = !st.verbose_status;
    st.look.verbose_status = st.verbose_status;
    worker::save_look(&st.look);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn set_rainbow_target(host: &mut dyn InfiniteHost, target: &str) {
    let st = host.infinite_mut();
    st.look.rainbow_target = if target == "background" { "background".into() } else { "text".into() };
    worker::save_look(&st.look);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn apply_fonts(host: &mut dyn InfiniteHost, tx: &mut Tx) {
    let (u, c, t) = {
        let st = host.infinite();
        (
            st.ui_font_input.text.trim().to_string(),
            st.code_font_input.text.trim().to_string(),
            st.terminal_font_input.text.trim().to_string(),
        )
    };
    host.set_appearance_fonts(&u, &c, &t, tx);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_country(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    let raw = st.country_input.text.trim().to_ascii_uppercase();
    if !raw.is_empty() && !(raw.len() == 2 && raw.bytes().all(|b| b.is_ascii_uppercase())) {
        st.country_note = Some("Use two letters, like ES.".into());
        return;
    }
    st.country_input = TextEdit::new(&raw);
    st.country_note = Some(if raw.is_empty() {
        "Any country.".into()
    } else {
        format!("Exit country set to {raw}.")
    });
    st.busy = true;
    let snap = options_snapshot(st);
    worker::spawn_save_options(st.tx.clone(), waker, snap);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn restore_defaults_now(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    st.busy = true;
    st.look.bg_path.clear();
    st.look.text_color.clear();
    st.look.composer_color.clear();
    st.look.composer_border.clear();
    st.look.recovery_color.clear();
    st.text_color_input = TextEdit::new("");
    st.composer_color_input = TextEdit::new("");
    st.composer_border_input = TextEdit::new("");
    st.recovery_color_input = TextEdit::new("");
    st.bg_image = None;
    st.bg_video = None;
    st.reset_note = Some((
        true,
        "Defaults restored: free proxy list, Auto-rotate on, no background, theme colors.".into(),
    ));
    worker::save_look(&st.look);
    worker::spawn_restore_defaults(st.tx.clone(), waker);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_background_file(host: &mut dyn InfiniteHost, path: &std::path::Path) {
    let waker = host.waker();
    let st = host.infinite_mut();
    st.look.bg_path = path.to_string_lossy().into_owned();
    worker::save_look(&st.look);
    reload_bg_image(st, waker);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn clear_background(host: &mut dyn InfiniteHost) {
    let st = host.infinite_mut();
    st.look.bg_path.clear();
    st.bg_image = None;
    st.bg_video = None;
    worker::save_look(&st.look);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn step_dialog_opacity(host: &mut dyn InfiniteHost, delta: i16) {
    let st = host.infinite_mut();
    let next = (st.look.dialog_opacity as i16 + delta).clamp(0, 100) as u8;
    st.look.dialog_opacity = next;
    worker::save_look(&st.look);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn step_bg_opacity(host: &mut dyn InfiniteHost, delta: i16) {
    let st = host.infinite_mut();
    let next = (st.look.bg_opacity as i16 + delta).clamp(0, 100) as u8;
    st.look.bg_opacity = next;
    worker::save_look(&st.look);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn toggle_bg_paused(host: &mut dyn InfiniteHost) {
    let st = host.infinite_mut();
    st.look.bg_paused = !st.look.bg_paused;
    if let Some(player) = &st.bg_video {
        if st.look.bg_paused { player.pause() } else { player.play() }
    }
    worker::save_look(&st.look);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn set_accent_color(host: &mut dyn InfiniteHost, raw: &str) {
    let st = host.infinite_mut();
    let norm = if parse_hex_color(raw).is_some() { raw.trim().to_string() } else { String::new() };
    st.look.accent_color = norm.clone();
    st.accent_color_input = TextEdit::new(&norm);
    worker::save_look(&st.look);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn reset_look(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    let old = &st.look;
    let look = LookSettings {
        bg_path: old.bg_path.clone(),
        modal_w: old.modal_w,
        modal_h: old.modal_h,
        show_all_modes: old.show_all_modes,
        verbose_status: old.verbose_status,
        win_dictation: old.win_dictation,
        ..LookSettings::default()
    };
    worker::save_look(&look);
    apply_look(st, look, waker);
    st.look_note = Some((true, "Look reset to the defaults.".into()));
}

#[cfg(not(target_arch = "wasm32"))]
pub fn export_look(host: &mut dyn InfiniteHost, path: &std::path::Path) {
    let st = host.infinite_mut();
    worker::save_look(&st.look);
    let shared = std::fs::read_to_string(worker::look_file())
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .map(|mut v| {
            if let Some(o) = v.as_object_mut() {
                o.remove("bgPath");
            }
            serde_json::to_string_pretty(&v).unwrap_or_default()
        });
    st.look_note = Some(match shared.map(|text| std::fs::write(path, text)) {
        Some(Ok(())) => (true, format!("Look saved to {}.", path.display())),
        Some(Err(e)) => (false, format!("Could not save the look: {e}")),
        None => (false, "Could not read the current look.".into()),
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub fn import_look(host: &mut dyn InfiniteHost, path: &std::path::Path) {
    let waker = host.waker();
    let st = host.infinite_mut();
    let valid = std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .filter(serde_json::Value::is_object);
    let Some(mut look) = valid else {
        st.look_note = Some((false, "That file is not a saved look.".into()));
        return;
    };
    look["bgPath"] = serde_json::Value::String(st.look.bg_path.clone());
    let raw = look.to_string();
    if let Err(e) = std::fs::write(worker::look_file(), raw) {
        st.look_note = Some((false, format!("Could not apply the look: {e}")));
        return;
    }
    let look = worker::load_look();
    worker::save_look(&look);
    apply_look(st, look, waker);
    st.look_note = Some((true, "Look applied.".into()));
}

#[cfg(not(target_arch = "wasm32"))]
pub fn step_bg_blur(host: &mut dyn InfiniteHost, delta: i16) {
    let st = host.infinite_mut();
    st.look.bg_blur = (st.look.bg_blur as i16 + delta).clamp(0, 100) as u8;
    worker::save_look(&st.look);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn set_bg_fit(host: &mut dyn InfiniteHost, fit: &str) {
    let st = host.infinite_mut();
    st.look.bg_fit = if fit == "fit" { "fit".into() } else { "fill".into() };
    worker::save_look(&st.look);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn step_composer_opacity(host: &mut dyn InfiniteHost, delta: i16) {
    let st = host.infinite_mut();
    let next = (st.look.composer_opacity as i16 + delta).clamp(0, 100) as u8;
    st.look.composer_opacity = next;
    worker::save_look(&st.look);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn step_recovery_opacity(host: &mut dyn InfiniteHost, delta: i16) {
    let st = host.infinite_mut();
    let next = (st.look.recovery_opacity as i16 + delta).clamp(0, 100) as u8;
    st.look.recovery_opacity = next;
    worker::save_look(&st.look);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn apply_modal_size(host: &mut dyn InfiniteHost) {
    let st = host.infinite_mut();
    let w = st.modal_w_input.text.trim().parse::<f32>().unwrap_or(st.look.modal_w).clamp(420.0, 1280.0);
    let h = st.modal_h_input.text.trim().parse::<f32>().unwrap_or(st.look.modal_h).clamp(320.0, 960.0);
    st.look.modal_w = w;
    st.look.modal_h = h;
    st.modal_w_input = TextEdit::new(&(w as u32).to_string());
    st.modal_h_input = TextEdit::new(&(h as u32).to_string());
    worker::save_look(&st.look);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn reset_modal_size(host: &mut dyn InfiniteHost) {
    let st = host.infinite_mut();
    st.look.modal_w = worker::DEFAULT_MODAL_W;
    st.look.modal_h = worker::DEFAULT_MODAL_H;
    st.modal_w_input = TextEdit::new(&(worker::DEFAULT_MODAL_W as u32).to_string());
    st.modal_h_input = TextEdit::new(&(worker::DEFAULT_MODAL_H as u32).to_string());
    worker::save_look(&st.look);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn set_composer_border(host: &mut dyn InfiniteHost, c: &str) {
    let st = host.infinite_mut();
    let norm = if parse_hex_color(c).is_some() { c.trim().to_string() } else { String::new() };
    st.look.composer_border = norm.clone();
    st.composer_border_input = TextEdit::new(&norm);
    worker::save_look(&st.look);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn set_look_colors(host: &mut dyn InfiniteHost, text_c: Option<&str>, comp_c: Option<&str>, rec_c: Option<&str>) {
    let st = host.infinite_mut();
    if let Some(c) = text_c {
        let norm = if parse_hex_color(c).is_some() { c.trim().to_string() } else { String::new() };
        st.look.text_color = norm.clone();
        st.text_color_input = TextEdit::new(&norm);
    }
    if let Some(c) = comp_c {
        let norm = if parse_hex_color(c).is_some() { c.trim().to_string() } else { String::new() };
        st.look.composer_color = norm.clone();
        st.composer_color_input = TextEdit::new(&norm);
    }
    if let Some(c) = rec_c {
        let norm = if parse_hex_color(c).is_some() { c.trim().to_string() } else { String::new() };
        st.look.recovery_color = norm.clone();
        st.recovery_color_input = TextEdit::new(&norm);
    }
    worker::save_look(&st.look);
}
