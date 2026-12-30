pub use opencode_feature_pets::*;

use opencode_kernel::{Feature, KernelBuilder, Slot};
use rune::{Cx, El};

use crate::App;

pub(crate) static PETS: Slot<Pets> = Slot::new();

impl PetsHost for App {
    fn pets(&self) -> &Pets {
        self.kernel.slots.untracked(&PETS)
    }

    fn pets_mut(&mut self) -> &mut Pets {
        self.kernel.slots.get_mut(&PETS)
    }

    fn rail_width(&self) -> f32 {
        session_view::style::dock_w()
    }

    fn composer_busy(&self) -> bool {
        matches!(&*self.route, crate::Route::Session { id, .. } if self.busy(id))
    }

    fn composer_signal(&self) -> u64 {
        let edit = rune::Tracked::untracked(&self.composer);
        edit.text.len() as u64
    }

    fn reduced_motion(&self) -> bool {
        *self.appearance_state.reduced_motion
    }
    fn snapshot(&self) -> bool {
        crate::headless()
    }
}

/// The companions: one scheduled frame that walks them along the rail, and the layer the window draws.
pub struct PetsFeature;

impl Feature<App> for PetsFeature {
    fn id(&self) -> &'static str {
        "feature.pets"
    }

    fn register(&self, builder: &mut KernelBuilder<App>) {
        builder.register_slot(&PETS);
        builder.schedule(crate::tick::stage::INGEST_LOCAL, "pets.frame", |s, now, tx| {
            opencode_feature_pets::poll(s, now, tx)
        });
    }
}

/// The layer over the composer's rim, or nothing when the companions are off or none are chosen.
pub fn layer(s: &App, cx: &mut Cx<App>, dark: bool) -> Option<El> {
    if s.settings_open() {
        return None;
    }
    let composer = cx.window_layout("composer");
    let width = cx.layout_with("zoom", |r| r[2]);
    let span = session_view::style::dock_w();
    let left = width.map_or(0.0, |w| ((w - span) * 0.5).max(0.0));
    opencode_feature_pets::view(s, composer, [left, span], dark)
}
