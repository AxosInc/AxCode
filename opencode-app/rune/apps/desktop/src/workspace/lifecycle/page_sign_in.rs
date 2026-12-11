
#[cfg(target_arch = "wasm32")]
pub(crate) fn can_sign_out() -> bool {
    sign_out_fn().is_some()
}

pub(crate) fn is_page_server(url: &str) -> bool {
    can_sign_out() && crate::arg("--server").is_some_and(|server| server.trim_end_matches('/') == url.trim_end_matches('/'))
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn sign_out() {
    if let Some(f) = sign_out_fn() {
        let _ = f.call0(&wasm_bindgen::JsValue::UNDEFINED);
    }
}

#[cfg(target_arch = "wasm32")]
fn sign_out_fn() -> Option<js_sys::Function> {
    use wasm_bindgen::JsCast;
    let window = web_sys::window()?;
    js_sys::Reflect::get(&window, &"opencodeSignOut".into()).ok()?.dyn_into().ok()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn can_sign_out() -> bool {
    false
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn sign_out() {}