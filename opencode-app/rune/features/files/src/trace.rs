
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;
use std::ops::ControlFlow;
use std::sync::OnceLock;
use std::sync::mpsc::Sender;

use opencode_code_view::{CodeDocState, TraceHooks};
use rune::time::Instant;
use serde_json::{Value, json};

static OUT: OnceLock<Option<(Sender<String>, Instant)>> = OnceLock::new();

fn arg(name: &str) -> Option<String> {
    let a = rune::extra_args();
    a.iter().position(|x| x == name).and_then(|i| a.get(i + 1).cloned())
}

fn out() -> Option<&'static (Sender<String>, Instant)> {
    OUT.get_or_init(|| {
        let path = arg("--files-trace")?;
        let (sender, lines) = std::sync::mpsc::channel::<String>();
        rune::task::serve("files-trace", lines, move |line: String| {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
                drop(writeln!(f, "{line}"));
            }
            ControlFlow::Continue(())
        })
        .ok()?;
        Some((sender, Instant::now()))
    })
    .as_ref()
}

struct Pending {
    line: Value,
    from: Instant,
    key: String,
}

fn key(sid: &str, path: &str) -> String {
    format!("file-code-{sid}-{path}-scroll")
}

fn scroll(key: &str) -> Option<[u32; 2]> {
    VIEWS.with(|v| v.borrow().get(key).map(|&(_, first, last)| [first, last]))
}

pub fn on() -> bool {
    out().is_some()
}

pub fn view() {
    if on() {
        BUILD.with(|b| b.set(b.get() + 1));
    }
}

pub fn row(key: &str, n: u32) {
    let build = BUILD.with(std::cell::Cell::get);
    VIEWS.with(|v| {
        let mut v = v.borrow_mut();
        let e = v.entry(key.to_owned()).or_insert((build, n, n));
        if e.0 != build {
            *e = (build, n, n);
        }
        e.1 = e.1.min(n);
        e.2 = e.2.max(n);
    });
}

pub fn hooks() -> TraceHooks {
    TraceHooks { on, view, row }
}

thread_local! {
    static CHANGED: RefCell<HashMap<(String, String), Instant>> = RefCell::new(HashMap::new());
    static PENDING: RefCell<Vec<Pending>> = const { RefCell::new(Vec::new()) };
    static FRAMES: RefCell<Vec<(Instant, Instant, f64, f64)>> = const { RefCell::new(Vec::new()) };
    static VIEWS: RefCell<HashMap<String, (u64, u32, u32)>> = RefCell::new(HashMap::new());
    static BUILD: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static PLUGIN: RefCell<Vec<Value>> = const { RefCell::new(Vec::new()) };
}

pub fn plugin(plugin: &str, kind: &str, name: &str, args: &str, us: u64) {
    if !on() {
        return;
    }
    PLUGIN.with(|l| {
        let mut l = l.borrow_mut();
        if l.len() < 128 {
            l.push(json!({ "plugin": plugin, "kind": kind, "name": name, "args": args, "us": us }));
        }
    });
}

fn us(origin: Instant, at: Instant) -> u64 {
    at.saturating_duration_since(origin).as_micros() as u64
}

pub fn changed(sid: &str, path: &str) {
    if out().is_none() {
        return;
    }
    CHANGED.with(|c| {
        c.borrow_mut().entry((sid.to_owned(), path.to_owned())).or_insert_with(Instant::now);
    });
}

pub fn landed(sid: &str, path: &str, attempt: u64, times: [Instant; 3], swap: Instant, doc: Option<&CodeDocState>) {
    let Some((_, origin)) = out() else { return };
    let end = Instant::now();
    let changed = CHANGED.with(|c| c.borrow_mut().remove(&(sid.to_owned(), path.to_owned())));
    let line = json!({
        "path": path,
        "attempt": attempt,
        "bytes": doc.map(|d| d.size_bytes()),
        "lines": doc.map(|d| d.line_count()),
        "doc": doc.map(|d| json!({
            "missing": d.content().is_missing(),
            "binary": d.content().is_binary(),
            "failed": d.content().is_failed(),
            "selection": d.selection().map(|s| [s.start, s.end]),
            "find": d.find_query(),
            "find_active": d.active_match_index(),
            "find_count": d.match_count(),
        })),
        "scroll_before": scroll(&key(sid, path)),
        "changed_us": changed.map(|t| us(*origin, t)),
        "read_start_us": us(*origin, times[0]),
        "read_bytes_us": us(*origin, times[1]),
        "read_ready_us": us(*origin, times[2]),
        "swap_start_us": us(*origin, swap),
        "swap_end_us": us(*origin, end),
        "swap_us": end.saturating_duration_since(swap).as_micros() as u64,
    });
    PENDING.with(|p| p.borrow_mut().push(Pending { line, from: changed.unwrap_or(times[0]), key: key(sid, path) }));
}

pub fn kept(sid: &str, path: &str, attempt: u64, why: &str) {
    let Some((sender, origin)) = out() else { return };
    CHANGED.with(|c| c.borrow_mut().remove(&(sid.to_owned(), path.to_owned())));
    drop(sender.send(json!({ "path": path, "attempt": attempt, "kept": why, "at_us": us(*origin, Instant::now()) }).to_string()));
}

pub fn review_asked(sid: &str, revision: u64) {
    let Some((sender, origin)) = out() else { return };
    drop(sender.send(json!({ "review": "asked", "sid": sid, "revision": revision, "at_us": us(*origin, Instant::now()) }).to_string()));
}

pub fn review_landed(sid: &str, revision: u64, swap: Instant, files: usize) {
    let Some((_, origin)) = out() else { return };
    let end = Instant::now();
    let line = json!({
        "review": "landed",
        "sid": sid,
        "revision": revision,
        "files": files,
        "swap_start_us": us(*origin, swap),
        "swap_end_us": us(*origin, end),
        "swap_us": end.saturating_duration_since(swap).as_micros() as u64,
    });
    PENDING.with(|p| p.borrow_mut().push(Pending { line, from: swap, key: String::new() }));
}

pub fn frame(f: &rune::FrameEncoded) {
    let Some((sender, origin)) = out() else { return };
    if f.outcome() != rune::FrameOutcome::Drawn {
        return;
    }
    let plugin_calls = PLUGIN.with(|l| std::mem::take(&mut *l.borrow_mut()));
    let following = CHANGED.with(|c| !c.borrow().is_empty()) || PENDING.with(|p| !p.borrow().is_empty());
    if !following {
        FRAMES.with(|fr| fr.borrow_mut().clear());
        return;
    }
    let (update, encode) = (f.update_ms().unwrap_or(0.0), f.encode_ms().unwrap_or(0.0));
    FRAMES.with(|fr| {
        let mut fr = fr.borrow_mut();
        if fr.len() >= 4096 {
            fr.drain(..2048);
        }
        fr.push((f.started().unwrap_or(f.at()), f.at(), update, encode));
    });
    let pending: Vec<Pending> = PENDING.with(|p| std::mem::take(&mut *p.borrow_mut()));
    for mut pending in pending {
        let frames: Vec<Value> = FRAMES.with(|fr| {
            fr.borrow()
                .iter()
                .filter(|(_, end, _, _)| *end >= pending.from)
                .map(|(start, end, u, e)| json!([us(*origin, *start), us(*origin, *end), u, e]))
                .collect()
        });
        pending.line["drawn_us"] = json!(us(*origin, f.at()));
        pending.line["drawn_update_ms"] = json!(update);
        pending.line["drawn_encode_ms"] = json!(encode);
        pending.line["frames"] = Value::Array(frames);
        pending.line["scroll_after"] = json!(scroll(&pending.key));
        pending.line["plugin"] = Value::Array(plugin_calls.clone());
        drop(sender.send(pending.line.to_string()));
    }
}