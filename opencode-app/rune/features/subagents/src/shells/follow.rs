
use super::tail::{self, Page, Tail, TailEffect, TailEvent, Text};

const KEPT: usize = 32;

#[derive(Clone, Debug, PartialEq)]
enum Entry {
    Shown { generation: u64, directory: String, tail: Tail },
    Kept { text: Text, complete: bool },
    Missing { text: Text },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub id: String,
    pub generation: u64,
    pub directory: String,
    pub effect: TailEffect,
}

#[derive(Default)]
pub struct Followers {
    entries: Vec<(String, Entry)>,
    issued: u64,
    version: u64,
}

impl Followers {
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn output(&self, id: &str) -> Option<&str> {
        self.entries.iter().find(|(k, _)| k == id).map(|(_, e)| match e {
            Entry::Shown { tail, .. } => tail.text().output.as_str(),
            Entry::Kept { text, .. } | Entry::Missing { text } => text.output.as_str(),
        })
    }

    pub fn shows_any(&self) -> bool {
        self.entries.iter().any(|(_, e)| matches!(e, Entry::Shown { .. }))
    }

    pub fn sync(&mut self, shown: &[(String, String, bool)]) -> Vec<Effect> {
        let mut out = Vec::new();
        for (id, entry) in &mut self.entries {
            if let Entry::Shown { tail, .. } = entry
                && !shown.iter().any(|(s, ..)| s == id)
            {
                *entry = match tail {
                    Tail::Missing { text } => Entry::Missing { text: std::mem::take(text) },
                    Tail::Complete { text } => Entry::Kept { text: std::mem::take(text), complete: true },
                    other => Entry::Kept { text: other.text().clone(), complete: false },
                };
            }
        }
        for (id, directory, running) in shown {
            let at = self.entries.iter().position(|(k, _)| k == id);
            let entry = at.map(|i| self.entries.remove(i).1);
            let (entry, effects) = match entry {
                Some(Entry::Shown { generation, directory, tail }) => {
                    let (tail, effects) = tail::step(tail, TailEvent::Running(*running));
                    (Entry::Shown { generation, directory, tail }, effects.into_iter().map(|e| (generation, e)).collect())
                }
                Some(Entry::Missing { text }) => (Entry::Missing { text }, Vec::new()),
                kept => {
                    self.issued += 1;
                    self.version += 1;
                    let (tail, effects) = match kept {
                        Some(Entry::Kept { text, complete }) => tail::resume(text, complete, *running),
                        _ => tail::start(*running),
                    };
                    (Entry::Shown { generation: self.issued, directory: directory.clone(), tail }, effects.into_iter().map(|e| (self.issued, e)).collect())
                }
            };
            out.extend(effects.into_iter().map(|(generation, effect)| Effect { id: id.clone(), generation, directory: directory.clone(), effect }));
            self.entries.push((id.clone(), entry));
        }
        while self.entries.iter().filter(|(_, e)| matches!(e, Entry::Kept { .. })).count() > KEPT {
            let Some(i) = self.entries.iter().position(|(_, e)| matches!(e, Entry::Kept { .. })) else { break };
            self.entries.remove(i);
        }
        out
    }

    pub fn landed(&mut self, id: &str, generation: u64, attempt: u64, page: Result<Page, bool>) -> Vec<Effect> {
        let event = match page {
            Ok(page) => TailEvent::Read { attempt, page },
            Err(true) => TailEvent::ReadMissing { attempt },
            Err(false) => TailEvent::ReadFailed { attempt },
        };
        self.tell(id, generation, event)
    }

    pub fn elapsed(&mut self, id: &str, generation: u64, attempt: u64) -> Vec<Effect> {
        self.tell(id, generation, TailEvent::WaitElapsed { attempt })
    }

    fn tell(&mut self, id: &str, generation: u64, event: TailEvent) -> Vec<Effect> {
        let Some((_, Entry::Shown { generation: g, directory, tail })) = self.entries.iter_mut().find(|(k, _)| k == id) else { return Vec::new() };
        if *g != generation {
            return Vec::new();
        }
        let before = tail.text().cursor;
        let (next, effects) = tail::step(std::mem::replace(tail, Tail::Complete { text: Text::default() }), event);
        if next.text().cursor != before {
            self.version += 1;
        }
        *tail = next;
        effects.into_iter().map(|effect| Effect { id: id.to_owned(), generation, directory: directory.clone(), effect }).collect()
    }
}