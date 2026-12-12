//! The Automation page: the heartbeat, the chat bots and the LAN panel, ported from
//! §packages/app/src/settings/automation/automation.tsx§ and the three sections it stacks.
//!
//! Every row here reads a server status and writes through a §SettingsRequest§ job, so the value the page
//! draws is the value the server last returned.

use std::collections::BTreeMap;

use opencode_i18n::t;
use opencode_ui::focus::FocusExt;
use opencode_ui::palette::Pal;
use opencode_ui::popup::PopupHost;
use rune::{El, TextEdit, TextStyle, Tx, col, el, row, text};
use rune_kit::TextInput;
use serde_json::Value;

use super::{BODY, NAME, header, page_with};
use crate::host::SettingsHost;
use crate::jobs::{SettingsJob, SettingsRequest};
use crate::{list, setting, switch};

const CHIP: TextStyle = TextStyle::new(12.5, 520.0).lh(16.0).tracking(-0.04);
const VALUE: TextStyle = TextStyle::new(12.5, 440.0).lh(16.0).features("\"tnum\"");
const PLATFORMS: [&str; 2] = ["telegram", "discord"];
const FIELD_W: f32 = 168.0;

/// One platform's two inputs.
#[derive(Clone, Debug, Default)]
pub struct BotFields {
    pub token: TextEdit,
    pub allow: TextEdit,
}

/// The page's own copy of what the three endpoints last said.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub heartbeat: Option<Value>,
    pub remote: Option<Value>,
    pub panel: Option<Value>,
    pub pin: Option<String>,
    pub loaded: bool,
    pub failed: bool,
    pub bots: BTreeMap<&'static str, BotFields>,
}

impl State {
    pub fn fields_mut(&mut self, platform: &'static str) -> &mut BotFields {
        self.bots.entry(platform).or_default()
    }
}

fn platform_name(kind: &str) -> &'static str {
    match kind {
        "telegram" => "Telegram",
        "discord" => "Discord",
        _ => "Bot",
    }
}

fn flag(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn count(value: &Value, key: &str) -> usize {
    value.get(key).and_then(Value::as_array).map_or(0, Vec::len)
}

fn bot<'a>(state: Option<&'a Value>, kind: &str) -> Option<&'a Value> {
    state?
        .get("bots")?
        .as_array()?
        .iter()
        .find(|entry| entry.get("type").and_then(Value::as_str) == Some(kind))
}

pub fn load_all(s: &mut dyn SettingsHost) {
    s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::LoadHeartbeat));
    s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::LoadRemote));
    s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::LoadPanel));
}

pub fn apply_heartbeat(s: &mut dyn SettingsHost, state: Result<Value, String>) {
    let page = &mut s.settings_pages_mut().automation;
    page.loaded = true;
    match state {
        Ok(value) => {
            page.failed = false;
            page.heartbeat = Some(value.get("data").cloned().unwrap_or(value));
        }
        Err(_) => page.failed = true,
    }
}

pub fn apply_remote(s: &mut dyn SettingsHost, state: Result<Value, String>, saved: Option<String>) {
    if let Some(kind) = saved {
        s.toast_succeed(
            t!("settings.remote.saved").to_string(),
            platform_name(&kind).to_owned(),
        );
    }
    let page = &mut s.settings_pages_mut().automation;
    page.loaded = true;
    match state {
        Ok(value) => {
            page.failed = false;
            page.remote = Some(value);
        }
        Err(_) => page.failed = true,
    }
}

pub fn apply_panel(s: &mut dyn SettingsHost, state: Result<Value, String>, pin: Option<String>) {
    let page = &mut s.settings_pages_mut().automation;
    page.loaded = true;
    if pin.is_some() {
        page.pin = pin;
    }
    match state {
        Ok(value) => {
            page.failed = false;
            page.panel = Some(value);
        }
        Err(_) => page.failed = true,
    }
}

fn chip<H: SettingsHost + 'static>(p: &Pal, key: &str, label: String, press: impl Fn(&mut H) + 'static) -> El {
    el()
        .key(key.to_owned())
        .radius(6.0)
        .px(10.0)
        .h(24.0)
        .center_y()
        .fill(p.layer2)
        .outline(1.0, 0.0, p.border_muted)
        .focus_default(p)
        .hit()
        .cursor(rune::Cursor::Pointer)
        .on_press(move |s: &mut H| press(s))
        .child(text(label).font(CHIP).color(p.text))
}

fn chip_tx<H: SettingsHost + 'static>(
    p: &Pal,
    key: &str,
    label: String,
    press: impl Fn(&mut H, &mut Tx) + 'static,
) -> El {
    el()
        .key(key.to_owned())
        .radius(6.0)
        .px(10.0)
        .h(24.0)
        .center_y()
        .fill(p.layer2)
        .outline(1.0, 0.0, p.border_muted)
        .focus_default(p)
        .hit()
        .cursor(rune::Cursor::Pointer)
        .on_press_tx(move |s: &mut H, tx: &mut Tx| press(s, tx))
        .child(text(label).font(CHIP).color(p.text))
}

fn readout(p: &Pal, label: String) -> El {
    text(label).font(VALUE).color(p.muted)
}

fn section(p: &Pal, key: &str, title: String, body: El) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .gap(8.0)
        .child(text(title).font(NAME).color(p.text))
        .child(body)
}

fn heartbeat<H: SettingsHost + 'static>(s: &dyn SettingsHost, p: &Pal) -> El {
    let page = s.settings_pages().automation.clone();
    let status = page.heartbeat;
    let enabled = status.as_ref().map(|value| flag(value, "enabled")).unwrap_or(false);
    let targets = status
        .as_ref()
        .and_then(|value| value.get("targets"))
        .map_or(0, |value| value.as_array().map_or(0, Vec::len));
    let unacked = status
        .as_ref()
        .and_then(|value| value.get("unacked"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let mut rows = vec![
        setting(
            p,
            "settings-heartbeat-enabled",
            t!("settings.heartbeat.enabled.title"),
            t!("settings.heartbeat.enabled.description"),
            switch(p, "settings-heartbeat-enabled-switch", enabled).on_press(move |s: &mut H| {
                s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::ToggleHeartbeat { enabled: !enabled }));
            }),
        ),
        setting(
            p,
            "settings-heartbeat-targets",
            t!("settings.heartbeat.targets.title"),
            t!("settings.heartbeat.targets.description"),
            readout(p, format!("{targets}")),
        ),
    ];
    if unacked > 0 {
        rows.push(setting(
            p,
            "settings-heartbeat-unacked",
            t!("settings.heartbeat.unacked.title"),
            t!("settings.heartbeat.unacked.description"),
            readout(p, format!("{unacked}")),
        ));
    }
    section(
        p,
        "settings-automation-heartbeat",
        t!("settings.heartbeat.title").to_string(),
        list(p, "settings-automation-heartbeat-list", rows),
    )
}

fn bot_row<H: SettingsHost + 'static>(s: &dyn SettingsHost, p: &Pal, platform: &'static str) -> El {
    let page = s.settings_pages().automation.clone();
    let configured = bot(page.remote.as_ref(), platform).cloned();
    let fields = page.bots.get(platform);
    let empty = TextEdit::default();
    let allow_text = configured
        .as_ref()
        .and_then(|entry| entry.get("allow"))
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))
        .unwrap_or_default();
    let token_field = TextInput::new(fields.map(|f| &f.token).unwrap_or(&empty))
        .placeholder(t!("settings.remote.token.placeholder").to_owned())
        .label(t!("settings.remote.token.title").to_owned())
        .width(Some(FIELD_W))
        .height(28.0)
        .text_style(BODY)
        .on_edit(move |s: &mut H| &mut s.settings_pages_mut().automation.fields_mut(platform).token)
        .build(opencode_ui::palette::kit(p))
        .key(format!("settings-remote-token-{platform}"));
    let allow_field = TextInput::new(fields.map(|f| &f.allow).unwrap_or(&empty))
        .placeholder(if allow_text.is_empty() {
            t!("settings.remote.allow.placeholder").to_owned()
        } else {
            allow_text
        })
        .label(t!("settings.remote.allow.title").to_owned())
        .width(Some(FIELD_W * 2.0 + 8.0))
        .height(28.0)
        .text_style(BODY)
        .on_edit(move |s: &mut H| &mut s.settings_pages_mut().automation.fields_mut(platform).allow)
        .build(opencode_ui::palette::kit(p))
        .key(format!("settings-remote-allow-{platform}"));
    let save = chip::<H>(p, &format!("settings-remote-save-{platform}"), t!("settings.remote.save").to_string(), move |s| {
        let page = s.settings_pages().automation.clone();
        let token = page.bots.get(platform).map(|f| f.token.text.trim().to_owned()).unwrap_or_default();
        let allow_raw = page.bots.get(platform).map(|f| f.allow.text.clone()).unwrap_or_default();
        let allow: Vec<String> = allow_raw
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect();
        let mut body = serde_json::json!({ "type": platform, "allow": allow });
        if !token.is_empty() {
            body["token"] = Value::String(token);
        }
        s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::SaveRemoteBot { body }));
    });
    let mut first = row()
        .key(format!("settings-remote-controls-{platform}"))
        .gap(8.0)
        .center_y()
        .child(token_field)
        .child(save);
    if configured.is_some() {
        first = first.child(chip::<H>(p, &format!("settings-remote-remove-{platform}"), t!("settings.remote.remove").to_string(), move |s| {
            s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::RemoveRemoteBot { kind: platform.to_owned() }));
        }));
    }
    let mut controls = col()
        .key(format!("settings-remote-form-{platform}"))
        .gap(8.0)
        .child(first)
        .child(allow_field);
    if let Some(entry) = &configured {
        let polling = flag(entry, "running");
        let state = if polling {
            t!("settings.remote.running").to_string()
        } else {
            t!("settings.remote.stopped").to_string()
        };
        controls = controls.child(text(state).font(CHIP).color(p.muted));
    }
    let description = configured
        .as_ref()
        .and_then(|entry| entry.get("error"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| match &configured {
            Some(entry) if count(entry, "allow") == 0 => t!("settings.remote.allow.none").to_string(),
            Some(_) => t!("settings.remote.allow.set").to_string(),
            None => t!("settings.remote.token.description").to_string(),
        });
    setting(p, &format!("settings-remote-bot-{platform}"), platform_name(platform), &description, controls)
}

fn remote<H: SettingsHost + 'static>(s: &dyn SettingsHost, p: &Pal) -> El {
    let page = s.settings_pages().automation.clone();
    let enabled = page.remote.as_ref().map(|value| flag(value, "enabled")).unwrap_or(false);
    let configured = page.remote.as_ref().map(|value| count(value, "bots")).unwrap_or(0);
    let head = row()
        .key("settings-remote-head")
        .gap(8.0)
        .center_y()
        .child(chip::<H>(p, "settings-remote-refresh", t!("settings.remote.refresh").to_string(), |s| {
            s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::LoadRemote));
        }))
        .child(switch(p, "settings-remote-enabled-switch", enabled).on_press(move |s: &mut H| {
            s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::ToggleRemote { enabled: !enabled }));
        }));
    let mut rows = vec![setting(
        p,
        "settings-remote-enabled",
        t!("settings.remote.enabled.title"),
        t!("settings.remote.enabled.description"),
        head,
    )];
    for platform in PLATFORMS {
        rows.push(bot_row::<H>(s, p, platform));
    }
    if configured == 0 {
        rows.push(setting(
            p,
            "settings-remote-empty",
            t!("settings.remote.empty.title"),
            t!("settings.remote.empty.description"),
            el(),
        ));
    }
    section(
        p,
        "settings-automation-remote",
        t!("settings.remote.title").to_string(),
        list(p, "settings-automation-remote-list", rows),
    )
}

fn panel<H: SettingsHost + 'static>(s: &dyn SettingsHost, p: &Pal) -> El {
    let page = s.settings_pages().automation.clone();
    let status = page.panel;
    let enabled = status.as_ref().map(|value| flag(value, "enabled")).unwrap_or(false);
    let read_only = status.as_ref().map(|value| flag(value, "readOnly")).unwrap_or(false);
    let address = status
        .as_ref()
        .map(|value| {
            format!(
                "{}:{}",
                value.get("host").and_then(Value::as_str).unwrap_or("127.0.0.1"),
                value.get("port").and_then(Value::as_u64).unwrap_or(4097)
            )
        })
        .unwrap_or_else(|| "127.0.0.1:4097".to_owned());
    let pin_set = status.as_ref().map(|value| flag(value, "pinSet")).unwrap_or(false);
    let error = status
        .as_ref()
        .and_then(|value| value.get("error"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let pin_state = page.pin.clone().unwrap_or_else(|| {
        if pin_set {
            t!("settings.panel.pin.set").to_string()
        } else {
            t!("settings.panel.pin.unset").to_string()
        }
    });
    let mut rows = vec![
        setting(
            p,
            "settings-panel-enabled",
            t!("settings.panel.enabled.title"),
            t!("settings.panel.enabled.description"),
            switch(p, "settings-panel-enabled-switch", enabled).on_press(move |s: &mut H| {
                s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::TogglePanel {
                    body: serde_json::json!({ "enabled": !enabled }),
                }));
            }),
        ),
        setting(
            p,
            "settings-panel-read-only",
            t!("settings.panel.readOnly.title"),
            t!("settings.panel.readOnly.description"),
            switch(p, "settings-panel-read-only-switch", read_only).on_press(move |s: &mut H| {
                s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::TogglePanel {
                    body: serde_json::json!({ "readOnly": !read_only }),
                }));
            }),
        ),
        setting(
            p,
            "settings-panel-address",
            t!("settings.panel.address.title"),
            t!("settings.panel.address.description"),
            row()
                .key("settings-panel-address-row")
                .gap(8.0)
                .center_y()
                .child(readout(p, address.clone()))
                .child(chip_tx::<H>(p, "settings-panel-open", t!("settings.panel.open").to_string(), move |s, tx| {
                    s.open_external(&format!("http://{address}"), tx);
                })),
        ),
        setting(
            p,
            "settings-panel-pin",
            t!("settings.panel.pin.title"),
            t!("settings.panel.pin.description"),
            row()
                .key("settings-panel-pin-row")
                .gap(8.0)
                .center_y()
                .child(readout(p, pin_state.clone()))
                .child(chip::<H>(p, "settings-panel-pin-rotate", t!("settings.panel.pin.rotate").to_string(), |s| {
                    s.spawn_job(SettingsJob::ActiveServer(SettingsRequest::RotatePanelPin));
                })),
        ),
    ];
    if let Some(message) = error {
        rows.push(setting(
            p,
            "settings-panel-error",
            t!("settings.panel.error.title"),
            &message,
            el(),
        ));
    }
    section(
        p,
        "settings-automation-panel",
        t!("settings.panel.title").to_string(),
        list(p, "settings-automation-panel-list", rows),
    )
}

pub fn view<H: SettingsHost + PopupHost + 'static>(s: &H, p: &Pal) -> El {
    let page = s.settings_pages().automation.clone();
    let body = col()
        .key("settings-automation-body")
        .w_full()
        .gap(20.0)
        .child(heartbeat::<H>(s, p))
        .child(remote::<H>(s, p))
        .child(panel::<H>(s, p))
        .children(page.failed.then(|| {
            text(opencode_i18n::lookup("settings.automation.failed").unwrap_or("The server did not answer. Try again.").to_owned())
                .font(BODY)
                .color(p.danger)
                .wrap()
        }));
    page_with(
        p,
        "settings-automation-page",
        header(p, t!("settings.tab.automation"), t!("settings.automation.description")),
        body,
        true,
    )
}
