//! The builtin WARP pool's page, as Desktop draws it (`packages/app/src/settings/warp/warp.tsx`).
//!
//! One row per tunnel with both exits, because the pool keys a tunnel on its IPv4 — the address a
//! provider's allowance follows — which itself follows the endpoint the tunnel connected to. A row
//! that is still starting says which attempt it is on and why the last one failed, so a tunnel
//! that will not come up is readable instead of an empty status. The event list is the other half:
//! a free-tier limit and the swap after it sit beside each other instead of in two places.
#![cfg(not(target_arch = "wasm32"))]

use rune::{Color, El, Tx, col, el, row, text};
use rune_kit::ButtonVariant;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::widgets::{BODY_MED, button};
use serde_json::{Value, json};

use crate::InfiniteHost;
use crate::view::SMALL;

/// "12:04:31" for an event's epoch ms.
fn clock(at: f64) -> String {
    let total = (at / 1000.0).max(0.0) as i64;
    let secs = total % 86_400;
    format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

/// "12s", "4m", "2h" since a slot started or last rotated.
fn age(since: f64, now: f64) -> String {
    if since <= 0.0 {
        return "—".to_owned();
    }
    let seconds = ((now - since) / 1000.0).max(0.0).round() as i64;
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m", seconds / 60),
        _ => format!("{}h", seconds / 3600),
    }
}

fn status_ink(p: &Pal, status: &str) -> Color {
    match status {
        "ready" => p.success,
        "starting" => p.info,
        "error" => p.danger,
        _ => p.muted,
    }
}

fn status_word(status: &str) -> &'static str {
    match status {
        "ready" => "Ready",
        "starting" => "Starting",
        "error" => "Failed",
        _ => "Idle",
    }
}

/// Epoch milliseconds now, for a slot's age. The page rebuilds on every poll and every tick, so
/// the number is never stale by more than a frame.
fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as f64)
        .unwrap_or(0.0)
}

/// A slot's row: its state and the address it is keyed on, both exits, where it goes out, and how
/// far a starting one has got (`warp.tsx:120-160`).
fn slot_row<H: InfiniteHost + 'static>(p: &Pal, slot: &Value, busy: bool, now: f64) -> El {
    let id = slot["id"].as_i64().unwrap_or_default();
    let status = slot["status"].as_str().unwrap_or("idle");
    let ink = status_ink(p, status);
    let ip = slot["ip"].as_str().unwrap_or("");
    let v4 = slot["v4"].as_str().unwrap_or("");
    let v6 = slot["v6"].as_str().unwrap_or("");
    let endpoint = slot["endpoint"].as_str().unwrap_or("");
    let assigned = slot["assigned"].as_str().unwrap_or("");
    let attempts = slot["attempts"].as_i64().unwrap_or(0);
    let progress = slot["progress"].as_str().unwrap_or("");
    let error = slot["error"].as_str().unwrap_or("");
    let since = slot["since"].as_f64().unwrap_or(0.0);

    let mut head = row().key(format!("slot-head-{id}")).gap(8.0).center_y().w_full()
        .child(
            row().key("status").gap(6.0).center_y()
                .child(el().key("bar").size(3.0, 10.0).radius(1.5).fill(ink))
                .child(text(status_word(status).to_owned()).key("word").font(BODY_MED).color(ink)),
        )
        .child(text(format!("#{id}")).key("id").font(SMALL).color(p.faint));
    if !ip.is_empty() {
        head = head.child(text(ip.to_owned()).key("ip").font(SMALL).color(p.text));
    }
    if !assigned.is_empty() {
        head = head.child(text(format!("→ {assigned}")).key("assigned").font(SMALL).color(p.muted));
    }
    head = head.child(el().key("grow").grow(1.0));
    if attempts > 0 && status != "ready" {
        head = head.child(text(format!("attempt {attempts}")).key("attempts").font(SMALL).color(p.faint));
    }
    head = head.child(text(age(since, now)).key("age").font(SMALL).color(p.faint));
    let rotate = button("Rotate", ButtonVariant::Ghost)
        .disabled(busy)
        .on_press_tx(move |s: &mut H, tx: &mut Tx| {
            tx.instant();
            crate::rotate_pool(s, json!({ "slot": id }));
        })
        .build(kit(p));
    head = head.child(rotate);

    let mut body = col().key(format!("slot-{id}")).w_full().gap(4.0).px(16.0).py(12.0).radius(10.0).fill(p.layer2).child(head);

    // Both exits, because a rotation that changed nothing shows the same IPv4 twice otherwise.
    let mut exits = row().key("exits").gap(10.0).center_y();
    if !v4.is_empty() {
        exits = exits.child(text(format!("v4 {v4}")).key("v4").font(SMALL).color(p.muted));
    }
    if !v6.is_empty() {
        exits = exits.child(text(format!("v6 {v6}")).key("v6").font(SMALL).color(p.faint));
    }
    if !endpoint.is_empty() {
        exits = exits.child(text(endpoint.to_owned()).key("endpoint").font(SMALL).color(p.faint));
    }
    if slot["duplicate"].as_bool() == Some(true) {
        exits = exits.child(text("duplicate address".to_owned()).key("duplicate").font(SMALL).color(p.danger));
    }
    body = body.child(exits);

    if !progress.is_empty() && status == "starting" {
        body = body.child(text(progress.to_owned()).key("progress").font(SMALL).color(p.muted).wrap());
    }
    if !error.is_empty() {
        body = body.child(text(error.to_owned()).key("error").font(SMALL).color(p.danger).wrap());
    }
    body
}

/// The pool's page inside the WARP card: what the pool holds now, then its recent events.
pub fn panel<H: InfiniteHost + 'static>(host: &H, p: &Pal) -> El {
    let st = host.infinite();
    let busy = st.pool_busy;
    let now = now_ms();
    let mut body = col().key("inf-pool").w_full().gap(10.0);

    let Some(pool) = &st.pool else {
        let line = match &st.pool_error {
            Some(why) => format!("The pool didn't answer: {why}"),
            None => "Reading the pool…".to_owned(),
        };
        return body.child(text(line).key("waiting").font(SMALL).color(p.muted).wrap());
    };

    let standing = pool["standing"].as_i64().unwrap_or(0);
    let distinct = pool["distinct"].as_i64().unwrap_or(0);
    let warm = pool["warm"].as_i64().unwrap_or(0);
    let active = pool["active"].as_bool().unwrap_or(false);
    let enabled = pool["enabled"].as_bool().unwrap_or(false);

    let summary = if !enabled {
        "The builtin pool is off for this service.".to_owned()
    } else if !active {
        "The pool is on but carries nothing yet.".to_owned()
    } else {
        format!("{standing} of {warm} warm · {distinct} distinct addresses")
    };

    let mut head = row().key("pool-head").gap(10.0).center_y().w_full()
        .child(col().key("pool-title").gap(2.0).grow(1.0).min_w(0.0)
            .child(text("Tunnels".to_owned()).key("title").font(BODY_MED).color(p.text))
            .child(text(summary).key("summary").font(SMALL).color(p.muted).wrap()));
    if enabled {
        head = head.child(
            button("Rotate all", ButtonVariant::Ghost)
                .disabled(busy)
                .on_press_tx(|s: &mut H, tx: &mut Tx| {
                    tx.instant();
                    crate::rotate_pool(s, json!({ "all": true }));
                })
                .build(kit(p)),
        );
    }
    body = body.child(head);

    let slots = pool["slots"].as_array().cloned().unwrap_or_default();
    if slots.is_empty() {
        body = body.child(text("No tunnels are registered yet.".to_owned()).key("empty").font(SMALL).color(p.faint).wrap());
    }
    let mut list = col().key("pool-slots").w_full().gap(6.0);
    for slot in &slots {
        list = list.child(slot_row::<H>(p, slot, busy, now));
    }
    body = body.child(list);

    let events = pool["events"].as_array().cloned().unwrap_or_default();
    if !events.is_empty() {
        let mut feed = col().key("pool-events").w_full().gap(2.0).mt(4.0);
        feed = feed.child(text("Recent events".to_owned()).key("events-title").font(SMALL).color(p.faint));
        // Newest first, the newest 40, as the page shows it (`warp.tsx:115`).
        for event in events.iter().rev().take(40) {
            let at = event["at"].as_f64().unwrap_or(0.0);
            let kind = event["kind"].as_str().unwrap_or("");
            let detail = event["detail"].as_str().unwrap_or("");
            feed = feed.child(
                row().key(format!("event-{kind}-{at}")).gap(8.0).center_y()
                    .child(text(clock(at)).key("at").font(SMALL).color(p.faint))
                    .child(text(kind.to_owned()).key("kind").font(SMALL).color(p.muted))
                    .child(text(detail.to_owned()).key("detail").font(SMALL).color(p.text).truncate_fade().grow(1.0).min_w(0.0)),
            );
        }
        body = body.child(feed);
    }
    body
}
