
use opencode_kit::servers::{HttpBase, ServerKey};
use opencode_servers::ServerConn;
use opencode_servers::settings::{self, Input};

pub use crate::host::{ServerEntry as Server, ServerKind as Kind};
use crate::host::SettingsHost;

pub(crate) fn fallback_own() -> Server {
    let conn = ServerConn::Sidecar { http: HttpBase::new(""), display_name: None, label: None };
    let availability = settings::availability(Input {
        connection: Some(&conn),
        source: None,
        health: None,
        signed_out: false,
    });
    Server {
        key: ServerKey::sidecar(),
        name: opencode_i18n::t!("server.thisComputer").to_owned(),
        kind: Kind::Own { address: String::new() },
        connection: Some(conn),
        health: None,
        availability,
    }
}

pub fn list(s: &dyn SettingsHost) -> Vec<Server> {
    let mut items = s.servers_inventory();
    if items.is_empty() {
        items.push(fallback_own());
    }
    items
}

pub fn selected(s: &dyn SettingsHost) -> Server {
    let all = list(s);
    let key = &s.settings_pages().server.key;
    all.iter()
        .find(|x| x.key == *key)
        .or_else(|| all.first())
        .cloned()
        .unwrap_or_else(fallback_own)
}