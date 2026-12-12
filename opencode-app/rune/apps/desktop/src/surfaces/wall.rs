use opencode_feature_wall::{WallHost, WallLayer};
use opencode_kernel::{Feature, KernelBuilder, Slot};
use rune::El;

use crate::App;

pub(crate) static WALL: Slot<WallLayer> = Slot::new();

impl WallHost for App {
    fn wall_layer(&self) -> &WallLayer {
        self.kernel.slots.untracked(&WALL)
    }

    fn wall_layer_mut(&mut self) -> &mut WallLayer {
        self.kernel.slots.get_mut(&WALL)
    }
}

/// The animated wall: one frame that advances its clock and re-reads the settings, and the layer the
/// window draws behind everything else.
pub struct WallFeature;

impl Feature<App> for WallFeature {
    fn id(&self) -> &'static str {
        "feature.wall"
    }

    fn register(&self, builder: &mut KernelBuilder<App>) {
        builder.register_slot(&WALL);
        builder.schedule(crate::tick::stage::INGEST_LOCAL, "wall.frame", |s, now, tx| {
            opencode_feature_wall::poll(s, now, tx)
        });
    }
}

/// The wall element, or nothing when the picture layer owns the background instead.
pub fn layer(s: &App) -> Option<El> {
    opencode_feature_wall::layer(s)
}

/// Whether the window itself has to let a background show through: the wall, or a scene that paints
/// over it.
pub fn translucent(s: &App) -> bool {
    opencode_feature_wall::active(s) || crate::surfaces::scene::active()
}
