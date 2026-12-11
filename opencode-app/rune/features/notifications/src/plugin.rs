
use crate::host::NotificationsHost;
use crate::{COORDINATOR, SinkState, strip_bidi};

pub const PLUGIN_CAP: usize = 20;
const CLAIMED_CAP: usize = 500;

pub struct PluginNotice<'a> {
    pub plugin_id: &'a str,
    pub dedup_id: Option<&'a str>,
    pub title: &'a str,
    pub body: &'a str,
    pub session: Option<&'a str>,
    pub server: &'a str,
    pub is_error: bool,
    pub callback_id: Option<&'a str>,
}

pub fn claim_plugin_notice(plugin_id: &str, dedup_id: &str) -> bool {
    let key = format!("plugin:{plugin_id}\0{dedup_id}");
    COORDINATOR.with_borrow_mut(|c| {
        if c.plugin_claimed.iter().any(|k| k == &key) {
            return false;
        }
        if c.plugin_claimed.len() >= CLAIMED_CAP {
            c.plugin_claimed.pop_front();
        }
        c.plugin_claimed.push_back(key);
        true
    })
}

pub fn post_plugin_os(host: &mut dyn NotificationsHost, notice: &PluginNotice<'_>) -> bool {
    let prefs = host.notification_prefs();
    let allowed = if notice.is_error { prefs.errors } else { prefs.agent };
    if !allowed || host.is_window_focused() {
        return false;
    }
    let window = host.window_id().to_owned();
    let SinkState::Ready(sink) = &mut host.notifier_mut().state else {
        return false;
    };
    if sink.focused() {
        return false;
    }
    let os_id = COORDINATOR.with_borrow_mut(|c| match notice.dedup_id.filter(|s| !s.is_empty()) {
        Some(id) => {
            use std::hash::{Hash, Hasher};
            let mut h = std::hash::DefaultHasher::new();
            notice.plugin_id.hash(&mut h);
            id.hash(&mut h);
            let digest = h.finish();
            format!("plugin-{}-{}-{digest:016x}", sanitize_id(notice.plugin_id), sanitize_id(id))
        }
        None => {
            c.plugin_seq = c.plugin_seq.wrapping_add(1);
            format!("plugin-{}-{}", sanitize_id(notice.plugin_id), c.plugin_seq)
        }
    });
    let mut info: Vec<(&str, &str)> = vec![
        ("kind", "plugin"),
        ("plugin_id", notice.plugin_id),
        ("window", window.as_str()),
        ("server", notice.server),
    ];
    if let Some(session) = notice.session.filter(|s| !s.is_empty()) {
        info.push(("session", session));
    }
    if let Some(cb) = notice.callback_id.filter(|s| !s.is_empty()) {
        info.push(("callback_id", cb));
    }
    let (title, body) = (strip_bidi(notice.title), strip_bidi(notice.body));
    COORDINATOR.with_borrow_mut(|c| {
        c.plugin_shown.retain(|(id, ..)| id != &os_id);
        while c.plugin_shown.len() >= PLUGIN_CAP
            && let Some((oldest, ..)) = c.plugin_shown.pop_front()
        {
            sink.remove(&oldest);
        }
        let posted = sink.post_raw(&os_id, &title, &body, &info);
        if posted {
            c.plugin_shown.push_back((os_id, notice.plugin_id.to_owned(), window.clone()));
        }
        posted
    })
}

pub fn clear_plugin_notifications(host: &mut dyn NotificationsHost, plugin_id: &str) {
    if COORDINATOR.with_borrow(|c| c.plugin_shown.is_empty()) {
        return;
    }
    let window = host.window_id().to_owned();
    let SinkState::Ready(sink) = &mut host.notifier_mut().state else {
        return;
    };
    COORDINATOR.with_borrow_mut(|c| {
        c.plugin_shown.retain(|(os_id, owner_plugin, owner_window)| {
            if owner_plugin == plugin_id && *owner_window == window {
                sink.remove(os_id);
                return false;
            }
            true
        });
    });
}

fn sanitize_id(raw: &str) -> String {
    raw.chars()
        .take(64)
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' })
        .collect()
}