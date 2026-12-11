
pub use opencode_feature_composer_input::prompt_history::*;

use crate::App;

pub(crate) static PROMPTS: opencode_kernel::Slot<PromptHistory> = opencode_kernel::Slot::new();

impl App {
    pub fn record_sent(&mut self, send: impl FnOnce(&mut App)) {
        let (entry, shell) = PromptHistory::capture(&self.composer, self.kernel.slots.get(&crate::add_menu::ADD_MENU).shell());
        send(self);
        self.kernel.slots.get_mut(&PROMPTS).record_if_sent(&self.composer, entry, shell);
    }
}