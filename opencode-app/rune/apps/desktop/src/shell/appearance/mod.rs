
pub mod background;
pub mod knobs;
pub mod language;
pub mod text_rendering;

use std::cell::Cell;

use rune::Tx;

use crate::App;
use crate::popup::{self, Menu};

pub use opencode_feature_settings::{CODE_FONTS, ReduceMotion, UI_FONTS, families, font_index};

static REDUCED_MOTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn reduced_motion_global() -> bool {
    REDUCED_MOTION.load(std::sync::atomic::Ordering::Relaxed) || crate::flag("--reduced-motion")
}

#[derive(Debug, Default)]
pub struct Motion {
    flag: bool,
    system: Cell<bool>,
    applied: bool,
}

impl Motion {
    pub fn new(flag: bool) -> Motion {
        Motion { flag, ..Motion::default() }
    }

    pub fn note_system(&self, on: bool) {
        self.system.set(on);
    }
}

pub const FACE_WEIGHTS: &[rune::text::FaceWeights] = &[
    rune::text::FaceWeights { family: "OpenMono", weight: 400.0, range: (100.0, 599.0) },
    rune::text::FaceWeights { family: "OpenMono", weight: 700.0, range: (600.0, 900.0) },
    rune::text::FaceWeights { family: "CommitMono", weight: 400.0, range: (100.0, 599.0) },
    rune::text::FaceWeights { family: "CommitMono", weight: 700.0, range: (600.0, 900.0) },
];

pub fn launch_families() -> (&'static str, &'static str) {
    crate::init_features();
    let mut settings = if crate::arg("--fixture").is_some() { Default::default() } else { crate::settings::load() };
    apply_font_args(&mut settings);
    let (sans, mono) = families(&settings);
    (Box::leak(sans.into_boxed_str()), Box::leak(mono.into_boxed_str()))
}

pub fn launch_color_scheme() -> rune::ColorScheme {
    crate::init_features();
    let scheme = if let Some(name) = crate::arg("--scheme") {
        crate::settings::Scheme::parse(&name)
    } else if crate::arg("--fixture").is_some()
        || crate::demo::requested()
        || (crate::headless() && !crate::flag("--live") && !crate::launch::deferred())
    {
        crate::settings::Scheme::default()
    } else {
        crate::settings::load().scheme
    };
    scheme.color_scheme()
}

fn apply_font_args(settings: &mut crate::settings::Settings) {
    if let Some(name) = crate::arg("--ui-font") {
        settings.ui_font = font_index(&UI_FONTS, Some(&name));
    }
    if let Some(name) = crate::arg("--code-font") {
        settings.code_font = font_index(&CODE_FONTS, Some(&name));
    }
}

pub fn apply_args(app: &mut App) {
    let args = rune::extra_args();
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1));
    if let Some(id) = value("--color-theme") {
        app.settings.theme = id.clone();
    }
    if let Some(name) = value("--scheme") {
        app.settings.scheme = crate::settings::Scheme::parse(name);
    }
    if let Some(name) = value("--text-renderer") {
        app.settings.text_renderer = crate::text_rendering::TextRenderer::parse(Some(name));
    }
    apply_font_args(&mut app.settings);
}

pub fn poll(s: &mut App) -> bool {
    let system = s.appearance_state.motion.system.get();
    if system == s.appearance_state.motion.applied {
        return false;
    }
    s.appearance_state.motion.applied = system;
    s.apply_reduce_motion()
}

impl App {
    pub fn apply_appearance(&mut self) {
        crate::language::apply(self);
        crate::themes::set_active(&self.settings.theme);
        crate::keymap::overrides::apply(&self.settings.keybinds);
        self.apply_reduce_motion();
        self.diag.knobs.set(&crate::terminal::TERM_FONT, self.settings.terminal_font as f32);
        crate::terminal::set_custom_font(&self.settings.terminal_font_name);
        rune::spell::set_languages(&self.settings.spellcheck_languages);
    }

    pub fn set_terminal_font(&mut self, i: usize, name: &str, tx: &mut Tx) {
        tx.instant();
        let name = name.to_owned();
        crate::terminal::set_custom_font(&name);
        self.change_settings(|s| {
            s.terminal_font = i;
            s.terminal_font_name = name;
        });
        self.diag.knobs.set(&crate::terminal::TERM_FONT, i as f32);
    }

    pub fn set_ui_font(&mut self, i: usize, tx: &mut Tx) {
        self.set_ui_font_named(i, "", tx);
    }

    pub fn set_ui_font_named(&mut self, i: usize, name: &str, tx: &mut Tx) {
        tx.instant();
        let name = name.to_owned();
        self.change_settings(|s| {
            s.ui_font = i.min(UI_FONTS.len() - 1);
            s.ui_font_name = name;
        });
        let (sans, mono) = families(&self.settings);
        tx.set_font_families(sans, mono);
    }

    pub fn set_code_font(&mut self, i: usize, tx: &mut Tx) {
        self.set_code_font_named(i, "", tx);
    }

    pub fn set_code_font_named(&mut self, i: usize, name: &str, tx: &mut Tx) {
        tx.instant();
        let name = name.to_owned();
        self.change_settings(|s| {
            s.code_font = i.min(CODE_FONTS.len() - 1);
            s.code_font_name = name;
        });
        let (sans, mono) = families(&self.settings);
        tx.set_font_families(sans, mono);
    }

    pub fn apply_reduce_motion(&mut self) -> bool {
        let on = self.appearance_state.motion.flag
            || match self.settings.reduce_motion {
                ReduceMotion::System => self.appearance_state.motion.applied,
                ReduceMotion::On => true,
                ReduceMotion::Off => false,
            };
        REDUCED_MOTION.store(on, std::sync::atomic::Ordering::Relaxed);
        let changed = on != *self.appearance_state.reduced_motion;
        *self.appearance_state.reduced_motion = on;
        changed
    }

    pub fn set_reduce_motion(&mut self, m: ReduceMotion) {
        self.change_settings(|s| s.reduce_motion = m);
        self.apply_reduce_motion();
    }

    pub fn open_theme_menu(&mut self, tx: &mut Tx) {
        let themes = crate::themes::all();
        let menu = Menu::picker(opencode_i18n::t!("settings.general.row.theme.title"), themes.iter().map(|t| (t.id.clone(), t.name.clone())), &themes[crate::themes::index(&self.settings.theme)].id);
        popup::open(self, menu, "theme-select", tx, |s: &mut App, picked, tx| {
            if let Some(id) = picked {
                s.set_theme(id, tx);
            }
        });
    }

    pub fn set_theme(&mut self, id: &str, tx: &mut Tx) {
        tx.instant();
        let id = crate::themes::all()[crate::themes::index(id)].id.clone();
        crate::themes::set_active(&id);
        self.change_settings(|s| s.theme = id);
    }
}