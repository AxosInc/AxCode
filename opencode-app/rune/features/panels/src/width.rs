
use crate::host::PanelsHost;
use crate::state::{BOTTOM_DEFAULT_H, SPLIT_DEFAULT_RATIO, SessionSideState, all_panels};

pub const SESSION_DEFAULT_W: f32 = 600.0;
pub const SESSION_MIN_W: f32 = 400.0;
pub const SIDE_PANE_MIN_W: f32 = 320.0;
const SESSION_FIT_W: f32 = 450.0;
const REVIEW_FIT_W: f32 = 480.0;
const REVIEW_FIT_SPLIT_W: f32 = 800.0;
const ROW_INSET: f32 = 8.0;
const ROW_GAP: f32 = 8.0;

pub fn session_width_max(available: f32, split: bool, resized: bool) -> f32 {
    if resized {
        return SESSION_MIN_W.max(available - SIDE_PANE_MIN_W);
    }
    let pane = if split { REVIEW_FIT_SPLIT_W } else { REVIEW_FIT_W };
    SESSION_FIT_W.max(available - pane)
}

pub fn clamp_session_width(width: f32, available: f32, split: bool, resized: bool) -> f32 {
    width.max(SESSION_MIN_W).min(session_width_max(available, split, resized))
}

pub fn session_row_available(host: &dyn PanelsHost, zoomed_w: f32) -> f32 {
    (zoomed_w - host.sidebar_shown_w() - ROW_INSET * 2.0 - ROW_GAP).max(0.0)
}

fn stored_session_width(host: &dyn PanelsHost) -> (f32, bool) {
    let stored = routed_side(host).and_then(|st| st.session_width);
    (stored.unwrap_or(SESSION_DEFAULT_W), stored.is_some())
}

pub fn side_wide(host: &dyn PanelsHost) -> bool {
    all_panels(host).iter().any(|p| p.is_wide(host))
}

pub fn chat_width(host: &dyn PanelsHost, zoomed_w: f32) -> f32 {
    let (width, resized) = stored_session_width(host);
    clamp_session_width(width, session_row_available(host, zoomed_w), side_wide(host), resized)
}

pub fn side_width(host: &dyn PanelsHost, zoomed_w: f32) -> f32 {
    (session_row_available(host, zoomed_w) - chat_width(host, zoomed_w)).max(0.0)
}

pub fn chat_width_max(host: &dyn PanelsHost, zoomed_w: f32) -> f32 {
    session_width_max(session_row_available(host, zoomed_w), side_wide(host), true)
}

fn routed_side(host: &dyn PanelsHost) -> Option<&SessionSideState> {
    host.panel_session_id().and_then(|id| host.side().sessions.get(id))
}

pub fn split_ratio(host: &dyn PanelsHost) -> f32 {
    routed_side(host).and_then(|st| st.split_ratio).unwrap_or(SPLIT_DEFAULT_RATIO)
}

pub fn bottom_height(host: &dyn PanelsHost) -> f32 {
    routed_side(host).and_then(|st| st.bottom_height).unwrap_or(BOTTOM_DEFAULT_H)
}