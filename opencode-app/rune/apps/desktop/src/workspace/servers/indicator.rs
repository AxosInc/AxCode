
use opencode_servers::health::Indicator;
use rune::{El, el, icon, row};

use crate::palette::Pal;

pub fn mark_ui(p: &Pal, indicator: opencode_ui::popup::Indicator) -> El {
    let ind = match indicator {
        opencode_ui::popup::Indicator::Healthy => Indicator::Healthy,
        opencode_ui::popup::Indicator::Unreachable => Indicator::Unreachable,
        opencode_ui::popup::Indicator::Unknown => Indicator::Unknown,
        opencode_ui::popup::Indicator::Auth => Indicator::Auth,
        opencode_ui::popup::Indicator::Connecting => Indicator::Connecting,
        opencode_ui::popup::Indicator::Incompatible => Indicator::Incompatible,
    };
    mark(p, ind)
}

pub fn mark(p: &Pal, indicator: Indicator) -> El {
    let dot = |color| el().size(6.0, 6.0).my(3.5).radius(3.0).fill(color);
    let slot = || row().w(6.0).h(14.0).center().role("status");
    match indicator {
        Indicator::Healthy => dot(crate::widgets::status_ink(p, "connected")),
        Indicator::Unreachable => dot(crate::widgets::status_ink(p, "failed")),
        Indicator::Unknown => dot(p.icon_faint),
        Indicator::Auth => slot().label_static(opencode_i18n::t!("server.status.authentication")).child(icon(crate::plugin_host::icons::resolve("", "lock"), 12.0).color(p.icon_muted)),
        Indicator::Connecting => slot().label_static(opencode_i18n::t!("server.status.connecting")).child(rune_kit::Loader::new().size(12.0).build(crate::palette::kit(p))),
        Indicator::Incompatible => icon(crate::plugin_host::icons::resolve("", "warning"), 16.0).color(p.v1_icon_warning),
    }
}