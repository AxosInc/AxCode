
use cef::{CefString, ImplSchemeRegistrar, SchemeRegistrar, sys};

pub const PREVIEW_SCHEME: &str = "oc-preview";

pub fn register(registrar: Option<&mut SchemeRegistrar>) {
    let Some(registrar) = registrar else { return };
    use sys::cef_scheme_options_t as O;
    let options = (O::CEF_SCHEME_OPTION_STANDARD as i32)
        | (O::CEF_SCHEME_OPTION_DISPLAY_ISOLATED as i32)
        | (O::CEF_SCHEME_OPTION_SECURE as i32)
        | (O::CEF_SCHEME_OPTION_CORS_ENABLED as i32)
        | (O::CEF_SCHEME_OPTION_FETCH_ENABLED as i32);
    let _ = registrar.add_custom_scheme(Some(&CefString::from(PREVIEW_SCHEME)), options);
}