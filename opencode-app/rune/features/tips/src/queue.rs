
use std::cell::Cell;

use serde::{Deserialize, Serialize};

pub const TIP_INTERVAL_MS: i64 = 24 * 60 * 60 * 1000;
pub const FIRST_TIP_DELAY_MS: i64 = 60 * 60 * 1000;
pub const STARTUP_DELAY: f64 = 2.0 * 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tip {
    Browse,
    Hex,
}

pub const TIPS: [Tip; 2] = [Tip::Browse, Tip::Hex];

impl Tip {
    pub fn id(self) -> &'static str {
        match self {
            Tip::Browse => "browse",
            Tip::Hex => "hex",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Tip::Browse => opencode_i18n::t!("tips.browse.title"),
            Tip::Hex => opencode_i18n::t!("tips.hex.title"),
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Tip::Browse => opencode_i18n::t!("tips.browse.description"),
            Tip::Hex => opencode_i18n::t!("tips.hex.description"),
        }
    }

    pub fn install(self) -> &'static str {
        match self {
            Tip::Browse => opencode_i18n::t!("tips.browse.install"),
            Tip::Hex => opencode_i18n::t!("tips.hex.install"),
        }
    }

    pub fn url(self) -> &'static str {
        match self {
            Tip::Browse => "https://chromewebstore.google.com/detail/mfnicocicmmlkpjnaffgihfjhdgjkdjg?utm_source=opencode-desktop&utm_campaign=tip-browse",
            Tip::Hex => "https://anoma.ly/hex/?utm_source=opencode-desktop&utm_campaign=tip-hex",
        }
    }

    fn applies(self, installed: &Installed) -> bool {
        match self {
            Tip::Browse => !installed.browse,
            Tip::Hex => !installed.touch && installed.hex == Some(false),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct History {
    pub current: String,
    pub shown_at: i64,
    pub dismissed: Vec<String>,
    pub dismissed_at: i64,
    pub first_seen: i64,
}

impl History {
    fn last(&self) -> i64 {
        self.shown_at.max(self.dismissed_at)
    }

    fn handled(&self, tip: Tip, now: i64) -> History {
        let mut dismissed = self.dismissed.clone();
        if !dismissed.iter().any(|d| d == tip.id()) {
            dismissed.push(tip.id().to_owned());
        }
        History { current: String::new(), dismissed, dismissed_at: now, ..self.clone() }
    }
}

pub fn select(history: &History, now: i64, installed: &Installed) -> Option<Tip> {
    let eligible = |tip: &Tip| !history.dismissed.iter().any(|d| d == tip.id()) && tip.applies(installed);
    if let Some(current) = TIPS.iter().find(|t| t.id() == history.current && eligible(t)) {
        return Some(*current);
    }
    let last = history.last();
    if last != 0 && now < last + TIP_INTERVAL_MS {
        return None;
    }
    let first_seen = if history.first_seen == 0 { now } else { history.first_seen };
    if last == 0 && now < first_seen + FIRST_TIP_DELAY_MS {
        return None;
    }
    TIPS.iter().copied().find(|t| eligible(t))
}

thread_local! {
    static HELD: Cell<bool> = const { Cell::new(false) };
}

#[derive(Debug)]
pub struct Claim(());

impl Claim {
    pub fn take() -> Option<Claim> {
        (!HELD.replace(true)).then_some(Claim(()))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        HELD.set(false);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Sync {
    #[default]
    Offline,
    Asked,
}

#[derive(Debug, Default)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    Showing { tip: Tip, toast: u64, _claim: Claim },
}

#[derive(Debug, Default)]
pub enum State {
    #[default]
    Unstarted,
    Starting { until: f64 },
    Awake { sync: Sync, phase: Phase },
}

pub struct Poll {
    pub clock: f64,
    pub now: i64,
    pub history: History,
    pub browse_installed: Option<bool>,
    pub hex_installed: Option<bool>,
    pub touch: bool,
    pub online: bool,
    pub open: bool,
    pub acted: bool,
}

pub struct Installed {
    pub browse: bool,
    pub hex: Option<bool>,
    pub touch: bool,
}

pub enum Event {
    Polled(Poll),
    Opened { tip: Tip, toast: u64, claim: Claim },
    Handled { toast: u64, history: History, now: i64 },
    Forced(Tip),
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    SyncMcp,
    CheckHex,
    Show { tip: Tip, history: Option<History> },
    Hide(u64),
    Write(History),
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    match event {
        Event::Polled(poll) => polled(state, poll),
        Event::Opened { tip, toast, claim } => {
            let sync = match state {
                State::Awake { sync, .. } => *sync,
                _ => Sync::Offline,
            };
            *state = State::Awake { sync, phase: Phase::Showing { tip, toast, _claim: claim } };
            vec![]
        }
        Event::Handled { toast, history, now } => {
            let State::Awake { phase, .. } = state else { return vec![] };
            let Phase::Showing { tip, toast: shown, .. } = phase else { return vec![] };
            if *shown != toast {
                return vec![];
            }
            let effects = vec![Effect::Write(history.handled(*tip, now))];
            *phase = Phase::Idle;
            effects
        }
        Event::Forced(tip) => vec![Effect::Show { tip, history: None }],
    }
}

fn polled(state: &mut State, poll: Poll) -> Vec<Effect> {
    match state {
        State::Unstarted => {
            *state = State::Starting { until: poll.clock + STARTUP_DELAY };
            vec![]
        }
        State::Starting { until } if poll.clock + 1e-3 < *until || !poll.acted => vec![],
        State::Starting { .. } => {
            let check_hex = !poll.touch && poll.hex_installed.is_none();
            *state = State::Awake { sync: Sync::Offline, phase: Phase::Checking };
            let mut effects = polled(state, poll);
            if check_hex {
                effects.push(Effect::CheckHex);
            }
            effects
        }
        State::Awake { sync, phase } => {
            let mut effects = Vec::new();
            if !poll.online {
                *sync = Sync::Offline;
            }
            if poll.acted && matches!(phase, Phase::Idle) {
                *phase = Phase::Checking;
            }
            if matches!(phase, Phase::Idle) {
                return effects;
            }
            if *sync == Sync::Offline && poll.online {
                *sync = Sync::Asked;
                effects.push(Effect::SyncMcp);
            }
            let Some(browse) = poll.browse_installed else { return effects };
            let selected = select(&poll.history, poll.now, &Installed { browse, hex: poll.hex_installed, touch: poll.touch });
            if let Phase::Showing { tip, toast, .. } = phase {
                if selected == Some(*tip) {
                    return effects;
                }
                effects.push(Effect::Hide(*toast));
                *phase = Phase::Idle;
                return effects;
            }
            if browse && !poll.touch && poll.hex_installed.is_none() {
                return effects;
            }
            *phase = Phase::Idle;
            let Some(tip) = selected.filter(|_| poll.open) else { return effects };
            let history = (poll.history.current != tip.id()).then(|| History { current: tip.id().to_owned(), shown_at: poll.now, ..poll.history });
            effects.push(Effect::Show { tip, history });
            effects
        }
    }
}