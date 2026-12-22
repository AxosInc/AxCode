
pub fn shed() {
    let Some(layers) = std::env::var_os("__COMPAT_LAYER") else { return };
    let layers = layers.to_string_lossy();
    let kept: Vec<&str> = layers.split_whitespace().filter(|layer| !matches!(*layer, "DetectorsAppHealth" | "Installer")).collect();
    if kept.len() == layers.split_whitespace().count() {
        return;
    }
    rune::marks::note("compat.layer", "inherited");
    #[allow(unsafe_code)]
    unsafe {
        if kept.is_empty() { std::env::remove_var("__COMPAT_LAYER") } else { std::env::set_var("__COMPAT_LAYER", kept.join(" ")) }
    }
}