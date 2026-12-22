
use std::collections::{HashMap, HashSet};

use opencode_kit::client::Request;
use opencode_kit::servers::ServerKey;

use crate::settings::{StartIn, Worktree};
use crate::{App, Source};

#[derive(Default)]
pub struct ServerDirectories {
    dirs: HashMap<ServerKey, String>,
    refreshed_empty: HashSet<ServerKey>,
}

pub(crate) static SERVER_DIRECTORIES: opencode_kernel::Slot<ServerDirectories> = opencode_kernel::Slot::new();

pub(crate) fn ask(s: &App) {
    if let Source::Live { requests: Some(r), .. } = &*s.source {
        r.send(Request::DefaultDirectory).ok();
    }
}

pub(crate) fn answered(s: &mut App, directory: String) {
    if directory.is_empty() {
        return;
    }
    let server = crate::servers::runtime::current();
    let prev = s.kernel.slots.get_mut(&SERVER_DIRECTORIES).dirs.insert(server.clone(), directory.clone());
    if prev.is_none() && s.projects.is_empty() && crate::arg("--directory").is_none() {
        let home = (*s.home).clone();
        if *s.default_dir == home && !s.tabs.iter().any(|t| t.server != server) {
            *s.default_dir = directory.clone();
        }
        let mut updated = false;
        for tab in s.tabs.iter_mut() {
            if tab.server == server && tab.is_draft() && tab.directory == home {
                tab.directory.clone_from(&directory);
                updated = true;
            }
        }
        if updated {
            s.save_tabs();
        }
    }
    if s.composer_ext.pickers.models.is_empty()
        && s.kernel.slots.get_mut(&SERVER_DIRECTORIES).refreshed_empty.insert(server)
    {
        crate::connect::picker_reads::refresh(s);
    }
}

pub(crate) fn server_directory(s: &App) -> Option<&str> {
    s.kernel.slots.get(&SERVER_DIRECTORIES).dirs.get(&crate::servers::runtime::current()).map(String::as_str)
}

pub(crate) fn resolve(s: &App, here: Option<String>) -> Option<String> {
    match s.settings.start_in {
        StartIn::Directory => match server_directory(s) {
            Some(dir) => Some(dir.to_owned()),
            None => {
                ask(s);
                here
            }
        },
        StartIn::Project => {
            let picked = match s.settings.worktree {
                Worktree::Default => here.map(|dir| s.project_at(&dir).map_or(dir, |p| p.directory.clone())),
                Worktree::New | Worktree::LastUsed => here,
            };
            picked.or_else(|| match server_directory(s) {
                Some(dir) => Some(dir.to_owned()),
                None => {
                    ask(s);
                    None
                }
            })
        }
    }
}