
use opencode_ui::focus::FocusExt as _;
use rune::{El, LocalTime, TextStyle, Transition, Tx, col, el, row, text};

use super::PickerHost;
use super::workspace::{HeaderMenuEvent, dispatch_header_menu};
use crate::palette::Pal;
use crate::popover::{self as pop, MENU};
use crate::style::UI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GoWindow {
    pub percent: f64,
    pub limited: bool,
    pub resets_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GoUsage {
    pub rolling: GoWindow,
    pub weekly: GoWindow,
    pub monthly: GoWindow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GoRow {
    pub window: GoWindowKind,
    pub meter: GoWindow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoWindowKind {
    Rolling,
    Weekly,
    Monthly,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GoMeterStatus {
    Used { percent: f64 },
    Limited { resets_at: i64 },
}

const DASHES: usize = 7;
const BAR_W: f32 = (DASHES * 4 - 2) as f32;
const DASH_H: f32 = 4.0;
const BAR_H: f32 = DASH_H + 4.0;
const POPOVER_MIN_W: f32 = 288.0;

const TRIGGER_TEXT: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0).features("\"tnum\", \"lnum\"");
const RESET_TEXT: TextStyle = TextStyle::new(11.0, 530.0).lh(16.0).tracking(0.05);
const PERCENT_TEXT: TextStyle = TextStyle::new(11.0, 530.0).lh(11.0).features("\"tnum\", \"lnum\"");

pub fn go_rows(go: &GoUsage) -> [GoRow; 3] {
    [
        GoRow { window: GoWindowKind::Rolling, meter: go.rolling },
        GoRow { window: GoWindowKind::Weekly, meter: go.weekly },
        GoRow { window: GoWindowKind::Monthly, meter: go.monthly },
    ]
}

pub fn go_meter(go: &GoUsage) -> GoMeterStatus {
    let rows = go_rows(go);
    let mut latest_reset: Option<i64> = None;
    let mut max_percent = 0.0_f64;
    for row in rows {
        if row.meter.limited {
            latest_reset = Some(latest_reset.map_or(row.meter.resets_at, |cur| cur.max(row.meter.resets_at)));
        }
        if row.meter.percent > max_percent {
            max_percent = row.meter.percent;
        }
    }
    match latest_reset {
        Some(resets_at) => GoMeterStatus::Limited { resets_at },
        None => GoMeterStatus::Used { percent: max_percent },
    }
}

pub fn format_duration(until_ms: i64, now_ms: i64) -> String {
    let minutes = ((until_ms - now_ms).div_euclid(60_000)).max(1);
    if minutes >= 1_440 {
        return opencode_i18n::t!("usage.duration.days", days = minutes / 1_440, hours = (minutes % 1_440) / 60);
    }
    if minutes >= 60 {
        return opencode_i18n::t!("usage.duration.hours", hours = minutes / 60, minutes = minutes % 60);
    }
    opencode_i18n::t!("usage.duration.minutes", minutes = minutes)
}

pub fn format_clock(at_ms: i64, now_ms: i64) -> String {
    let style = if at_ms - now_ms < 86_400_000 {
        opencode_i18n::date::Style::Time
    } else {
        opencode_i18n::date::Style::MonthDayTime
    };
    opencode_i18n::date::format(style, crate::turn_errors::moment(LocalTime::at(at_ms)))
}

fn window_label(kind: GoWindowKind) -> &'static str {
    match kind {
        GoWindowKind::Rolling => opencode_i18n::t!("usage.go.window.rolling"),
        GoWindowKind::Weekly => opencode_i18n::t!("usage.go.window.weekly"),
        GoWindowKind::Monthly => opencode_i18n::t!("usage.go.window.monthly"),
    }
}

pub(super) fn trigger<S: PickerHost>(p: &Pal, go: &GoUsage, now_ms: i64, open: bool, first_row_key: Option<String>) -> El {
    let rows = go_rows(go);
    let status = go_meter(go);
    let (limited, status_text) = match status {
        GoMeterStatus::Limited { resets_at } => (
            true,
            opencode_i18n::t!("usage.go.meter.resets", time = format_clock(resets_at, now_ms)),
        ),
        GoMeterStatus::Used { percent } => (
            false,
            opencode_i18n::t!("usage.go.used", percent = percent.round() as i64),
        ),
    };
    let aria = opencode_i18n::t!("usage.go.meter.label", status = status_text.as_str());
    let ink = if limited { p.v2.danger.fg } else { p.muted };
    let mut btn = row()
        .key("go-meter-trigger")
        .role("button")
        .label(aria)
        .h(20.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(4.0)
        .focusable(true)
        .focus_inset(p)
        .fill(if open { p.hover } else { rune::Color::TRANSPARENT })
        .hover(p.hover)
        .press(p.pressed)
        .transition(Transition::none())
        .on_press_tx(|s: &mut S, tx: &mut Tx| {
            tx.instant();
            dispatch_header_menu(s, HeaderMenuEvent::ToggleGo, tx);
        })
        .child(bars(p, rows[0].meter, rows[1].meter))
        .child(text(status_text).font(TRIGGER_TEXT).color(ink).shrink().truncate());
    if let Some(scroll_key) = first_row_key {
        btn = btn.on_focus_change(move |_: &mut S, focused: bool, tx: &mut Tx| {
            if focused && tx.focus_visible() {
                tx.scroll_into_view_in("picker-scroll", scroll_key.clone());
            }
            tx.live_only();
        });
    }
    btn
}

fn bars(p: &Pal, rolling: GoWindow, weekly: GoWindow) -> El {
    let filled = if rolling.percent > 0.0 {
        ((rolling.percent.min(100.0) / 100.0) * DASHES as f64).round().max(1.0) as usize
    } else {
        0
    };
    let weekly_w = ((weekly.percent.min(100.0) / 100.0) * BAR_W as f64).round() as f32;
    let rolling_fill = if rolling.limited { p.v2.danger.fg } else { p.v2.bg_inverse };
    let weekly_fill = if weekly.limited { p.v2.danger.fg } else { p.v2.bg_inverse };
    let dashes = row().key("rolling").h(DASH_H).gap(2.0).children((0..DASHES).map(|i| {
        el().key(format!("d-{i}")).size(2.0, DASH_H).fill(if i < filled { rolling_fill } else { p.q.layer4 })
    }));
    let week = el().key("weekly").size(BAR_W, 2.0).fill(p.q.layer4).child(
        el().key("fill").size(weekly_w, 2.0).fill(weekly_fill),
    );
    col().key("go-meter-bars").size(BAR_W, BAR_H).gap(2.0).child(dashes).child(week)
}

fn track(p: &Pal, percent: f64, limited: bool) -> El {
    let frac = (percent / 100.0).clamp(0.0, 1.0) as f32;
    let fill = if limited { p.v2.danger.fg } else { p.v2.bg_inverse };
    let bar_w = (POPOVER_MIN_W - 24.0).max(120.0);
    el().key("track").w_full().h(8.0).radius(2.0).fill(p.layer3).clip_soft(0.0).child(
        el().key("fill").w((bar_w * frac).round()).h(8.0).fill(fill),
    )
}

pub(super) fn popover<S: PickerHost>(p: &Pal, go: &GoUsage, now_ms: i64, view_all_active: bool) -> El {
    let rows = go_rows(go);
    let mut body = col().key("go-meter-body").w_full().py(MENU.inset);
    body = body.child(
        row().key("go-label").h(20.0).w_full().px(12.0).center_y()
            .child(text(opencode_i18n::t!("usage.section.go").to_owned()).font(pop::HEADER).color(p.faint)),
    );
    for r in rows {
        let used = opencode_i18n::t!("usage.go.used", percent = r.meter.percent.round() as i64);
        let resets = opencode_i18n::t!("usage.go.resetsIn", duration = format_duration(r.meter.resets_at, now_ms));
        let pct_ink = if r.meter.limited { p.v2.danger.fg } else { p.faint };
        let key = match r.window {
            GoWindowKind::Rolling => "go-rolling",
            GoWindowKind::Weekly => "go-weekly",
            GoWindowKind::Monthly => "go-monthly",
        };
        body = body.child(
            col().key(key).w_full()
                .child(
                    row().key("head").h(24.0).w_full().pl(12.0).pr(6.0).gap(8.0).center_y()
                        .child(text(window_label(r.window).to_owned()).font(UI).color(p.text).grow(1.0).shrink().min_w(0.0).truncate())
                        .child(text(used).font(PERCENT_TEXT).color(pct_ink)),
                )
                .child(
                    col().key("detail").w_full().pl(12.0).pr(6.0).pb(8.0).gap(6.0)
                        .child(track(p, r.meter.percent, r.meter.limited))
                        .child(text(resets).font(RESET_TEXT).color(p.faint)),
                ),
        );
    }
    body = body
        .child(el().key("go-sep").w_full().py(4.0).px(4.0).child(pop::divider(p, "rule")))
        .child(
            pop::option::<S>(
                p,
                MENU,
                pop::Opt::new("go-view-all", opencode_i18n::t!("usage.go.viewAll")).active(view_all_active),
                |s: &mut S| s.pickers_mut().header_menu.hover(0),
                |s: &mut S, tx: &mut Tx| {
                    tx.instant();
                    s.pickers_mut().header_menu.close();
                    s.picker_view_usage(tx);
                },
            ),
        );
    pop::surface::<S>(p, MENU, "go-meter-popover", opencode_i18n::t!("usage.section.go"))
        .min_w(POPOVER_MIN_W)
        .px(MENU.inset)
        .child(body)
}