
pub(crate) mod key_band {
    use opencode_kernel::KeyBand;

    pub const POPUP: KeyBand = KeyBand::new("keys.popup");
    pub const MODAL: KeyBand = KeyBand::new("keys.modal");
    pub const MID: KeyBand = KeyBand::new("keys.mid");
    pub const LOW: KeyBand = KeyBand::new("keys.low");

    pub const ALL: &[KeyBand] = &[POPUP, MODAL, MID, LOW];
}

pub(crate) mod layer {
    use opencode_kernel::OverlayLayer;

    use super::key_band;

    pub const SURFACE_POPOVER: OverlayLayer = OverlayLayer::new("layer.surface_popover", key_band::LOW);
    pub const SWITCHER: OverlayLayer = OverlayLayer::new("layer.switcher", key_band::LOW);
    pub const MEDIA_LIGHTBOX: OverlayLayer = OverlayLayer::new("layer.media_lightbox", key_band::MID);
    pub const ACTION_DIALOG: OverlayLayer = OverlayLayer::new("layer.action_dialog", key_band::MID);
    pub const FLOATING_CHROME: OverlayLayer = OverlayLayer::new("layer.floating_chrome", key_band::MID);
    pub const DIALOG: OverlayLayer = OverlayLayer::new("layer.dialog", key_band::MODAL);
    pub const ELEVATED_DIALOG: OverlayLayer = OverlayLayer::new("layer.elevated_dialog", key_band::MODAL);
    pub const CHROME_POPUP: OverlayLayer = OverlayLayer::new("layer.chrome_popup", key_band::POPUP);
    pub const PLUGIN_TOP: OverlayLayer = OverlayLayer::new("layer.plugin_top", key_band::MODAL);
    pub const TOAST: OverlayLayer = OverlayLayer::new("layer.toast", key_band::POPUP);

    pub const ALL: &[OverlayLayer] = &[
        SURFACE_POPOVER,
        SWITCHER,
        MEDIA_LIGHTBOX,
        ACTION_DIALOG,
        FLOATING_CHROME,
        DIALOG,
        ELEVATED_DIALOG,
        CHROME_POPUP,
        PLUGIN_TOP,
        TOAST,
    ];
}

pub(crate) mod escape_band {
    use opencode_kernel::EscapeBand;

    pub const CHROME: EscapeBand = EscapeBand::new("escape.chrome");
    pub const SESSION_ACTION: EscapeBand = EscapeBand::new("escape.session_action");
    pub const PAGE_POPOVER: EscapeBand = EscapeBand::new("escape.page_popover");
    pub const FALLBACK: EscapeBand = EscapeBand::new("escape.fallback");

    pub const ALL: &[EscapeBand] = &[CHROME, SESSION_ACTION, PAGE_POPOVER, FALLBACK];
}