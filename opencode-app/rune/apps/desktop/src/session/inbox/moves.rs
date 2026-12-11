
use opencode_kit::servers::ServerKey;
use rune::Tx;

use crate::App;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Was {
    Listed { tab: TabWas },
    Archived(i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabWas {
    Absent,
    Behind,
    Shown,
}

#[derive(Clone, Debug)]
struct Move {
    server: ServerKey,
    session: String,
    was: Was,
}

#[derive(Clone, Debug, Default)]
pub struct Moves(Vec<Move>);

pub enum Event<'a> {
    Sent { server: ServerKey, session: String, was: Was },
    Replied { server: &'a ServerKey, session: &'a str, archive: bool, ok: bool },
}

#[derive(Debug)]
pub enum Effect {
    PutBack { server: ServerKey, session: String, was: Was },
}

impl Moves {
    pub fn step(&mut self, event: Event<'_>) -> Option<Effect> {
        match event {
            Event::Sent { server, session, was } => {
                self.0.push(Move { server, session, was });
                None
            }
            Event::Replied { server, session, archive, ok } => {
                let at = self.0.iter().position(|m| m.server == *server && m.session == session && matches!(m.was, Was::Listed { .. }) == archive)?;
                let Move { server, session, was } = self.0.remove(at);
                if ok {
                    return None;
                }
                self.0.retain(|m| !(m.server == server && m.session == session));
                Some(Effect::PutBack { server, session, was })
            }
        }
    }
}

impl App {
    pub(crate) fn archive_move(&mut self, event: Event<'_>, tx: &mut Tx) {
        let Some(Effect::PutBack { server, session, was }) = self.sidebar_inbox.moves.step(event) else { return };
        crate::servers::runtime::with_server(self, &server, |s| match was {
            Was::Listed { tab } => {
                s.unarchive_session_locally(&session);
                crate::undo::withdraw_archived(s, &server, &session);
                match tab {
                    TabWas::Absent => {}
                    TabWas::Behind => s.put_back_closed(&session),
                    TabWas::Shown => s.reopen_closed(Some(&session), false, tx),
                }
            }
            Was::Archived(at) => {
                let Some(info) = s.sessions.iter_mut().find(|i| i.id == session) else { return };
                info.archived = Some(at);
                let info = info.clone();
                s.inbox_file(info);
            }
        });
    }

    pub(crate) fn archive_move_sent(&mut self, session: &str, was: Was, sent: bool, tx: &mut Tx) {
        let server = crate::servers::runtime::active(self).clone();
        self.archive_move(Event::Sent { server: server.clone(), session: session.to_owned(), was }, tx);
        if self.fixture_run.stage.is_some() || !sent {
            self.archive_move(Event::Replied { server: &server, session, archive: matches!(was, Was::Listed { .. }), ok: sent }, tx);
        }
    }

    pub(crate) fn archive_move_replied(&mut self, session: &str, archive: bool, ok: bool, tx: &mut Tx) {
        let server = crate::servers::runtime::active(self).clone();
        self.archive_move(Event::Replied { server: &server, session, archive, ok }, tx);
    }
}