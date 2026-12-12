use std::time::Duration;

use opencode_i18n::t;
use opencode_ui::palette::Pal;
use opencode_ui::popup::PopupHost;
use rune::{El, Tx, col, row, text};
use serde_json::Value;

use super::{BODY, NAME, Page, ghost_button, header, page_with, rows};
use crate::host::SettingsHost;
use crate::jobs::{SettingsJob, SettingsRequest};
use crate::{list, setting};

const POLL_SECS: f64 = 4.0;
const EVENTS_SHOWN: usize = 40;

#[derive(Clone, Debug, Default)]
pub struct Pool {
    pub enabled: bool,
    pub active: bool,
    pub standing: u64,
    pub warm: u64,
    pub distinct: u64,
    pub slots: Vec<Slot>,
    pub events: Vec<Event>,
}

#[derive(Clone, Debug, Default)]
pub struct Slot {
    pub id: i64,
    pub status: String,
    pub v4: String,
    pub v6: String,
    pub assigned: Option<String>,
    pub endpoint: String,
    pub since: f64,
    pub attempts: u64,
    pub progress: String,
    pub error: String,
}

#[derive(Clone, Debug, Default)]
pub struct Event {
    pub at: f64,
    pub kind: String,
    pub detail: String,
}

fn body_of(value: &Value) -> &Value {
    match value.get("data") {
        Some(data) if data.is_object() => data,
        _ => value,
    }
}

fn text_of(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
}

fn number_of(value: &Value, key: &str) -> f64 {
    value[key].as_f64().unwrap_or(0.0)
}

impl Pool {
    fn parse(value: &Value) -> Pool {
        let body = body_of(value);
        Pool {
            enabled: body["enabled"].as_bool().unwrap_or(false),
            active: body["active"].as_bool().unwrap_or(false),
            standing: body["standing"].as_u64().unwrap_or(0),
            warm: body["warm"].as_u64().unwrap_or(0),
            distinct: body["distinct"].as_u64().unwrap_or(0),
            slots: body["slots"]
                .as_array()
                .map(|slots| slots.iter().map(Slot::parse).collect())
                .unwrap_or_default(),
            events: body["events"]
                .as_array()
                .map(|events| events.iter().map(Event::parse).collect())
                .unwrap_or_default(),
        }
    }
}

impl Slot {
    fn parse(value: &Value) -> Slot {
        Slot {
            id: value["id"].as_i64().unwrap_or_default(),
            status: text_of(value, "status"),
            v4: text_of(value, "v4"),
            v6: text_of(value, "v6"),
            assigned: value["assigned"].as_str().map(str::to_owned),
            endpoint: text_of(value, "endpoint"),
            since: number_of(value, "since"),
            attempts: value["attempts"].as_u64().unwrap_or(0),
            progress: text_of(value, "progress"),
            error: text_of(value, "error"),
        }
    }
}

impl Event {
    fn parse(value: &Value) -> Event {
        Event {
            at: number_of(value, "at"),
            kind: text_of(value, "kind"),
            detail: text_of(value, "detail"),
        }
    }
}

#[derive(Default)]
pub struct State {
    pub pool: Option<Pool>,
    pub failure: Option<String>,
    pub busy: bool,
    pub reading: bool,
    pub last_poll: f64,
}

pub fn load(s: &mut dyn SettingsHost) {
    let now = s.clock();
    {
        let st = &mut s.settings_pages_mut().warp;
        st.reading = true;
        st.last_poll = now;
    }
    s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::LoadWarpPool));
}

pub fn apply_pool(s: &mut dyn SettingsHost, state: Result<Value, String>, rotated: bool) {
    let st = &mut s.settings_pages_mut().warp;
    st.reading = false;
    if rotated {
        st.busy = false;
    }
    match state {
        Ok(value) => {
            st.pool = Some(Pool::parse(&value));
            st.failure = None;
        }
        Err(why) => {
            st.failure = Some(why);
        }
    }
}

fn rotate(s: &mut dyn SettingsHost, request: Value) {
    if s.settings_pages().warp.busy {
        return;
    }
    {
        let st = &mut s.settings_pages_mut().warp;
        st.busy = true;
        st.failure = None;
    }
    s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::RotateWarpPool {
        request,
    }));
}

pub fn poll(s: &mut dyn SettingsHost, now: f64, tx: &mut Tx) -> bool {
    if !s.settings_open() || s.settings_pages().page != Page::Warp {
        return false;
    }
    if s.settings_pages().warp.reading || s.settings_pages().warp.busy {
        tx.wake_after(Duration::from_millis(500));
        return false;
    }
    let waited = now - s.settings_pages().warp.last_poll;
    if waited < POLL_SECS {
        tx.wake_after(Duration::from_secs_f64((POLL_SECS - waited).max(0.05)));
        return false;
    }
    {
        let st = &mut s.settings_pages_mut().warp;
        st.reading = true;
        st.last_poll = now;
    }
    s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::LoadWarpPool));
    false
}

fn clock(at: f64) -> String {
    let moment = opencode_ui::style::moment(rune::LocalTime::at(at as i64));
    opencode_i18n::date::format(opencode_i18n::date::Style::Time, moment)
}

fn age(now: f64, since: f64) -> String {
    if since <= 0.0 {
        return "—".to_owned();
    }
    let seconds = ((now - since) / 1000.0).max(0.0);
    if seconds < 60.0 {
        return format!("{}s", seconds.floor() as u64);
    }
    let minutes = seconds / 60.0;
    if minutes < 60.0 {
        return format!("{}m", minutes.floor() as u64);
    }
    format!("{}h", (minutes / 60.0).round() as u64)
}

fn exit_or_dash(value: &str) -> &str {
    if value.is_empty() { "—" } else { value }
}

fn slot_title(slot: &Slot, now: f64) -> String {
    let mut title = format!("#{} · {} · {}", slot.id, slot.status, age(now, slot.since));
    if slot.attempts > 0 {
        title.push_str(&format!(
            " · {}",
            t!("settings.warp.slots.attempt", count = slot.attempts)
        ));
    }
    title
}

fn slot_detail(slot: &Slot) -> String {
    if slot.status == "error" {
        return if slot.error.is_empty() {
            t!("settings.warp.slots.noExit").to_owned()
        } else {
            slot.error.clone()
        };
    }
    if slot.status == "starting" {
        let mut parts = Vec::new();
        if !slot.progress.is_empty() {
            parts.push(slot.progress.clone());
        }
        if !slot.error.is_empty() {
            parts.push(slot.error.clone());
        }
        return if parts.is_empty() {
            t!("settings.warp.loading").to_owned()
        } else {
            parts.join(" · ")
        };
    }
    let assigned = slot
        .assigned
        .clone()
        .unwrap_or_else(|| t!("settings.warp.free").to_owned());
    format!(
        "{} {} / {} · {} {} · {}",
        t!("settings.warp.slots.exit"),
        exit_or_dash(&slot.v6),
        exit_or_dash(&slot.v4),
        t!("settings.warp.slots.agent"),
        assigned,
        exit_or_dash(&slot.endpoint)
    )
}

fn status_line(pool: &Pool, busy: bool) -> String {
    let mut line = if pool.enabled {
        t!(
            "settings.warp.state.on",
            count = pool.slots.len(),
            standing = pool.standing,
            warm = pool.warm,
            distinct = pool.distinct
        )
        .to_owned()
    } else {
        t!("settings.warp.state.off").to_owned()
    };
    if busy {
        line.push_str(&t!("settings.warp.state.busy"));
    }
    line
}

fn section(p: &Pal, key: &str, title: &str, description: &str, body: El) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .gap(8.0)
        .child(text(title.to_owned()).font(NAME).color(p.text))
        .children((!description.is_empty()).then(|| {
            text(description.to_owned())
                .font(BODY)
                .color(p.muted)
                .wrap()
        }))
        .child(body)
}

fn rows_of<H: SettingsHost + 'static>(s: &H, p: &Pal) -> Vec<(&'static str, El)> {
    let st = s.settings_pages();
    let page = &st.warp;
    let now = s.clock() * 1000.0;
    let busy = page.busy;
    let mut out = Vec::new();

    let status = match &page.pool {
        Some(pool) => text(status_line(pool, busy))
            .key("status")
            .font(BODY)
            .color(p.muted),
        None => text(t!("settings.warp.loading").to_owned())
            .key("status")
            .font(BODY)
            .color(p.muted),
    };
    let control = row()
        .key("pool-actions")
        .gap(8.0)
        .center_y()
        .child(status)
        .child(ghost_button::<H>(
            p,
            "settings-warp-rotate-all",
            t!("settings.warp.rotateAll"),
            None,
            false,
            !busy,
            |s, _tx| rotate(s, serde_json::json!({ "all": true })),
        ));
    out.push((
        "settings-warp-pool",
        setting(
            p,
            "settings-warp-pool",
            t!("settings.warp.state.title"),
            t!("settings.warp.state.description"),
            control,
        ),
    ));

    if let Some(why) = &page.failure {
        out.push((
            "settings-warp-error",
            setting(
                p,
                "settings-warp-error",
                t!("settings.warp.error.title"),
                why,
                ghost_button::<H>(
                    p,
                    "settings-warp-refresh",
                    t!("settings.warp.refresh"),
                    None,
                    false,
                    true,
                    |s, _tx| load(s),
                ),
            ),
        ));
    }

    if let Some(pool) = &page.pool {
        if !pool.slots.is_empty() {
            let mut items = Vec::new();
            for slot in &pool.slots {
                let id = slot.id;
                let rotate_enabled = !busy && pool.enabled;
                items.push(setting(
                    p,
                    &format!("settings-warp-slot-{id}"),
                    &slot_title(slot, now),
                    &slot_detail(slot),
                    ghost_button::<H>(
                        p,
                        &format!("settings-warp-rotate-{id}"),
                        t!("settings.warp.rotate"),
                        None,
                        false,
                        rotate_enabled,
                        move |s, _tx| rotate(s, serde_json::json!({ "slot": id })),
                    ),
                ));
            }
            out.push((
                "settings-warp-slots",
                section(
                    p,
                    "settings-warp-slots-section",
                    t!("settings.warp.slots.title"),
                    t!("settings.warp.slots.description"),
                    list(p, "settings-warp-slots-list", items),
                ),
            ));
        }
        if !pool.events.is_empty() {
            let mut items = Vec::new();
            for (index, event) in pool.events.iter().rev().take(EVENTS_SHOWN).enumerate() {
                let title = format!("{} · {}", clock(event.at), event.kind);
                items.push(setting(
                    p,
                    &format!("settings-warp-event-{index}"),
                    &title,
                    &event.detail,
                    row().key("none"),
                ));
            }
            out.push((
                "settings-warp-events",
                section(
                    p,
                    "settings-warp-events-section",
                    t!("settings.warp.events.title"),
                    t!("settings.warp.events.description"),
                    list(p, "settings-warp-events-list", items),
                ),
            ));
        }
    }

    out
}

fn body<H: SettingsHost + 'static>(s: &H, p: &Pal) -> El {
    let targets = rows_of(s, p);
    let items = rows(s, p, 20.0, targets);
    if items.is_empty() {
        return col().key("warp-empty").w_full().py(24.0).child(
            text(t!("settings.warp.loading").to_owned())
                .font(BODY)
                .color(p.muted),
        );
    }
    col().key("warp-body").w_full().gap(20.0).children(items)
}

pub fn view<H: SettingsHost + PopupHost + 'static>(s: &H, p: &Pal) -> El {
    page_with(
        p,
        "settings-warp-page",
        header(
            p,
            t!("settings.warp.title"),
            t!("settings.warp.description"),
        ),
        body::<H>(s, p),
        true,
    )
}
