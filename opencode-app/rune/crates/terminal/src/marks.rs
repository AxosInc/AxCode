
use std::collections::{HashMap, VecDeque};

use rune::time::Instant;

const KEPT: usize = 2_000;
const BODY_MAX: usize = 64;
const PREFIX: &[u8] = b"\x1b]133;";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandMark {
    pub exit: Option<i32>,
    pub ms: u32,
}

#[derive(Default)]
pub(crate) struct Marks {
    scan: Scan,
    prompt: Option<u128>,
    started: Option<Instant>,
    by_row: HashMap<u128, (CommandMark, Option<u64>)>,
    order: VecDeque<u128>,
}

impl Marks {
    pub(crate) fn next(&mut self, bytes: &[u8]) -> Option<(usize, Vec<u8>)> {
        self.scan.next(bytes)
    }

    pub(crate) fn step(&mut self, body: &[u8], prompt_row: Option<u128>) {
        match body.first() {
            Some(b'A') => (self.prompt, self.started) = (prompt_row, None),
            Some(b'C') => self.started = Some(Instant::now()),
            Some(b'D') => {
                let (Some(row), Some(at)) = (self.prompt.take(), self.started.take()) else { return };
                let exit = std::str::from_utf8(body).ok().and_then(|b| b.split(';').nth(1)).and_then(|c| c.trim().parse().ok());
                let ms = at.elapsed().as_millis().min(u128::from(u32::MAX)) as u32;
                if self.by_row.insert(row, (CommandMark { exit, ms }, None)).is_none() {
                    self.order.push_back(row);
                }
                while self.order.len() > KEPT {
                    if let Some(old) = self.order.pop_front() {
                        self.by_row.remove(&old);
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn on_row(&mut self, id: u128, hash: u64) -> Option<CommandMark> {
        let (mark, seen) = self.by_row.get_mut(&id)?;
        match seen {
            Some(h) if *h != hash => None,
            Some(_) => Some(*mark),
            None => {
                *seen = Some(hash);
                Some(*mark)
            }
        }
    }
}

#[derive(Default)]
struct Scan {
    matched: usize,
    body: Option<Vec<u8>>,
    esc: bool,
}

impl Scan {
    fn next(&mut self, bytes: &[u8]) -> Option<(usize, Vec<u8>)> {
        let mut i = 0;
        while i < bytes.len() {
            if self.body.is_none() && self.matched == 0 {
                i += memchr::memchr(0x1b, &bytes[i..])?;
            }
            let b = bytes[i];
            i += 1;
            if let Some(body) = &mut self.body {
                if b == 0x07 || (self.esc && b == b'\\') {
                    self.esc = false;
                    return self.body.take().map(|body| (i, body));
                }
                if self.esc {
                    (self.body, self.esc, self.matched) = (None, false, usize::from(b == 0x1b));
                    continue;
                }
                if b == 0x1b {
                    self.esc = true;
                } else if body.len() < BODY_MAX {
                    body.push(b);
                }
                continue;
            }
            if b == PREFIX[self.matched] {
                self.matched += 1;
                if self.matched == PREFIX.len() {
                    (self.matched, self.body) = (0, Some(Vec::new()));
                }
            } else {
                self.matched = usize::from(b == 0x1b);
            }
        }
        None
    }
}