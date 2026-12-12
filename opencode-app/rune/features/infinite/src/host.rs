use rune::{Tx};

use crate::{InfiniteState};

pub trait InfiniteHost: opencode_kernel::AppEnv + opencode_kernel::AppOverlays {
    fn infinite(&self) -> &InfiniteState;
    fn infinite_mut(&mut self) -> &mut InfiniteState;
    fn sidecar_endpoint(&self) -> Option<(String, Option<String>)>;
    fn restart_sidecar(&mut self);
    fn open_appearance_settings(&mut self, _tx: &mut Tx) {}
    fn appearance_scheme(&self) -> &'static str {
        "system"
    }
    fn set_appearance_scheme(&mut self, _scheme: &str, _tx: &mut Tx) {}
    fn appearance_theme(&self) -> &str {
        "oc-2"
    }
    fn set_appearance_theme(&mut self, _theme_id: &str, _tx: &mut Tx) {}
    fn appearance_zoom(&self) -> f32 {
        1.0
    }
    fn set_appearance_zoom(&mut self, _zoom: f32, _tx: &mut Tx) {}
    fn appearance_motion(&self) -> &'static str {
        "system"
    }
    fn set_appearance_motion(&mut self, _motion: &str) {}
    fn appearance_fonts(&self) -> (String, String, String) {
        (String::new(), String::new(), String::new())
    }
    fn set_appearance_fonts(&mut self, _ui: &str, _code: &str, _terminal: &str, _tx: &mut Tx) {}
    fn appearance_sound_id(&self, _channel: &str) -> String {
        "none".into()
    }
    fn cycle_appearance_sound(&mut self, _channel: &str) {}
    fn toggle_appearance_sound_none(&mut self, _channel: &str) {}
    fn test_appearance_sound(&mut self, _channel: &str) {}
    fn appearance_interface_sounds(&self) -> bool {
        true
    }
    fn toggle_appearance_interface_sounds(&mut self) {}
}
