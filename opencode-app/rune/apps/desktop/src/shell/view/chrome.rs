
use std::cell::Cell;

use rune::{ChromeInsets, Color, Titlebar};

use crate::layout_state::TabLayout;

pub(crate) const TITLEBAR_H: f32 = if cfg!(any(target_os = "windows", target_os = "linux")) { 44.0 } else { 48.0 };

const WINDOWS: bool = cfg!(target_os = "windows");

const TOP_ROW_H: f32 = 36.0;
const TOP_ROW_PAD: f32 = 8.0;

const TOP_INSET: f32 = 8.0;
const TOP_INSET_UNDER_ROW: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WindowChrome {
    pub lights_end: f32,
    pub row_h: f32,
    pub row_pad: f32,
    pub caption_w: f32,
    pub hairline: f32,
    pub layout: TabLayout,
    pub narrow: bool,
    pub bottom: bool,
    pub caption_row: bool,
}

thread_local! {
    static CHROME: Cell<WindowChrome> = const {
        Cell::new(WindowChrome { lights_end: 0.0, row_h: 0.0, row_pad: 0.0, caption_w: 0.0, hairline: 1.0, layout: TabLayout::Horizontal, narrow: false, bottom: false, caption_row: WINDOWS })
    };
}

pub(crate) fn titlebar_height(zoom: f32) -> f32 {
    TITLEBAR_H * zoom.max(1.0)
}

pub(crate) fn mac_titlebar(layout: TabLayout, zoom: f32, bottom: bool) -> Titlebar {
    match layout {
        TabLayout::Horizontal if bottom => Titlebar::new((TOP_ROW_H * zoom).round()).traffic_lights(14.0, 14.0),
        TabLayout::Horizontal => Titlebar::new((TOP_ROW_H * zoom).round()).traffic_lights(14.0, (22.0 * zoom - 7.0).round()),
        TabLayout::Vertical | TabLayout::Inbox => Titlebar::new(TITLEBAR_H).traffic_lights((27.0 * zoom - 7.0).round(), (32.0 * zoom - 7.0).round()),
    }
}

pub(crate) fn settings_mac_titlebar() -> Titlebar {
    Titlebar::new(42.0).traffic_lights(14.0, 14.0)
}

#[cfg(target_os = "macos")]
pub(crate) fn saved_mac_titlebar() -> Titlebar {
    let mut settings = crate::settings::load();
    if let Some(layout) = crate::arg("--tab-layout") {
        settings.tab_layout = TabLayout::parse(Some(&layout));
    }
    let zoom = crate::tabs::load_zoom().or_else(|| crate::arg("--zoom").and_then(|z| z.parse::<f32>().ok())).unwrap_or(1.0);
    mac_titlebar(settings.effective_tab_layout(), zoom.clamp(crate::shortcuts::ZOOM_MIN, crate::shortcuts::ZOOM_MAX), false)
}

pub(crate) fn set_chrome(insets: ChromeInsets, zoom: f32, scale: f32, layout: TabLayout, narrow: bool, bottom: bool, notch: bool) {
    let caption_row = WINDOWS || (cfg!(target_os = "linux") && insets.height > 0.0);
    let (row_h, row_pad) = match () {
        _ if caption_row => (titlebar_height(zoom) / zoom, 0.0),
        _ if layout == TabLayout::Horizontal && narrow && !bottom && notch => (TOP_ROW_H + 8.0, TOP_ROW_PAD + 8.0),
        _ if layout == TabLayout::Horizontal => (TOP_ROW_H, TOP_ROW_PAD),
        _ => (0.0, 0.0),
    };
    let hairline = scale.floor().max(1.0) / scale;
    let bottom = narrow && bottom && (WINDOWS || !caption_row);
    let chrome = WindowChrome { lights_end: insets.leading, row_h, row_pad, caption_w: insets.trailing, hairline, layout, narrow, bottom, caption_row };
    CHROME.with(|c| c.set(chrome));
}

pub(crate) fn chrome() -> WindowChrome {
    CHROME.with(Cell::get)
}

impl WindowChrome {
    pub fn top(&self) -> f32 {
        match () {
            _ if self.bottom => 0.0,
            _ if self.row_h > 0.0 && self.row_pad == 0.0 => self.row_h + TOP_INSET_UNDER_ROW,
            _ => self.row_h + TOP_INSET,
        }
    }

    pub fn main_top(&self) -> f32 {
        if self.bottom { 0.0 } else { self.row_h }
    }

    pub fn foot(&self) -> f32 {
        if self.bottom { self.row_h } else { 0.0 }
    }

    pub fn sidebar_header(&self) -> bool {
        self.row_h == 0.0
    }

    pub fn collapsed_slot(&self) -> f32 {
        if !self.sidebar_header() {
            return 0.0;
        }
        if self.lights_end > 0.0 { self.lights_end + 10.0 - 18.0 + 32.0 } else { 32.0 }
    }

    pub fn toggle_space(&self, sidebar_open: bool) -> f32 {
        let slot = self.collapsed_slot();
        if sidebar_open || slot == 0.0 { 0.0 } else { slot - 4.0 }
    }

    pub fn toggle_at(&self, open: bool, w: f32) -> (f32, f32) {
        let x = if open { w - super::INSET_END - 28.0 } else { 18.0 + self.collapsed_slot() - 4.0 - 28.0 };
        (x, 18.0)
    }
}

pub(crate) fn caption_color(bg: Color) -> Color {
    if bg.luminance() < 0.179 { Color::WHITE } else { Color::BLACK }
}