
use rune::{AppHandle, Tx, WindowHandle};
use rune_kit::shell::{TabTearMove, TabTearOut};

use super::open::{Seed, open};
use super::store::{self, Frame};
use super::{OPEN, Window};
use crate::App;
use crate::tabs::Tab;

#[derive(Default)]
pub enum Tear {
    #[default]
    Idle,
    Out(Out),
}

pub struct Out {
    tab: Tab,
    id: String,
    handle: WindowHandle,
    offset: (i32, i32),
    over: Option<Over>,
    lone: bool,
}

struct Over {
    id: String,
    app: AppHandle<App>,
    at: [f32; 2],
}

struct Target {
    id: String,
    handle: WindowHandle,
    app: AppHandle<App>,
    at: Option<[f32; 2]>,
}

impl App {
    pub(crate) fn tear_move(&mut self, m: TabTearMove, tx: &mut Tx) {
        let Some(point) = m.screen_point else { return };
        match (matches!(self.window.tear, Tear::Out(_)), m.torn) {
            (false, true) => self.tear_open(&m, point),
            (true, true) => self.tear_follow(point),
            (true, false) => self.tear_back(),
            (false, false) => {}
        }
        tx.live_only();
    }

    fn tear_follow(&mut self, point: (i32, i32)) {
        let me = self.window.id.clone();
        let Tear::Out(out) = &mut self.window.tear else { return };
        out.handle.set_position((point.0 - out.offset.0, point.1 - out.offset.1));
        let target = target(point, &[&me, &out.id]).and_then(|t| Some((t.at?, t)));
        if target.is_some() != out.over.is_some() {
            if target.is_some() { out.handle.hide() } else { out.handle.show() }
        }
        if out.over.as_ref().is_some_and(|o| target.as_ref().is_none_or(|(_, t)| t.id != o.id)) {
            close_gap(out.over.take());
        }
        let Some((at, t)) = target else { return };
        if out.over.as_ref().is_some_and(|o| (o.at[0] - at[0]).abs() < 1.0 && (o.at[1] - at[1]).abs() < 1.0) {
            return;
        }
        t.app.update_if(move |a, tx| a.tab_incoming(Some(at), tx));
        out.over = Some(Over { id: t.id, app: t.app, at });
    }

    pub(crate) fn tear_release(&mut self, t: TabTearOut, tx: &mut Tx) {
        let Some(point) = t.screen_point else { return self.tear_back() };
        let out = match std::mem::take(&mut self.window.tear) {
            Tear::Out(out) => out,
            Tear::Idle => {
                let Some(tab) = self.tab(&t.id).cloned() else { return };
                if let Some(target) = target(point, &[&self.window.id]) {
                    return self.move_tab_to(tab, target, tx);
                }
                if self.tabs.len() < 2 {
                    return;
                }
                let Some((frame, _)) = self.torn_frame(point, [0.0, 0.0]) else { return };
                let seed = Seed::from(self, vec![tab.clone()], tab.route());
                if open(self, seeded(seed), Some(frame), false).is_some() {
                    self.tab_moved_out(&tab.uid(), tx);
                }
                return;
            }
        };
        match target(point, &[&self.window.id, &out.id]) {
            Some(target) => {
                out.handle.close();
                if out.over.as_ref().is_some_and(|o| o.id != target.id) {
                    close_gap(out.over);
                }
                self.move_tab_to(out.tab, target, tx);
            }
            None if out.lone => {
                close_gap(out.over);
                if let (Some(p), Some(me)) = (out.handle.placement(), super::handle(&self.window.id)) {
                    me.set_position(p.position);
                    me.focus();
                }
                out.handle.close();
            }
            None => {
                close_gap(out.over);
                super::life(&out.id, super::life::LifeEvent::Kept);
                out.handle.show();
                out.handle.focus();
                self.tab_moved_out(&out.tab.uid(), tx);
            }
        }
    }

    pub(crate) fn poll_tear(&mut self) {
        if matches!(self.window.tear, Tear::Out(_)) && !self.gestures.tab_drag.torn_out() && !crate::tabs::groups::torn_out(self) {
            self.tear_back();
        }
    }

    pub(crate) fn tear_back(&mut self) {
        if let Tear::Out(out) = std::mem::take(&mut self.window.tear) {
            out.handle.close();
            close_gap(out.over);
        }
    }

    fn tear_open(&mut self, m: &TabTearMove, point: (i32, i32)) {
        if !self.can_tear() {
            return;
        }
        let lone = self.tabs.len() == 1;
        let Some(tab) = self.tab(&m.id).cloned() else { return };
        let Some((frame, offset)) = self.torn_frame(point, m.grab) else { return };
        let seed = Seed::from(self, vec![tab.clone()], tab.route());
        let mut w = seeded(seed);
        w.life = super::life::Life::Torn;
        let id = w.id.clone();
        let Some(handle) = open(self, w, Some(frame), true) else { return };
        self.gestures.tab_drag.hand_off();
        self.window.tear = Tear::Out(Out { tab, id, handle, offset, over: None, lone });
    }

    fn torn_frame(&self, point: (i32, i32), grab: [f32; 2]) -> Option<(Frame, (i32, i32))> {
        let p = super::handle(&self.window.id)?.placement()?;
        let strip = self.window.strip.unwrap_or([0.0; 4]);
        let scale = p.scale as f32;
        let inset = (p.content_position.0 - p.position.0, p.content_position.1 - p.position.1);
        let x = ((strip[0] + grab[0] * *self.zoom) * scale).round() as i32 + inset.0;
        let y = ((strip[1] + grab[1] * *self.zoom) * scale).round() as i32 + inset.1;
        let frame = Frame { x: Some(point.0 - x), y: Some(point.1 - y), width: p.content_size.0, height: p.content_size.1, ..Frame::default() };
        Some((frame, (x, y)))
    }

    pub(crate) fn can_tear(&self) -> bool {
        self.persists() && (self.tabs.len() > 1 || (self.tabs.len() == 1 && self.other_windows()))
    }

    fn move_tab_to(&mut self, tab: Tab, target: Target, tx: &mut Tx) {
        let draft = (self.draft_text(&tab.id), self.draft_parked(&tab.id));
        let id = tab.uid();
        let at = target.at;
        target.app.update(move |a, tx| a.receive_tab(tab, draft, at, tx));
        target.handle.focus();
        self.tab_left(&id, tx);
    }

    pub(crate) fn tab_left(&mut self, id: &str, tx: &mut Tx) {
        self.tab_moved_out(id, tx);
        if self.tabs.is_empty() {
            tx.close_window();
        }
    }

    pub(crate) fn tab_incoming(&mut self, at: Option<[f32; 2]>, tx: &mut Tx) -> bool {
        let open = self.gestures.tab_drag.incoming_slot().is_some();
        self.gestures.tab_drag.set_incoming(at.map(|a| a.map(|v| v / *self.zoom)));
        if !open && at.is_none() {
            tx.live_only();
            return false;
        }
        true
    }

    pub(crate) fn receive_tab(&mut self, tab: Tab, draft: (Option<String>, Option<crate::restore::Parked>), at: Option<[f32; 2]>, tx: &mut Tx) {
        let (text, parked) = draft;
        if let Some(text) = text {
            self.kernel.slots.get_mut(&crate::restore::RESTORE).drafts.insert(tab.id.clone(), text);
        }
        if let Some(parked) = parked {
            self.kernel.slots.get_mut(&crate::restore::RESTORE).parked.insert(tab.id.clone(), parked);
        }
        let slot = self.gestures.tab_drag.incoming_slot();
        self.gestures.tab_drag.set_incoming(None);
        if !self.tabs.iter().any(|t| t.uid() == tab.uid()) {
            let index = slot.or_else(|| at.map(|at| self.drop_index(at))).unwrap_or(self.tabs.len()).min(self.tabs.len());
            self.tabs.insert(index, tab.clone());
        }
        self.select_tab(&tab.uid(), tx);
        self.save_tabs();
    }

    fn drop_index(&self, at: [f32; 2]) -> usize {
        let n = self.tabs.len();
        let Some(r) = self.window.strip.filter(|_| n > 0) else { return n };
        let vertical = self.tab_layout().has_sidebar();
        let (from, span, most) = if vertical { (r[1], r[3], 31.0) } else { (r[0], r[2], 230.0) };
        let pitch = (span / n as f32).min(most * *self.zoom).max(1.0);
        let along = if vertical { at[1] } else { at[0] };
        (((along - from) / pitch).round().max(0.0) as usize).min(n)
    }

    fn tab_moved_out(&mut self, key: &str, tx: &mut Tx) {
        let Some(i) = self.tab_at(key) else { return };
        let shown = self.current_tab() == Some(self.tabs[i].uid());
        let id = self.tabs[i].id.clone();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let moved_sids: Vec<String> = self
                .workspace_panes
                .browser
                .session_tabs
                .keys()
                .filter(|sid| {
                    sid.as_str() == id.as_str()
                        || (crate::launch::saved::page_tab::root_of(self, sid) == id.as_str()
                            && !self.tabs.iter().any(|t| !t.is_draft() && t.id == **sid))
                })
                .cloned()
                .collect();
            for sid in moved_sids {
                self.close_browser_tabs_for_session(&sid);
            }
        }
        let id = self.tabs.remove(i).id;
        let r = self.kernel.slots.get_mut(&crate::restore::RESTORE);
        r.drafts.remove(&id);
        r.parked.remove(&id);
        self.kernel.slots.get_mut(&crate::add_menu::ADD_MENU).park(id, session_view::composer::mode::Mode::Normal);
        if shown {
            self.drop_shown_draft();
            match self.tabs.get(i).or_else(|| self.tabs.get(i.wrapping_sub(1))).map(Tab::uid) {
                Some(next) => self.select_tab(&next, tx),
                None => self.go_home(tx),
            }
        }
        self.save_tabs();
    }
}

fn close_gap(over: Option<Over>) {
    if let Some(o) = over {
        o.app.update_if(|a, tx| a.tab_incoming(None, tx));
    }
}

fn seeded(seed: Seed) -> Window {
    let mut w = Window::new(store::new_id(), false);
    w.seed = Some(seed);
    w
}

type OpenWindow = (String, WindowHandle, AppHandle<App>, Option<[f32; 4]>, u64);

fn target(point: (i32, i32), skip: &[&str]) -> Option<Target> {
    let mut open: Vec<OpenWindow> = OPEN.with(|o| {
        o.borrow().iter().filter(|w| w.life.saved() && !skip.contains(&w.id.as_str())).map(|w| (w.id.clone(), w.handle.clone(), w.app.clone(), w.strip, w.focused)).collect()
    });
    open.sort_by_key(|w| std::cmp::Reverse(w.4));
    open.into_iter().find_map(|(id, handle, app, strip, _)| {
        let p = handle.placement().filter(|p| !p.minimized)?;
        let s = p.scale as f32;
        let at = [(point.0 - p.content_position.0) as f32 / s, (point.1 - p.content_position.1) as f32 / s];
        let size = [p.content_size.0 as f32 / s, p.content_size.1 as f32 / s];
        let (on_strip, inside) = hit(at, strip, size);
        inside.then(|| Target { id, handle, app, at: on_strip.then_some(at) })
    })
}

pub(crate) fn hit(at: [f32; 2], strip: Option<[f32; 4]>, size: [f32; 2]) -> (bool, bool) {
    let slack = 12.0;
    let on_strip = strip.is_some_and(|r| at[0] >= r[0] - slack && at[0] <= r[0] + r[2] + slack && at[1] >= r[1] - slack && at[1] <= r[1] + r[3] + slack);
    let inside = on_strip || (at[0] >= 0.0 && at[1] >= 0.0 && at[0] <= size[0] && at[1] <= size[1]);
    (on_strip, inside)
}