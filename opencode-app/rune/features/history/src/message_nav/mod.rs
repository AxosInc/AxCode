
pub mod jump;

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use opencode_kit::model::{Message, Transcript};
use rune::{KeyEvent, LiveRegion, ScrollPos, Tx};
use session_view::timeline::{Projection, RowContent, turn_of, turn_words};

pub use jump::{JUMP_OVERLAY_ID, JumpState};

const LINE: f32 = 100.0;

pub trait MessageNavHost: opencode_kernel::AppEnv + opencode_kernel::AppOverlays {
    fn message_nav(&self) -> &MessageNav;
    fn message_nav_mut(&mut self) -> &mut MessageNav;
    fn jump(&self) -> &JumpState;
    fn jump_mut(&mut self) -> &mut JumpState;

    fn displayed_session_id(&self) -> Option<&str> {
        self.active_session_id()
    }
    fn is_session_open(&self, session: &str) -> bool {
        self.active_session_id() == Some(session)
    }

    fn transcript(&self, session: &str) -> Option<&Transcript>;
    fn timeline_rows(&self, session: &str) -> Option<Rc<Projection>>;
    fn session_revert(&self, _session: &str) -> Option<&str> {
        None
    }

    fn timeline_at_end(&self, _session: &str) -> bool {
        false
    }
    fn more_above(&self, _session: &str) -> bool {
        false
    }
    fn all_pages_loaded(&self, _session: &str) -> bool {
        true
    }
    fn read_toward_place(&mut self, _session: &str, _tx: &mut Tx) {}

    fn spawn_history_load(&mut self, _request: jump::HistoryRequest) -> bool {
        false
    }

    fn announce(&mut self, _words: String, _region: LiveRegion) {}

    fn is_narrow(&self) -> bool {
        false
    }

    fn before_jump_open(&mut self) -> bool {
        false
    }
    fn restore_composer_focus(&mut self, _focused: bool) {}
    fn handle_shortcut(&mut self, _ev: &KeyEvent, _tx: &mut Tx) -> bool {
        false
    }
}

#[derive(Default)]
pub struct MessageNav {
    pub view: Option<[f32; 4]>,
    pub page: Option<[f32; 4]>,
    pub cursor: Cursor,
    offset: Rc<Cell<f32>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Cursor {
    #[default]
    None,
    Selected { session: String, prompt: String, row: String, seek: Seek },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seek {
    Revealing,
    Placing,
    Fresh { offset: f32 },
    Stale,
}

#[derive(Clone, Debug)]
pub enum Event<'a> {
    Jumped { session: &'a str, prompt: &'a str, row: &'a str },
    Frame { offset: f32 },
    Cleared,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Place(String),
}

pub fn step(cursor: &mut Cursor, event: Event<'_>) -> rune::machine::Effects<Effect> {
    use rune::machine::Effects;
    match event {
        Event::Jumped { session, prompt, row } => {
            *cursor = Cursor::Selected {
                session: session.to_owned(),
                prompt: prompt.to_owned(),
                row: row.to_owned(),
                seek: Seek::Revealing,
            };
            Effects::none()
        }
        Event::Cleared => {
            *cursor = Cursor::None;
            Effects::none()
        }
        Event::Frame { offset } => {
            let Cursor::Selected { row, seek, .. } = cursor else { return Effects::none() };
            match *seek {
                Seek::Revealing => {
                    *seek = Seek::Placing;
                    Effects::one(Effect::Place(row.clone()))
                }
                Seek::Placing => {
                    *seek = Seek::Fresh { offset };
                    Effects::none()
                }
                Seek::Fresh { offset: at } if (offset - at).abs() > 0.5 => {
                    *seek = Seek::Stale;
                    Effects::none()
                }
                Seek::Fresh { .. } | Seek::Stale => Effects::none(),
            }
        }
    }
}

impl MessageNav {
    fn fresh(&self, session: &str) -> Option<String> {
        match &self.cursor {
            Cursor::Selected {
                session: s,
                prompt,
                seek: Seek::Revealing | Seek::Placing | Seek::Fresh { .. },
                ..
            } if s == session => Some(prompt.clone()),
            _ => None,
        }
    }

    pub fn watch(&self) -> impl Fn(ScrollPos) + 'static {
        let offset = self.offset.clone();
        move |at| offset.set(at.offset[1])
    }
}

pub fn navigate<H: MessageNavHost + 'static>(host: &mut H, offset: i32, tx: &mut Tx) {
    if let Some((sid, x, y)) = prepare_navigate(host, offset, tx) {
        tx.element_at_in(format!("scroll-{sid}"), x, y, move |s: &mut H, picked, tx| {
            let path = picked.as_ref().map(|p| p.path());
            navigate_picked(s, &sid, path, offset, tx);
        });
    }
}

pub fn prepare_navigate(host: &mut dyn MessageNavHost, offset: i32, tx: &mut Tx) -> Option<(String, f32, f32)> {
    let sid = host.displayed_session_id()?.to_owned();
    if let Some(current) = host.message_nav().fresh(&sid) {
        jump_by(host, &sid, Some(current), offset, tx);
        return None;
    }
    let Some([x, y, w, _]) = host.message_nav().view else {
        jump_by(host, &sid, None, offset, tx);
        return None;
    };
    Some((sid, x + w / 2.0, y + LINE))
}

pub fn navigate_picked(host: &mut dyn MessageNavHost, sid: &str, picked_path: Option<&str>, offset: i32, tx: &mut Tx) {
    let current = picked_path.and_then(|path| {
        let (_, turns) = prompts(host, sid);
        path.split('/').find_map(|key| turns.get(key).cloned())
    });
    jump_by(host, sid, current, offset, tx);
}

pub fn jump_to(host: &mut dyn MessageNavHost, sid: &str, prompt: &str, tx: &mut Tx) -> bool {
    if !prompts(host, sid).0.iter().any(|(id, _)| id == prompt) {
        return false;
    }
    jump_by(host, sid, Some(prompt.to_owned()), 0, tx);
    true
}

pub fn prompt_ids(host: &dyn MessageNavHost, sid: &str) -> Vec<String> {
    prompts(host, sid).0.into_iter().map(|(id, _)| id).collect()
}

fn jump_by(host: &mut dyn MessageNavHost, sid: &str, current: Option<String>, offset: i32, tx: &mut Tx) {
    let (list, _) = prompts(host, sid);
    if list.is_empty() {
        return;
    }
    let end = list.len() as i32;
    let base = current.and_then(|c| list.iter().position(|(id, _)| *id == c)).map_or(end, |i| i as i32);
    let target = base + offset;
    if !(0..=end).contains(&target) {
        return;
    }
    tx.instant();
    let scroll = format!("scroll-{sid}");
    if target == end {
        drop(step(&mut host.message_nav_mut().cursor, Event::Cleared));
        tx.scroll_to_bottom_instant(scroll);
        return;
    }
    let (prompt, row) = list[target as usize].clone();
    tx.scroll_into_view_in(scroll, row.clone());
    let more = host.more_above(sid);
    let words = host.transcript(sid).and_then(|t| {
        t.messages.iter().enumerate().find_map(|(i, m)| match m {
            Message::User { id, text } if *id == prompt => Some(turn_words(turn_of(t, i), more, text)),
            _ => None,
        })
    });
    if let Some(words) = words {
        host.announce(words, LiveRegion::Polite);
    }
    drop(step(&mut host.message_nav_mut().cursor, Event::Jumped { session: sid, prompt: &prompt, row: &row }));
    tx.wake_after(Duration::ZERO);
}

fn prompts(host: &dyn MessageNavHost, sid: &str) -> (Vec<(String, String)>, HashMap<String, String>) {
    let Some(t) = host.transcript(sid) else { return Default::default() };
    let Some(rows) = host.timeline_rows(sid) else { return Default::default() };
    let mut list: Vec<(String, String)> = Vec::new();
    let mut turns = HashMap::new();
    let mut current: Option<String> = None;
    for r in rows.iter() {
        let prompt = match &r.content {
            RowContent::User { message, .. } => match t.messages.get(*message) {
                Some(Message::User { id, .. }) => Some(id.clone()),
                _ => None,
            },
            RowContent::UserImages { id, .. } if t.messages.iter().any(|m| matches!(m, Message::User { id: i, .. } if i == id)) => Some(id.clone()),
            RowContent::Pending { .. } => {
                current = None;
                None
            }
            _ => None,
        };
        if let Some(id) = prompt {
            if list.last().is_none_or(|(last, _)| *last != id) {
                list.push((id.clone(), r.key.clone()));
            }
            current = Some(id);
        }
        if let Some(id) = &current {
            turns.insert(r.key.clone(), id.clone());
        }
    }
    (list, turns)
}

pub fn poll(host: &mut dyn MessageNavHost, tx: &mut Tx) -> bool {
    let (session, settled, placing) = match &host.message_nav().cursor {
        Cursor::Selected { session, seek, .. } => (
            session.clone(),
            matches!(seek, Seek::Fresh { .. } | Seek::Stale),
            matches!(seek, Seek::Revealing | Seek::Placing),
        ),
        Cursor::None => return false,
    };
    if settled && (!host.is_session_open(&session) || host.timeline_at_end(&session)) {
        drop(step(&mut host.message_nav_mut().cursor, Event::Cleared));
        return false;
    }
    let offset = host.message_nav().offset.get();
    let inset = if host.is_narrow() { 0.0 } else { session_view::style::HEADER_H + 16.0 };
    let effects = step(&mut host.message_nav_mut().cursor, Event::Frame { offset });
    let mut changed = false;
    for effect in effects {
        let Effect::Place(row) = effect;
        if row.starts_with("u-") {
            tx.scroll_key_to(format!("{row}/bubble"), inset);
        } else {
            let top = if host.is_narrow() { 0.0 } else { session_view::style::HEADER_H + session_view::style::timeline_top() };
            tx.scroll_key_to(row, top + 16.0);
        }
        changed = true;
    }
    if placing {
        tx.wake_after(Duration::ZERO);
    }
    changed
}