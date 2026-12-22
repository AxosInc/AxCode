
use std::io::ErrorKind;
#[cfg(not(target_arch = "wasm32"))]
use std::net::TcpStream;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use rune::time::Instant;

use opencode_kit::client::Server;
use opencode_kit::persistent_pty::PersistentPtySnapshot;
#[cfg(not(target_arch = "wasm32"))]
use opencode_kit::persistent_pty::attachment_id;
use rune::Waker;
use rune::machine::Effects;
use serde_json::Value;
use tungstenite::Message;
#[cfg(not(target_arch = "wasm32"))]
use tungstenite::WebSocket;
#[cfg(not(target_arch = "wasm32"))]
use tungstenite::stream::MaybeTlsStream;

use crate::connection::{Connection, Effect, Event, Failure, Size, Sizing};
use crate::core::VtCore;
#[cfg(not(target_arch = "wasm32"))]
use crate::inbox::SocketWait;
use crate::pty::{
    COALESCE_BUDGET, COALESCE_MAX_BYTES, Screen, SessionStatus, SharedState, TerminalConfig, WorkerCmd,
    apply_worker_cmd, build_core,
};
use crate::types::VtEvent;

#[cfg(not(target_arch = "wasm32"))]
type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

#[cfg(target_arch = "wasm32")]
#[path = "persistent_pty_web.rs"]
pub(crate) mod web;

const DEFAULT_CURSOR: &[u8] = b"\x1b[5 q";

const CTRL_BREAK: &[u8] = b"\x1b[17;29;0;1;8;1_\x1b[3;70;0;1;264;1_\x1b[3;70;0;0;264;1_\x1b[17;29;0;0;0;1_";

pub const DISCONNECTED: &str = "Terminal disconnected";
pub const CONNECTION_FAILED: &str = "Terminal connection failed";
pub const OUTDATED: &str = "This server is too old for terminals; update OpenCode on it";

struct Grid {
    cell_px: (u32, u32),
    size: Size,
}

impl Grid {
    fn resize(&mut self, core: &mut VtCore, size: Size) {
        self.size = size;
        core.resize(size.0, size.1, self.cell_px.0, self.cell_px.1);
    }
}

enum Flow {
    Continue,
    End(Option<SessionStatus>),
}

#[allow(clippy::too_many_arguments)]
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn run_persistent_worker(
    server: Server,
    pty_id: String,
    config: TerminalConfig,
    observer: bool,
    cmd_rx: Receiver<WorkerCmd>,
    wait: Arc<SocketWait>,
    shared: Arc<SharedState>,
    waker: Waker,
) {
    let id = attachment_id();
    let (snapshot, url) = match fetch(&server, &pty_id, &id, observer) {
        Ok(start) => start,
        Err(status) => return finish(&shared, &waker, status),
    };
    let Some((mut screen, mut grid)) = restore(&config, &snapshot, &shared, &waker) else { return };
    let mut conn = Connection::new();
    let mut sizing = Sizing::Unmeasured;
    let mut ws = match connect(&url) {
        Ok(socket) => socket,
        Err(_) => return errored(&mut conn, &shared, &waker),
    };
    tcp(&ws).set_nodelay(true).ok();
    if wait.watch(tcp(&ws)).is_err() {
        return finish(&shared, &waker, failed(Failure::Failed));
    }
    shared.set_status(SessionStatus::Connected);
    waker();

    let console = opencode_kit::path::windows(&snapshot.info.cwd);
    let mut worker = Worker { conn: &mut conn, sizing: &mut sizing, grid: &mut grid, screen: &mut screen, shared: &shared, waker: &waker, id: &id, console, unflushed: false };
    let end = loop {
        let (flow, more) = worker.step(&cmd_rx, &mut ws);
        if let Flow::End(status) = flow {
            break status;
        }
        let timeout = if more { Some(std::time::Duration::ZERO) } else { worker.next_deadline() };
        wait.wait(tcp(&ws), worker.unflushed, timeout);
    };
    wait.forget(tcp(&ws));
    match end {
        Some(status) => finish(&shared, &waker, status),
        None => {
            tcp(&ws).set_nonblocking(false).ok();
            ws.close(None).ok();
            ws.flush().ok();
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn connect(url: &str) -> tungstenite::Result<Socket> {
    use tungstenite::client::IntoClientRequest as _;
    let request = url.into_client_request()?;
    let uri = request.uri();
    let host = uri.host().ok_or(tungstenite::Error::Url(tungstenite::error::UrlError::NoHostName))?;
    let host = host.trim_start_matches('[').trim_end_matches(']').to_owned();
    let tls = uri.scheme_str() == Some("wss");
    let port = uri.port_u16().unwrap_or(if tls { 443 } else { 80 });
    let tcp = TcpStream::connect((host.as_str(), port))?;
    match tungstenite::client_tls_with_config(request, tcp, None, tls.then(net_trust::rustls_client_config).flatten().map(tungstenite::Connector::Rustls)) {
        Ok((socket, _)) => Ok(socket),
        Err(tungstenite::HandshakeError::Failure(e)) => Err(e),
        Err(tungstenite::HandshakeError::Interrupted(_)) => Err(tungstenite::Error::Io(ErrorKind::WouldBlock.into())),
    }
}

fn fetch(server: &Server, pty_id: &str, id: &str, observer: bool) -> Result<(PersistentPtySnapshot, String), SessionStatus> {
    let snapshot = server.terminal_snapshot(pty_id).map_err(|e| gone(&e))?;
    let from = if replays_all(&snapshot) { 0 } else { snapshot.info.tail };
    let url = server.terminal_connect_url(pty_id, from, id, observer).map_err(|e| gone(&e))?;
    Ok((snapshot, url))
}

fn replays_all(snapshot: &PersistentPtySnapshot) -> bool {
    snapshot.info.head == 0
}

fn restore(config: &TerminalConfig, snapshot: &PersistentPtySnapshot, shared: &SharedState, waker: &Waker) -> Option<(Screen, Grid)> {
    let core = build_core(config, None).ok()?;
    let mut screen = Screen::new(core, false);
    let mut grid = Grid { cell_px: (config.cell_w_px.max(1), config.cell_h_px.max(1)), size: (config.cols.max(1), config.rows.max(1)) };
    grid.resize(&mut screen.core, snapshot.info.size);
    screen.core.feed(DEFAULT_CURSOR);
    if !replays_all(snapshot) {
        screen.core.feed(&snapshot.checkpoint);
    }
    let _ = screen.core.take_pty_writes();
    screen.changed(shared, waker);
    Some((screen, grid))
}

fn errored(conn: &mut Connection, shared: &SharedState, waker: &Waker) {
    for effect in conn.step(Event::SocketErrored) {
        if let Effect::Fail(failure) = effect {
            return finish(shared, waker, failed(failure));
        }
    }
}

trait Link {
    fn read(&mut self) -> tungstenite::Result<Message>;
    fn send(&mut self, message: Message) -> tungstenite::Result<()>;
    fn flush(&mut self) -> tungstenite::Result<()>;
}

#[cfg(not(target_arch = "wasm32"))]
impl Link for Socket {
    fn read(&mut self) -> tungstenite::Result<Message> {
        WebSocket::read(self)
    }
    fn send(&mut self, message: Message) -> tungstenite::Result<()> {
        WebSocket::send(self, message)
    }
    fn flush(&mut self) -> tungstenite::Result<()> {
        WebSocket::flush(self)
    }
}

struct Worker<'a> {
    conn: &'a mut Connection,
    sizing: &'a mut Sizing,
    grid: &'a mut Grid,
    screen: &'a mut Screen,
    shared: &'a SharedState,
    waker: &'a Waker,
    id: &'a str,
    console: bool,
    unflushed: bool,
}

impl Worker<'_> {
    fn next_deadline(&self) -> Option<std::time::Duration> {
        let now = Instant::now();
        [self.screen.publish.deadline(), self.sizing.deadline()].into_iter().flatten().min().map(|at| at.saturating_duration_since(now))
    }

    fn step(&mut self, cmd_rx: &Receiver<WorkerCmd>, ws: &mut impl Link) -> (Flow, bool) {
        let mut dirty = false;
        let mut events = Vec::new();
        let mut show = Vec::new();
        let now = Instant::now();
        loop {
            match cmd_rx.try_recv() {
                Ok(WorkerCmd::Shutdown) | Err(TryRecvError::Disconnected) => return (Flow::End(None), false),
                Ok(WorkerCmd::Resize { cols, rows, cell_w_px, cell_h_px }) => {
                    self.grid.cell_px = (cell_w_px.max(1), cell_h_px.max(1));
                    let size = self.grid.size;
                    self.grid.resize(&mut self.screen.core, size);
                    events.extend(self.sizing.sampled((cols.max(1), rows.max(1)), now).map(Event::SizeChanged));
                    dirty = true;
                }
                Ok(WorkerCmd::SetTheme(theme)) => {
                    self.screen.core.set_theme(theme);
                    let _ = self.screen.core.take_pty_writes();
                    dirty = true;
                }
                Ok(WorkerCmd::Interact) => events.push(Event::Interacted),
                Ok(WorkerCmd::Break) if self.console => events.push(Event::Input(CTRL_BREAK.to_vec())),
                Ok(WorkerCmd::Show(reply)) => show.push(reply),
                Ok(cmd) => {
                    let (mut input, mut resized) = (Vec::new(), None);
                    if !apply_worker_cmd(cmd, &mut self.screen.core, self.shared, &mut input, &mut resized, &mut dirty) {
                        return (Flow::End(None), false);
                    }
                    if !input.is_empty() {
                        events.push(Event::Input(input));
                    }
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        events.extend(self.sizing.due(now).map(Event::SizeChanged));
        for event in events {
            let effects = self.conn.step(event);
            if let Some(flow) = self.carry_out(effects, ws) {
                return (flow, false);
            }
        }

        let burst = Instant::now();
        let mut fed = 0usize;
        let mut more = false;
        loop {
            if fed >= COALESCE_MAX_BYTES || burst.elapsed() >= COALESCE_BUDGET {
                more = true;
                break;
            }
            let event = match ws.read() {
                Ok(Message::Binary(bytes)) if self.conn.accepts_output() => {
                    fed += bytes.len();
                    self.screen.feed(&bytes, self.shared, self.waker);
                    let _ = self.screen.core.take_pty_writes();
                    dirty = true;
                    continue;
                }
                Ok(Message::Text(text)) => {
                    let Ok(msg) = serde_json::from_str::<Value>(text.as_str()) else { continue };
                    if msg["type"].as_str() == Some("title_changed") {
                        let title = msg["title"].as_str().unwrap_or_default().to_owned();
                        self.shared.events.lock().push(VtEvent::TitleChanged(title));
                        dirty = true;
                        continue;
                    }
                    if msg["type"].as_str() == Some("attached")
                        && let Some(title) = msg["info"]["title"].as_str().filter(|t| !t.is_empty())
                    {
                        self.shared.events.lock().push(VtEvent::TitleChanged(title.to_owned()));
                    }
                    let Some(event) = message(&msg, self.id) else { continue };
                    event
                }
                Ok(Message::Close(frame)) if frame.as_ref().is_some_and(|f| u16::from(f.code) == 4404) => Event::Exited { code: None },
                Ok(Message::Close(_)) => Event::SocketClosed,
                Ok(_) => continue,
                Err(tungstenite::Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => break,
                Err(tungstenite::Error::Io(e)) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => Event::SocketClosed,
            };
            let ended = matches!(event, Event::Exited { .. } | Event::SocketClosed);
            let effects = self.conn.step(event);
            dirty = true;
            if let Some(flow) = self.carry_out(effects, ws) {
                return (flow, false);
            }
            if let (true, Connection::Exited { code }) = (ended, &*self.conn) {
                let code = *code;
                self.screen.last(self.shared, self.waker);
                return (Flow::End(Some(SessionStatus::Exited { code })), false);
            }
        }

        if self.unflushed {
            self.unflushed = match ws.flush() {
                Ok(()) => false,
                Err(tungstenite::Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => true,
                Err(_) => return (Flow::End(Some(failed(Failure::Disconnected))), false),
            };
        }

        if dirty {
            self.screen.changed(self.shared, self.waker);
        } else {
            self.screen.woke(self.shared, self.waker);
        }
        for reply in show {
            self.screen.show(self.shared, self.waker, reply);
        }
        (Flow::Continue, more)
    }

    fn carry_out(&mut self, effects: Effects<Effect>, ws: &mut impl Link) -> Option<Flow> {
        for effect in effects {
            match effect {
                Effect::Resize { size, checkpoint, reset } => {
                    let core = &mut self.screen.core;
                    self.grid.resize(core, size);
                    if reset {
                        core.feed(b"\x1bc");
                        core.feed(DEFAULT_CURSOR);
                    }
                    if let Some(checkpoint) = checkpoint {
                        core.feed(&checkpoint);
                    }
                    let _ = core.take_pty_writes();
                }
                Effect::Send { size, input } => match ws.send(Message::Binary(frame(size, input.as_deref()).into())) {
                    Ok(()) => {}
                    Err(tungstenite::Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => self.unflushed = true,
                    Err(_) => {
                        self.screen.last(self.shared, self.waker);
                        return Some(Flow::End(Some(failed(Failure::Disconnected))));
                    }
                },
                Effect::Fail(failure) => {
                    self.screen.last(self.shared, self.waker);
                    return Some(Flow::End(Some(failed(failure))));
                }
            }
        }
        None
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn tcp(ws: &Socket) -> &TcpStream {
    match ws.get_ref() {
        MaybeTlsStream::Plain(tcp) => tcp,
        MaybeTlsStream::Rustls(tls) => tls.get_ref(),
        _ => unreachable!("tungstenite connects plain or rustls streams"),
    }
}

fn message(msg: &Value, id: &str) -> Option<Event> {
    Some(match msg["type"].as_str()? {
        "attached" => Event::Attached {
            controller: msg["role"].as_str() == Some("controller"),
            protocol: msg["inputProtocol"].as_u64(),
            size: size_of(&msg["info"]["size"]),
        },
        "resized" => Event::Resized {
            size: size_of(msg)?,
            checkpoint: msg["checkpoint"].as_str().and_then(opencode_kit::model::base64_decode),
        },
        "replay_complete" => Event::ReplayComplete,
        "controller_changed" => Event::ControllerChanged { ours: msg["attachmentID"].as_str() == Some(id) },
        "exited" => Event::Exited { code: msg["exitCode"].as_u64().and_then(|c| u32::try_from(c).ok()) },
        _ => return None,
    })
}

fn failed(failure: Failure) -> SessionStatus {
    SessionStatus::Failed(
        match failure {
            Failure::Disconnected => DISCONNECTED,
            Failure::Failed => CONNECTION_FAILED,
            Failure::Outdated => OUTDATED,
        }
        .into(),
    )
}

fn frame(size: Size, data: Option<&[u8]>) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + data.map_or(0, <[u8]>::len));
    out.push(u8::from(data.is_some()));
    out.extend_from_slice(&size.0.to_be_bytes());
    out.extend_from_slice(&size.1.to_be_bytes());
    if let Some(d) = data {
        out.extend_from_slice(d);
    }
    out
}

fn size_of(v: &Value) -> Option<Size> {
    let dim = |k: &str| v[k].as_u64().and_then(|n| u16::try_from(n).ok()).filter(|&n| n > 0);
    Some((dim("cols")?, dim("rows")?))
}

fn gone(err: &opencode_kit::wire_error::WireError) -> SessionStatus {
    if err.status() == Some(404) {
        SessionStatus::Exited { code: None }
    } else {
        failed(Failure::Failed)
    }
}

fn finish(shared: &SharedState, waker: &Waker, status: SessionStatus) {
    shared.set_status(status);
    waker();
}