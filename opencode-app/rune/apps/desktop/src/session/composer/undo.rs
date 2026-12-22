
use opencode_kit::servers::ServerKey;
use rune::Tx;

use crate::App;

pub const SECS: f64 = 8.0;

#[derive(Clone, Debug)]
pub enum Undoable {
    DraftTab { draft: String },
    Window { id: String },
    Archived { server: ServerKey, session: String },
    Server { server: crate::servers::Server, index: usize },
    Deleted { server: ServerKey, session: String, hidden: Vec<opencode_kit::model::SessionInfo> },
    Unqueued { session: String, removed: opencode_feature_inbox::queue::Removed },
    Comment(crate::line_comments::Discarded),
    Sections(Box<crate::tabs::sections::Doc>),
    DeletedMany(Vec<(ServerKey, String, Vec<opencode_kit::model::SessionInfo>)>),
}

impl Undoable {
    fn deferred(&self) -> bool {
        matches!(self, Undoable::Deleted { .. } | Undoable::DeletedMany(_))
    }
}

#[derive(Debug)]
struct Offer {
    toast: u64,
    what: Undoable,
}

#[derive(Default)]
pub struct Undos {
    offers: Vec<Offer>,
}

pub enum Event {
    Offered { toast: u64, what: Undoable },
    ToastClosed(u64),
    UndoPressed(u64),
}

pub enum Effect {
    Run(Undoable),
    Commit(Undoable),
}

const MAX: usize = 8;

impl Undos {
    pub fn step(&mut self, event: Event) -> Option<Effect> {
        match event {
            Event::Offered { toast, what } => {
                self.offers.retain(|o| o.toast != toast);
                self.offers.push(Offer { toast, what });
                let over = self.offers.len().saturating_sub(MAX);
                let mut dropped = 0;
                self.offers.retain(|o| {
                    let drop = dropped < over && !o.what.deferred();
                    dropped += usize::from(drop);
                    !drop
                });
                None
            }
            Event::ToastClosed(toast) => {
                let at = self.offers.iter().position(|o| o.toast == toast)?;
                let offer = self.offers.remove(at);
                offer.what.deferred().then_some(Effect::Commit(offer.what))
            }
            Event::UndoPressed(toast) => {
                let at = self.offers.iter().position(|o| o.toast == toast)?;
                Some(Effect::Run(self.offers.remove(at).what))
            }
        }
    }

    pub fn offers(&self, toast: u64) -> bool {
        self.offers.iter().any(|o| o.toast == toast)
    }
}

pub fn offer(s: &mut App, title: &str, what: Undoable) {
    if !s.live() {
        return commit(s, what, &mut Tx::default());
    }
    let toast = crate::status_toast::undoable(s, title);
    let _ = s.composer_ext.undos.step(Event::Offered { toast, what });
}

pub fn withdraw_archived(s: &mut App, server: &ServerKey, session: &str) {
    let held = |o: &&Offer| matches!(&o.what, Undoable::Archived { server: on, session: id } if on == server && id == session);
    let toasts: Vec<u64> = s.composer_ext.undos.offers.iter().filter(held).map(|o| o.toast).collect();
    for toast in toasts {
        let _ = s.composer_ext.undos.step(Event::ToastClosed(toast));
        crate::status_toast::dismiss_id(s, toast);
    }
}

pub fn pressed(s: &mut App, toast: u64, tx: &mut Tx) {
    let Some(Effect::Run(what)) = s.composer_ext.undos.step(Event::UndoPressed(toast)) else { return };
    run(s, what, tx);
}

pub fn toast_closed(s: &mut App, toast: u64) {
    if let Some(Effect::Commit(what)) = s.composer_ext.undos.step(Event::ToastClosed(toast)) {
        commit(s, what, &mut Tx::default());
    }
}

pub fn commit_all(s: &mut App) {
    let toasts: Vec<u64> = s.composer_ext.undos.offers.iter().filter(|o| o.what.deferred()).map(|o| o.toast).collect();
    for toast in toasts {
        toast_closed(s, toast);
    }
}

fn commit(s: &mut App, what: Undoable, tx: &mut Tx) {
    match what {
        Undoable::Deleted { server, session, hidden } => s.send_delete(server, session, hidden, tx),
        Undoable::DeletedMany(all) => {
            for (server, session, hidden) in all {
                s.send_delete(server, session, hidden, tx);
            }
        }
        _ => {}
    }
}

fn run(s: &mut App, what: Undoable, tx: &mut Tx) {
    match what {
        Undoable::DraftTab { draft } => s.reopen_closed(Some(&draft), false, tx),
        Undoable::Window { id } => crate::windows::reopen(s, &id),
        Undoable::Archived { server, session } => {
            crate::servers::runtime::with_server(s, &server, |s| s.unarchive_session(&session));
            s.reopen_closed(Some(&session), false, tx);
        }
        Undoable::Server { server, index } => crate::servers::put_back(server, index),
        Undoable::Deleted { server, hidden, .. } => s.undelete(&server, hidden),
        Undoable::Unqueued { session, removed } => s.unwithdraw(&session, removed),
        Undoable::Comment(discarded) => s.restore_discarded_comment(discarded, tx),
        Undoable::Sections(doc) => crate::tabs::sections::put_back(s, *doc),
        Undoable::DeletedMany(all) => {
            for (server, _, hidden) in all {
                s.undelete(&server, hidden);
            }
        }
    }
}