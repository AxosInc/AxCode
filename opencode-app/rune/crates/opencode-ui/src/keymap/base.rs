
use std::sync::LazyLock;

use rune::{Chord, ChordKey, KeyEvent, KeyPlatform, Keybind, Tx};

use KeyPlatform::{Linux, Mac, Windows};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bind {
    QuestionBack,
    QuestionAdvance,
    Stop,
    PopoverNext,
    PopoverPrev,
    PopoverNextAlt,
    PopoverPrevAlt,
    Favorite,
    Attach,
    OpenProject,
    Model,
    Agent,
    AgentBack,
    Variant,
    ZoomIn,
    ZoomOut,
    ZoomReset,
}

impl Bind {
    pub const ALL: [Bind; 17] = [
        Bind::QuestionBack,
        Bind::QuestionAdvance,
        Bind::Stop,
        Bind::PopoverNext,
        Bind::PopoverPrev,
        Bind::PopoverNextAlt,
        Bind::PopoverPrevAlt,
        Bind::Favorite,
        Bind::Attach,
        Bind::OpenProject,
        Bind::Model,
        Bind::Agent,
        Bind::AgentBack,
        Bind::Variant,
        Bind::ZoomIn,
        Bind::ZoomOut,
        Bind::ZoomReset,
    ];

    pub fn keybind(self) -> &'static Keybind {
        OVERRIDES.read().unwrap_or_else(|e| e.into_inner())[self as usize].unwrap_or(&TABLE[self as usize])
    }

    pub fn default_keybind(self) -> &'static Keybind {
        &TABLE[self as usize]
    }

    pub fn matches(self, ev: &KeyEvent) -> bool {
        self.fired().unwrap_or_else(|| self.keybind().matches(ev))
    }

    pub fn matches_tx(self, ev: &KeyEvent, tx: &Tx) -> bool {
        self.fired().unwrap_or_else(|| self.keybind().matches_tx(ev, tx))
    }

    fn fired(self) -> Option<bool> {
        super::sequence::fired_is("")?;
        let row = super::all().iter().find(|b| super::overrides::view_bind(b.bind) == Some(self));
        Some(row.is_some_and(|row| super::sequence::fired_is(row.id) == Some(true)))
    }

    pub fn label(self) -> String {
        self.keybind().chords().first().map_or_else(String::new, |c| label(*c))
    }
}

static OVERRIDES: std::sync::RwLock<[Option<&'static Keybind>; 17]> = std::sync::RwLock::new([None; 17]);

pub fn set_override(bind: Bind, keybind: Option<&'static Keybind>) {
    OVERRIDES.write().unwrap_or_else(|e| e.into_inner())[bind as usize] = keybind;
}

static TABLE: LazyLock<[Keybind; 17]> = LazyLock::new(|| {
    [
        Keybind::new("mod+[").on(Windows, "alt+left").on(Linux, "alt+left"),
        Keybind::new("mod+enter, ctrl+enter, mod+shift+enter, ctrl+shift+enter"),
        Keybind::new("escape, ctrl+g"),
        Keybind::new("ctrl+n, ctrl+shift+n").on(Windows, "none").on(Linux, "none"),
        Keybind::new("ctrl+p, ctrl+shift+p").on(Windows, "none").on(Linux, "none"),
        Keybind::new("ctrl+alt+n, ctrl+alt+shift+n").on(Windows, "none").on(Linux, "none"),
        Keybind::new("ctrl+alt+p, ctrl+alt+shift+p").on(Windows, "none").on(Linux, "none"),
        Keybind::new("mod+f"),
        Keybind::new("mod+u"),
        Keybind::new("mod+o"),
        Keybind::new("mod+'"),
        Keybind::new("mod+."),
        Keybind::new("mod+shift+."),
        Keybind::new("mod+shift+d"),
        Keybind::new("mod+=, mod+plus, mod+shift+="),
        Keybind::new("mod+-, mod+shift+-"),
        Keybind::new("mod+0"),
    ]
});

pub fn label(chord: Chord) -> String {
    caps(chord).join(if KeyPlatform::current() == Mac { "" } else { "+" })
}

pub fn caps(chord: Chord) -> Vec<String> {
    let mut caps: Vec<String> = chord.keycaps_on(KeyPlatform::current()).into_iter().map(|cap| localized(&cap).map_or(cap, str::to_owned)).collect();
    if chord.key() == ChordKey::Enter
        && let Some(last) = caps.last_mut()
    {
        *last = "⏎".into();
    }
    caps
}

pub fn sentence(chord: Chord) -> String {
    let platform = KeyPlatform::current();
    let caps: Vec<String> = chord.keycaps_on(platform).into_iter().map(|cap| localized(&cap).map_or(cap, str::to_owned)).collect();
    caps.join(if platform == Mac { "" } else { "+" })
}

fn localized(cap: &str) -> Option<&'static str> {
    use opencode_i18n::t;
    Some(match cap {
        "Ctrl" => t!("common.key.ctrl"),
        "Alt" => t!("common.key.alt"),
        "Shift" => t!("common.key.shift"),
        "Enter" => t!("common.key.enter"),
        "Tab" => t!("common.key.tab"),
        "Esc" => t!("common.key.esc"),
        "Backspace" => t!("common.key.backspace"),
        "Delete" => t!("common.key.delete"),
        "Insert" => t!("common.key.insert"),
        "Home" => t!("common.key.home"),
        "End" => t!("common.key.end"),
        "Page Up" => t!("common.key.pageUp"),
        "Page Down" => t!("common.key.pageDown"),
        "Space" => t!("common.key.space"),
        _ => return None,
    })
}