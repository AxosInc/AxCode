
pub const LOADING_AFTER: f64 = 0.25;

#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    Rows { query: String },
    Nothing { query: String },
    Failed { query: String },
    Waiting { query: String, since: f64 },
    Loading { query: String },
}

#[derive(Clone, Copy, Debug)]
pub enum Event<'a> {
    Opened { now: f64 },
    Seen { query: &'a str, rows: bool, searching: bool, failed: bool, now: f64 },
    Tick { now: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    None,
    WakeAt(f64),
    Redraw,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Empty {
    Blank,
    Loading,
    NoResults,
    Failed,
}

impl Default for Shown {
    fn default() -> Self {
        Shown::Rows { query: String::new() }
    }
}

impl Shown {
    pub fn query(&self) -> &str {
        match self {
            Shown::Rows { query } | Shown::Nothing { query } | Shown::Failed { query } | Shown::Waiting { query, .. } | Shown::Loading { query } => query,
        }
    }

    pub fn step(&mut self, event: Event<'_>) -> Effect {
        match event {
            Event::Opened { now } => {
                *self = Shown::Waiting { query: String::new(), since: now };
                Effect::WakeAt(now + LOADING_AFTER)
            }
            Event::Seen { query, rows: true, .. } => {
                *self = Shown::Rows { query: query.to_owned() };
                Effect::None
            }
            Event::Seen { query, searching: false, failed, .. } => {
                let query = query.to_owned();
                *self = if failed { Shown::Failed { query } } else { Shown::Nothing { query } };
                Effect::None
            }
            Event::Seen { query, now, .. } => match self {
                Shown::Rows { .. } => Effect::None,
                Shown::Nothing { query: was } if query.starts_with(was.as_str()) => Effect::None,
                Shown::Waiting { query: was, .. } | Shown::Loading { query: was } => {
                    query.clone_into(was);
                    Effect::None
                }
                _ => {
                    *self = Shown::Waiting { query: query.to_owned(), since: now };
                    Effect::WakeAt(now + LOADING_AFTER)
                }
            },
            Event::Tick { now } => match self {
                Shown::Waiting { query, since } if now >= *since + LOADING_AFTER => {
                    *self = Shown::Loading { query: std::mem::take(query) };
                    Effect::Redraw
                }
                Shown::Waiting { since, .. } => Effect::WakeAt(*since + LOADING_AFTER),
                _ => Effect::None,
            },
        }
    }

    pub fn held(&self, query: &str) -> Option<&str> {
        match self {
            Shown::Rows { query: was } if was != query => Some(was),
            _ => None,
        }
    }

    pub fn empty(&self, query: &str, searching: bool, failed: bool) -> Empty {
        match self {
            _ if !searching && failed => Empty::Failed,
            _ if !searching => Empty::NoResults,
            Shown::Nothing { query: was } if query.starts_with(was.as_str()) => Empty::NoResults,
            Shown::Loading { .. } => Empty::Loading,
            _ => Empty::Blank,
        }
    }
}