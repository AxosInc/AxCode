
use opencode_platform::storage;
use rune::{TextEdit, Waker};
use serde_json::Value;

pub use opencode_platform::storage::DocLookup;
pub use session_view::composer::history::Entry;
use session_view::composer::history::PromptHistory as Inner;

pub const PROMPT_HISTORY_DOCUMENT: &str = "opencode.global.dat:prompt-history.v1";

#[derive(Default)]
pub struct PromptHistory {
    inner: Inner<String>,
    phase: Phase,
}

#[derive(Default)]
enum Phase {
    Waiting { sent: Vec<(Entry, bool)>, asked: bool },
    Read,
    #[default]
    Off,
}

impl PromptHistory {
    pub fn load(persists: bool) -> PromptHistory {
        let mut h = PromptHistory {
            inner: Inner::default(),
            phase: if persists { Phase::Waiting { sent: Vec::new(), asked: false } } else { Phase::Off },
        };
        h.hydrate(None);
        h
    }

    pub fn hydrate(&mut self, waker: Option<Waker>) {
        let Phase::Waiting { asked, .. } = &mut self.phase else { return };
        if !storage::is_ready() {
            return;
        }
        let v: Value = match storage::doc(PROMPT_HISTORY_DOCUMENT) {
            DocLookup::Ready(Some(text)) => serde_json::from_str(&text).unwrap_or_default(),
            DocLookup::Ready(None) => Value::Null,
            DocLookup::Pending => {
                if !*asked
                    && let Some(w) = waker
                {
                    *asked = true;
                    storage::load_docs(&[PROMPT_HISTORY_DOCUMENT], Box::new(move || w()));
                }
                return;
            }
        };
        let Phase::Waiting { sent, .. } = std::mem::replace(&mut self.phase, Phase::Read) else { return };
        self.inner = Inner::from_json(&v);
        let changed = sent.into_iter().fold(false, |changed, (entry, shell)| self.inner.add(entry, shell) | changed);
        if changed {
            self.save();
        }
    }

    pub fn entries(&self, shell: bool) -> &[Entry] {
        self.inner.entries(shell)
    }

    pub fn add(&mut self, entry: Entry, shell: bool) {
        if let Phase::Waiting { sent, .. } = &mut self.phase {
            sent.push((entry.clone(), shell));
        }
        if self.inner.add(entry, shell) && matches!(self.phase, Phase::Read) {
            self.save();
        }
    }

    pub fn remove(&mut self, entry: &Entry, shell: bool) {
        if let Phase::Waiting { sent, .. } = &mut self.phase {
            sent.retain(|(e, sh)| !(*sh == shell && e == entry));
        }
        if self.inner.remove(entry, shell) && matches!(self.phase, Phase::Read) {
            self.save();
        }
    }

    pub fn capture(composer: &TextEdit, shell: bool) -> (Entry, bool) {
        (Entry::of(composer), shell)
    }

    pub fn record_if_sent(&mut self, composer: &TextEdit, entry: Entry, shell: bool) {
        if composer.text.is_empty() && !entry.text.is_empty() {
            self.add(entry, shell);
        }
    }

    fn save(&self) {
        storage::set_doc(PROMPT_HISTORY_DOCUMENT, Some(self.inner.to_json().to_string()));
    }
}