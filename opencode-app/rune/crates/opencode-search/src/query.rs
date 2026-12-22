
const HEX: &[u8; 16] = b"0123456789ABCDEF";

pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push('%');
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 0x0F) as usize] as char);
            }
        }
    }
    out
}

pub fn encode_fs_path(path: &str) -> String {
    path.split('/')
        .filter(|seg| !seg.is_empty())
        .map(percent_encode)
        .collect::<Vec<_>>()
        .join("/")
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Highlight {
    #[default]
    First,
    Chosen {
        key: String,
        by: Lit,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lit {
    Keys,
    Pointer,
}

pub enum HighlightEvent<'a> {
    QueryChanged,
    Keys(String),
    Pointer(String),
    Rows(&'a [&'a str]),
    Reset,
}

impl Highlight {
    pub fn step(&mut self, event: HighlightEvent<'_>) {
        *self = match (std::mem::take(self), event) {
            (_, HighlightEvent::QueryChanged | HighlightEvent::Reset) => Highlight::First,
            (_, HighlightEvent::Keys(key)) => Highlight::Chosen { key, by: Lit::Keys },
            (_, HighlightEvent::Pointer(key)) => Highlight::Chosen {
                key,
                by: Lit::Pointer,
            },
            (Highlight::Chosen { key, by }, HighlightEvent::Rows(keys))
                if keys.contains(&key.as_str()) =>
            {
                Highlight::Chosen { key, by }
            }
            (_, HighlightEvent::Rows(_)) => Highlight::First,
        };
    }

    pub fn resolve<'a>(&self, keys: impl Iterator<Item = &'a str> + Clone) -> Option<String> {
        let chosen = match self {
            Highlight::Chosen { key, .. } => keys.clone().find(|k| k == key),
            Highlight::First => None,
        };
        chosen.or_else(|| keys.clone().next()).map(str::to_owned)
    }

    pub fn pointed(&self, key: &str) -> bool {
        matches!(self, Highlight::Chosen { key: k, by: Lit::Pointer } if k == key)
    }

    pub fn set(&mut self, key: String) {
        self.step(HighlightEvent::Keys(key));
    }

    pub fn clear(&mut self) {
        self.step(HighlightEvent::Reset);
    }
}

pub fn cycle(len: usize, at: Option<usize>, step: i64) -> usize {
    if len == 0 {
        return 0;
    }
    (at.unwrap_or(0) as i64 + step).rem_euclid(len as i64) as usize
}

pub fn upsert_latest<T, V: Ord>(
    into: &mut Vec<T>,
    incoming: impl IntoIterator<Item = T>,
    mut same_key: impl FnMut(&T, &T) -> bool,
    mut version: impl FnMut(&T) -> V,
) {
    for item in incoming {
        match into.iter_mut().find(|old| same_key(old, &item)) {
            Some(old) if version(&item) >= version(old) => *old = item,
            Some(_) => {}
            None => into.push(item),
        }
    }
}