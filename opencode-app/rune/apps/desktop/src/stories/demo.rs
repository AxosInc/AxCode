
use rune::{Key, KeyEvent, Mods, Tx};
use serde_json::Value;

use opencode_kit::model::{SessionInfo, Transcript};

use crate::stories::demo_script::{self, Ids};
use crate::tabs::Tab;
use crate::{App, Route};

#[derive(Default)]
pub struct Demo {
    run: u32,
    paused: Option<(i64, Vec<demo_script::Event>)>,
}

pub fn requested() -> bool {
    crate::arg("--scene").as_deref() == Some("demo")
}

pub fn start(s: &mut App) {
    if !matches!(*s.source, crate::Source::Fixture) {
        return;
    }
    s.fixture_run.fixture["reply"] = Value::Array(Vec::new());
    s.fixture_run.fixture["stream"]["played"] = true.into();
    s.fixture_run.demo.run += 1;
    s.fixture_run.demo.paused = None;
    let ids = Ids::new(s.fixture_run.demo.run);
    clear(s);
    let from = s.sessions.first().cloned().unwrap_or_default();
    s.sessions.insert(0, SessionInfo {
        id: ids.session.clone(),
        project: from.project,
        directory: from.directory.clone(),
        title: "New session".into(),
        model: from.model,
        agent: "build".into(),
        created: *s.now_ms,
        updated: *s.now_ms,
        ..Default::default()
    });
    s.transcripts.insert(ids.session.clone(), Transcript { session: ids.session.clone(), messages: Vec::new() });
    s.tabs.push(Tab::session(ids.session.clone(), "", from.directory));
    *s.route = Route::here(ids.session.clone());
    s.composer.clear();
    let now = *s.clock;
    for (t, ty, data) in demo_script::events(&ids) {
        s.fixture_run.playback.push_back((now + t, ty, data));
    }
    s.fixture_run.playback.make_contiguous().sort_by(|a, b| a.0.total_cmp(&b.0));
    s.wake_at_playback();
}

fn clear(s: &mut App) {
    let mine = |id: &str| id.starts_with("ses_demo");
    s.fixture_run.playback.clear();
    s.sessions.retain(|x| !mine(&x.id));
    s.tabs.retain(|t| !mine(&t.id));
    s.transcripts.retain(|id, _| !mine(id));
    s.running.retain(|id| !mine(id));
    s.inboxes.retain(|id, _| !mine(id));
    s.pending.retain(|p| !mine(p.session()));
}

pub fn apply(s: &mut App, ty: &str, data: &Value, tx: &mut Tx) {
    match ty {
        "demo.type" => {
            s.composer.focused = true;
            s.composer.insert(data["text"].as_str().unwrap_or(""));
        }
        "demo.send" => s.submit(false, tx),
        "demo.child" => {
            let Route::Session { id: parent, .. } = (*s.route).clone() else { return };
            let id = data["id"].as_str().unwrap_or("").to_owned();
            let from = s.session(&parent).cloned().unwrap_or_default();
            s.sessions.push(SessionInfo {
                id: id.clone(),
                parent: Some(parent),
                project: from.project,
                directory: from.directory,
                title: data["title"].as_str().unwrap_or("").into(),
                model: from.model,
                agent: "general".into(),
                created: *s.now_ms,
                updated: *s.now_ms,
                ..Default::default()
            });
            s.transcripts.insert(id.clone(), Transcript { session: id, messages: Vec::new() });
        }
        "demo.pick" => {
            let key = KeyEvent { key: Key::Text(data["key"].as_str().unwrap_or("1").into()), mods: Mods::default() };
            s.question_key(&key, tx);
        }
        _ => {}
    }
}

pub fn key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    use crate::keymap::Bind;
    if s.fixture_run.demo.run == 0 {
        return false;
    }
    if Bind::DemoReplay.matches_tx(ev, tx) {
        start(s);
        tx.settle();
        return true;
    }
    if Bind::DemoPause.matches_tx(ev, tx) {
        toggle_pause(s);
        return true;
    }
    false
}

fn toggle_pause(s: &mut App) {
    match s.fixture_run.demo.paused.take() {
        None => {
            let now = *s.clock;
            let held = s.fixture_run.playback.drain(..).map(|(t, ty, d)| ((t - now).max(0.0), ty, d)).collect();
            s.fixture_run.demo.paused = Some((*s.now_ms, held));
        }
        Some((_, held)) => {
            let now = *s.clock;
            for (t, ty, d) in held {
                s.fixture_run.playback.push_back((now + t, ty, d));
            }
            s.wake_at_playback();
        }
    }
}

pub fn poll(s: &mut App) {
    if let Some((at, _)) = s.fixture_run.demo.paused {
        *s.fixture_run.base_ms = at - (*s.clock * 1000.0) as i64;
        *s.now_ms = at;
    }
}

rune_register::register!(crate::stories::scenes::SCENE_LIST: crate::stories::scenes::Scene = [("demo", start)]);
