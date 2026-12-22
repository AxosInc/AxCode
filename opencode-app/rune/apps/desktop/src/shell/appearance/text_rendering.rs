
use rune::machine::Effects;
use rune::{FontSmoothing, SmoothingSupport, Tx};

use crate::App;

pub use opencode_feature_settings::TextRenderer;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rendering {
    #[default]
    Unapplied,
    Applied { choice: TextRenderer, mode: FontSmoothing },
    FellBack { choice: TextRenderer, mode: FontSmoothing, reason: &'static str },
}

#[derive(Clone, Copy, Debug)]
pub enum RenderingEvent {
    Pick(TextRenderer),
    Poll(TextRenderer),
}

#[derive(Clone, Debug, PartialEq)]
pub enum RenderingEffect {
    Announce(String),
    Log(String),
}

impl Rendering {
    pub fn mode(self) -> FontSmoothing {
        match self {
            Rendering::Unapplied => TextRenderer::default_mode(),
            Rendering::Applied { mode, .. } | Rendering::FellBack { mode, .. } => mode,
        }
    }

    pub fn step(&mut self, event: RenderingEvent) -> Effects<RenderingEffect> {
        let (choice, picked) = match event {
            RenderingEvent::Pick(c) => (c, true),
            RenderingEvent::Poll(c) => (c, false),
        };
        let next = resolve(choice);
        let changed = next != *self;
        *self = next;
        let mut effects = Effects::none();
        if picked {
            let text = match next {
                Rendering::FellBack { reason, .. } => format!("{} ({reason})", choice.label()),
                _ => choice.label().to_owned(),
            };
            effects.push(RenderingEffect::Announce(text));
        }
        if changed && let Rendering::FellBack { mode, reason, .. } = next {
            effects.push(RenderingEffect::Log(format!("text rendering: {} draws as {mode:?}: {reason}", choice.name())));
        }
        effects
    }
}

fn resolve(choice: TextRenderer) -> Rendering {
    match (choice.mode(), choice.support()) {
        (Some(mode), SmoothingSupport::Yes) => Rendering::Applied { choice, mode },
        (Some(mode), SmoothingSupport::Fallback(reason)) => Rendering::FellBack { choice, mode, reason },
        (_, SmoothingSupport::No(reason) | SmoothingSupport::Fallback(reason)) => Rendering::FellBack { choice, mode: TextRenderer::default_mode(), reason },
        (_, _) => Rendering::FellBack { choice, mode: TextRenderer::default_mode(), reason: "" },
    }
}

pub fn poll(s: &mut App, tx: &mut Tx) {
    if resolve(s.settings.text_renderer) != *s.appearance_state.text_rendering {
        let effects = s.appearance_state.text_rendering.step(RenderingEvent::Poll(s.settings.text_renderer));
        s.apply_rendering(effects);
    }
    let (mode, name) = match measured() {
        Some(forced) => forced,
        None => (s.appearance_state.text_rendering.mode(), s.settings.text_renderer.name()),
    };
    crate::launch::trace::renderer(name);
    tx.set_font_smoothing(mode);
}

fn measured() -> Option<(FontSmoothing, &'static str)> {
    static FORCED: std::sync::OnceLock<Option<(FontSmoothing, &'static str)>> = std::sync::OnceLock::new();
    *FORCED.get_or_init(|| {
        Some(match crate::arg("--font-smoothing")?.as_str() {
            "original" => (FontSmoothing::Off, "original"),
            "classic" => (FontSmoothing::DirectWrite, "classic"),
            "windfoil-chromium" => (FontSmoothing::WindfoilChromium, "windfoil-chromium"),
            "windfoil" => (FontSmoothing::Windfoil, "windfoil"),
            _ => return None,
        })
    })
}

impl App {
    pub fn set_text_renderer(&mut self, r: TextRenderer) {
        self.change_settings(|s| s.text_renderer = r);
        let effects = self.appearance_state.text_rendering.step(RenderingEvent::Pick(r));
        self.apply_rendering(effects);
    }

    fn apply_rendering(&mut self, effects: Effects<RenderingEffect>) {
        for e in effects {
            match e {
                RenderingEffect::Announce(name) => crate::status_toast::say(self, opencode_i18n::t!("rune.textRendering.toast", name = name), ""),
                RenderingEffect::Log(line) => eprintln!("{line}"),
            }
        }
    }
}