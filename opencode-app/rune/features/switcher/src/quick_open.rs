
use opencode_i18n::t;
use opencode_kit::model::Project;
use opencode_kit::servers::ServerKey;
use opencode_ui::keymap::Bind;
use rune::{KeyEvent, Tx};

use crate::entries::{Action, Entry, matches};
use crate::{SwitcherHost, SwitcherMode, close, folder_name, open_with_tx, servers};

pub const RECENT_PROJECTS: usize = 5;

pub fn open_quick_open(host: &mut dyn SwitcherHost, tx: &mut Tx) {
    tx.instant();
    open_with_tx(host, SwitcherMode::QuickOpen, tx);
}

pub(crate) fn key(host: &mut dyn SwitcherHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !host.switcher().is_open() || !Bind::QuickOpen.matches_tx(ev, tx) {
        return false;
    }
    if host.switcher().mode == SwitcherMode::QuickOpen {
        tx.instant();
        close(host, true);
    } else {
        open_quick_open(host, tx);
    }
    true
}

pub(crate) fn projects(host: &dyn SwitcherHost, q: &str) -> Vec<Entry> {
    let typed = !q.is_empty();
    let own = host.active_server();
    let own_tag = servers::own_tag(host);
    let (used, other) = host.listed_projects();
    let mut out: Vec<Entry> = used.into_iter().chain(other.into_iter().filter(|_| typed)).map(|p| entry(&own, own_tag.as_deref(), p)).collect();
    for r in &host.switcher().remotes {
        let listed = r.used.iter().chain(r.other.iter().filter(|_| typed));
        out.extend(listed.map(|p| entry(&r.server, r.tag.as_deref(), p)));
    }
    if typed {
        out.retain(|e| matches(e, q));
    } else {
        out.truncate(RECENT_PROJECTS);
    }
    out
}

fn entry(server: &ServerKey, tag: Option<&str>, p: &Project) -> Entry {
    let title = if p.name.is_empty() { folder_name(&p.directory) } else { p.name.clone() };
    Entry {
        key: format!("project:{server}:{}", p.directory),
        action: Action::Project { server: server.clone(), directory: p.directory.clone() },
        title,
        project: p.id.clone(),
        description: servers::located(&p.directory, tag),
        hint: None,
        chord: None,
        group: t!("palette.group.projects"),
        updated: None,
        open: false,
        archived: false,
    }
}