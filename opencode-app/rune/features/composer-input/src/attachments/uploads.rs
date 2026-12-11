
use rune::machine::{Attempt, Effects, Seq};

pub const STALL: f64 = 60.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Upload {
    pub id: String,
    pub attempt: Attempt,
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub loaded: u64,
    pub transfer: Transfer,
}

impl Upload {
    pub fn percent(&self) -> u32 {
        if self.size == 0 { 100 } else { ((self.loaded as f64 / self.size as f64) * 100.0).floor() as u32 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Transfer {
    Queued,
    Sending { stall: f64 },
    Sent,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Uploads {
    #[default]
    Idle,
    Uploading(Vec<Upload>),
}

pub enum Event<'a> {
    Started { id: &'a str, name: &'a str, mime: &'a str, size: u64 },
    Progress { attempt: Attempt, loaded: u64, now: f64 },
    Succeeded { attempt: Attempt },
    Failed { attempt: Attempt },
    Tick { now: f64 },
    Cancelled { id: &'a str },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    Failed,
    TimedOut,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Run(Attempt),
    WakeAt(f64),
    Abort(Attempt),
    Resolve(Attempt),
    Reject(Attempt, Reject),
}

impl Uploads {
    pub fn list(&self) -> &[Upload] {
        match self {
            Uploads::Idle => &[],
            Uploads::Uploading(list) => list,
        }
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, Uploads::Idle)
    }

    pub fn next_stall(&self) -> Option<f64> {
        self.list().iter().filter_map(|u| if let Transfer::Sending { stall } = u.transfer { Some(stall) } else { None }).min_by(f64::total_cmp)
    }
}

pub fn step(seq: &mut Seq, state: &mut Uploads, event: Event<'_>) -> Effects<Effect> {
    let mut list = match std::mem::take(state) {
        Uploads::Idle => Vec::new(),
        Uploads::Uploading(list) => list,
    };
    let effects = match event {
        Event::Started { id, name, mime, size } if !list.iter().any(|u| u.id == id) => {
            let attempt = seq.next();
            list.push(Upload { id: id.to_owned(), attempt, name: name.to_owned(), mime: mime.to_owned(), size, loaded: 0, transfer: Transfer::Queued });
            Effects::one(Effect::Run(attempt))
        }
        Event::Started { .. } => Effects::none(),
        Event::Progress { attempt, loaded, now } => progress(&mut list, attempt, loaded, now),
        Event::Succeeded { attempt } => finish(&mut list, |u| u.attempt == attempt, |a| vec![Effect::Resolve(a)]),
        Event::Failed { attempt } => finish(&mut list, |u| u.attempt == attempt, |a| vec![Effect::Reject(a, Reject::Failed)]),
        Event::Tick { now } => {
            let stalled = |u: &Upload| matches!(u.transfer, Transfer::Sending { stall } if now + 1e-9 >= stall);
            let mut effects = Effects::none();
            while list.iter().any(stalled) {
                effects.extend(finish(&mut list, stalled, |a| vec![Effect::Abort(a), Effect::Reject(a, Reject::TimedOut)]));
            }
            effects
        }
        Event::Cancelled { id } => finish(&mut list, |u| u.id == id, |a| vec![Effect::Abort(a), Effect::Resolve(a)]),
    };
    *state = if list.is_empty() { Uploads::Idle } else { Uploads::Uploading(list) };
    effects
}

fn progress(list: &mut [Upload], attempt: Attempt, loaded: u64, now: f64) -> Effects<Effect> {
    let Some(entry) = list.iter_mut().find(|u| u.attempt == attempt) else { return Effects::none() };
    let loaded = loaded.max(entry.loaded).min(entry.size);
    let sending = loaded != entry.size;
    let was_sending = matches!(entry.transfer, Transfer::Sending { .. });
    if loaded == entry.loaded && sending == was_sending && (sending || entry.transfer == Transfer::Sent) {
        return Effects::none();
    }
    entry.loaded = loaded;
    if sending {
        let stall = now + STALL;
        entry.transfer = Transfer::Sending { stall };
        return Effects::one(Effect::WakeAt(stall));
    }
    entry.transfer = Transfer::Sent;
    Effects::none()
}

fn finish(list: &mut Vec<Upload>, which: impl Fn(&Upload) -> bool, effects: impl FnOnce(Attempt) -> Vec<Effect>) -> Effects<Effect> {
    let Some(i) = list.iter().position(which) else { return Effects::none() };
    let mut out = Effects::none();
    out.extend(effects(list.remove(i).attempt));
    out
}