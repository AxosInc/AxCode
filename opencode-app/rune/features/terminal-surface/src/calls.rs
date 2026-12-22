
use std::path::{Path, PathBuf};

use opencode_kit::client::Server;
use opencode_kit::persistent_pty::{PersistentPtyInfo, TerminalCreate};
use opencode_kit::pty::PtyStatus;
use rune::Tx;

use crate::{PaneTarget, TerminalJob, TerminalReply, TerminalSurfaceHost, integration, ops, panel_key, persist};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Call {
    #[default]
    Idle,
    Listing,
    Creating,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum After {
    Pane { session: String, pane: Option<PaneTarget> },
    Side { session: String },
    Nothing,
}

#[derive(Clone, Debug, Default)]
pub struct Launch {
    wslenv: Option<String>,
    marks: Vec<String>,
    shell: Option<Option<String>>,
    env_shell: Option<String>,
    integration_dir: Option<PathBuf>,
}

pub fn launch_inputs(host: &dyn TerminalSurfaceHost, srv: &Server) -> Launch {
    Launch {
        wslenv: (srv.is_local() && cfg!(windows)).then(|| integration::wslenv(&host.env_var("WSLENV").unwrap_or_default())),
        marks: host.terminal_marks().to_vec(),
        shell: host.terminal().server_shells.borrow().get(&srv.base).cloned(),
        env_shell: host.env_var("SHELL"),
        integration_dir: host.shell_integration_dir(),
    }
}

pub fn launch(srv: &Server, l: &Launch, create: TerminalCreate, command: Option<String>, args: Vec<String>) -> (TerminalCreate, Option<Option<String>>) {
    let create = match &l.wslenv {
        Some(v) => create.env("WSLENV", v.clone()),
        None => create,
    };
    if l.marks.is_empty() {
        return (create.command(command, args), None);
    }
    let mut asked = None;
    let program = match &command {
        Some(c) if !c.is_empty() => args.is_empty().then(|| c.clone()),
        _ => match &l.shell {
            Some(known) => known.clone(),
            None => {
                let shell = server_shell(srv, l.env_shell.as_deref());
                asked = Some(shell.clone());
                shell
            }
        },
    };
    let marked = program.as_deref().and_then(|p| {
        let shell = integration::Shell::of(p).filter(|sh| l.marks.iter().any(|m| m == sh.id()))?;
        if shell.reads_a_file() && !srv.is_local() {
            return None;
        }
        integration::launch(shell, p, l.integration_dir.as_deref())
    });
    match marked {
        Some((command, args)) => (create.command(Some(command), args), asked),
        None => (create.command(command, args), asked),
    }
}

pub fn invalidate_server_shell(host: &dyn TerminalSurfaceHost, base: Option<&str>) {
    let mut shells = host.terminal().server_shells.borrow_mut();
    match base {
        Some(base) => {
            shells.remove(base);
        }
        None => shells.clear(),
    }
}

fn configured_shell(srv: &Server) -> Option<String> {
    let v = srv.get("/api/config").ok()?;
    let entries = v["data"].as_array().or_else(|| v.as_array())?;
    let end = entries.iter().position(|e| e["type"] == "directory").unwrap_or(entries.len());
    entries[..end]
        .iter()
        .filter(|e| e["type"] == "document")
        .filter_map(|e| e["info"]["shell"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .next_back()
        .map(str::to_owned)
}

fn server_shell(srv: &Server, env_shell: Option<&str>) -> Option<String> {
    let listed = srv.get("/api/config/shell").ok().map(|v| {
        let items = v["data"].as_array().or_else(|| v.as_array()).cloned().unwrap_or_default();
        items
            .iter()
            .filter_map(|i| Some((i["name"].as_str()?.to_owned(), i["path"].as_str()?.to_owned())))
            .collect::<Vec<_>>()
    });
    let listed: Vec<(String, String)> = listed
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, path)| path.as_bytes().get(1) == Some(&b':'))
        .collect();
    if let Some(configured) = configured_shell(srv) {
        if configured.contains(['\\', '/']) || configured.as_bytes().get(1) == Some(&b':') {
            if let Some((_, path)) = listed.iter().find(|(_, p)| p.eq_ignore_ascii_case(&configured)) {
                return Some(path.clone());
            }
            return (configured.as_bytes().get(1) == Some(&b':')).then_some(configured);
        }
        let bare = configured
            .len()
            .checked_sub(4)
            .filter(|&i| configured.is_char_boundary(i) && configured[i..].eq_ignore_ascii_case(".exe"))
            .map_or(configured.as_str(), |i| &configured[..i]);
        return listed
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(&configured) || n.eq_ignore_ascii_case(bare))
            .map(|(_, p)| p.clone());
    }
    let from_env = env_shell
        .filter(|s| srv.is_local() && cfg!(windows) && !s.is_empty())
        .and_then(|s| {
            let path = Path::new(s);
            if path.is_absolute() {
                return path.is_file().then(|| s.to_owned());
            }
            let name = path.file_stem()?.to_string_lossy().to_ascii_lowercase();
            listed.iter().find(|(n, _)| *n == name).map(|(_, p)| p.clone())
        });
    from_env.or_else(|| listed.first().map(|(_, p)| p.clone()))
}

pub fn listing(host: &dyn TerminalSurfaceHost, ws_key: &str) -> bool {
    host.terminal().workspaces.get(ws_key).is_some_and(|ws| ws.call == Call::Listing)
}

pub fn list(host: &mut dyn TerminalSurfaceHost, ws_key: &str, session: String, stored: persist::StoredWorkspace) {
    let order = stored.all.iter().map(|p| p.id.clone()).collect();
    host.spawn_job(TerminalJob::List { ws: ws_key.to_owned(), session, order, active: stored.active });
}

pub fn create(host: &mut dyn TerminalSurfaceHost, srv: &Server, ws_key: &str, session: String, create: TerminalCreate, after: After) {
    let launch = launch_inputs(host, srv);
    let Some(ws) = host.terminal_mut().workspaces.get_mut(ws_key) else { return };
    if ws.call != Call::Idle {
        return;
    }
    ws.call = Call::Creating;
    host.spawn_job(TerminalJob::Create { ws: ws_key.to_owned(), session, create, launch, after });
}

pub fn list_now(srv: &Server, ws: String, session: &str, order: Vec<String>, active: Option<String>) -> TerminalReply {
    let result = srv.terminal_list(session).map_err(|e| e.to_string());
    TerminalReply::Listed { ws, order, active, result }
}

pub fn create_now(srv: &Server, ws: String, session: &str, create: TerminalCreate, l: &Launch, after: After) -> TerminalReply {
    let (create, shell) = launch(srv, l, create, None, Vec::new());
    let plain = create.program().is_none();
    let result = srv.terminal_create(session, &create).map_err(|e| e.to_string());
    TerminalReply::Created { ws, plain, shell, after, result }
}

pub fn listed(host: &mut dyn TerminalSurfaceHost, ws_key: &str, order: &[String], active: Option<String>, result: Result<Vec<PersistentPtyInfo>, String>, tx: &mut Tx) {
    let srv = ops::live_terminals(host).map(|(srv, _)| srv);
    let have: Vec<String> = host.terminal().workspaces.get(ws_key).map(|ws| ws.tabs.iter().map(|t| t.id.clone()).collect()).unwrap_or_default();
    let (tabs, failure) = match (result, srv) {
        (_, None) => (Vec::new(), None),
        (Err(e), _) => (Vec::new(), Some(e)),
        (Ok(mut list), Some(srv)) => {
            list.retain(|info| info.status == PtyStatus::Running && !have.contains(&info.id));
            let rank = |id: &str| order.iter().position(|p| p == id).unwrap_or(usize::MAX);
            list.sort_by_key(|info| rank(&info.id));
            let h: &dyn TerminalSurfaceHost = &*host;
            (list.into_iter().filter_map(|info| ops::persistent_tab(h, srv.clone(), info).ok()).collect(), None)
        }
    };
    let Some(ws) = host.terminal_mut().workspaces.get_mut(ws_key) else { return };
    ws.call = Call::Idle;
    drop(ws.tabs.splice(0..0, tabs));
    ws.failure = failure.filter(|_| ws.tabs.is_empty());
    ws.active = active.filter(|id| ws.tabs.iter().any(|t| &t.id == id)).or_else(|| ws.active.take()).or_else(|| ws.tabs.first().map(|t| t.id.clone()));
    tx.instant();
}

pub fn created(host: &mut dyn TerminalSurfaceHost, ws_key: &str, plain: bool, shell: Option<Option<String>>, after: After, result: Result<PersistentPtyInfo, String>, tx: &mut Tx) {
    if let Some(ws) = host.terminal_mut().workspaces.get_mut(ws_key) {
        ws.call = Call::Idle;
    }
    let Some((srv, _)) = ops::live_terminals(host) else { return };
    if let Some(shell) = shell {
        host.terminal().server_shells.borrow_mut().insert(srv.base.clone(), shell);
    }
    if plain
        && let Ok(info) = &result
        && !info.command.is_empty()
    {
        host.terminal().server_shells.borrow_mut().insert(srv.base.clone(), Some(info.command.clone()));
    }
    let id = match result {
        Ok(info) => {
            let id = info.id.clone();
            let here = host.terminal().workspaces.get(ws_key).is_some_and(|ws| ws.tabs.iter().any(|t| t.id == id));
            let tab = if here { Ok(None) } else { ops::persistent_tab(host, srv, info).map(Some) };
            tab.map(|tab| (id, tab))
        }
        Err(e) => Err(e),
    };
    let Some(ws) = host.terminal_mut().workspaces.get_mut(ws_key) else { return };
    let id = match id {
        Ok((id, tab)) => {
            ws.failure = None;
            ws.tabs.extend(tab);
            ws.active = Some(id.clone());
            id
        }
        Err(_) if !ws.tabs.is_empty() => return,
        Err(e) => {
            ws.failure = Some(e);
            tx.instant();
            return;
        }
    };
    let key = panel_key(&id);
    let routed = |host: &dyn TerminalSurfaceHost, session: &str| host.active_session_id() == Some(session);
    match after {
        After::Pane { session, pane } => {
            host.show_pane_tab(&session, &key, pane, tx);
            if routed(host, &session) {
                ops::focus_terminal_surface(host);
            }
        }
        After::Side { session } => host.keeping_keyboard(&mut |h: &mut dyn TerminalSurfaceHost| h.show_side_tab(&session, &key, None)),
        After::Nothing => {}
    }
    persist::queue_terminal_save(host);
    tx.instant();
}