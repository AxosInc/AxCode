pub use opencode_feature_ambience::*;

use opencode_kernel::{Feature, KernelBuilder, Slot};
use rune::{Cx, El};

use crate::App;
use crate::palette::Pal;

pub(crate) static WEATHER: Slot<Weather> = Slot::new();

impl AmbienceHost for App {
    fn weather(&self) -> &Weather {
        self.kernel.slots.untracked(&WEATHER)
    }

    fn weather_mut(&mut self) -> &mut Weather {
        self.kernel.slots.get_mut(&WEATHER)
    }

    fn band_width(&self) -> f32 {
        session_view::style::dock_w()
    }

    fn composer_signal(&self) -> u64 {
        let edit = rune::Tracked::untracked(&self.composer);
        (edit.text.len() as u64) << 8 | u64::from(edit.text.bytes().map(u64::from).sum::<u64>() & 0xff)
    }

    fn composer_focused(&self) -> bool {
        rune::Tracked::untracked(&self.composer).focused
    }

    fn composer_busy(&self) -> bool {
        matches!(&*self.route, crate::Route::Session { id, .. } if self.busy(id))
    }

    fn reduced_motion(&self) -> bool {
        *self.appearance_state.reduced_motion
    }
    fn snapshot(&self) -> bool {
        crate::headless()
    }
}

/// The ambient weather above the composer: one scheduled frame that moves the grains, and the band
/// the composer dock draws.
pub struct AmbienceFeature;

impl Feature<App> for AmbienceFeature {
    fn id(&self) -> &'static str {
        "feature.ambience"
    }

    fn register(&self, builder: &mut KernelBuilder<App>) {
        builder.register_slot(&WEATHER);
        builder.schedule(crate::tick::stage::INGEST_LOCAL, "ambience.weather", |s, now, tx| {
            opencode_feature_ambience::poll(s, now, tx)
        });
    }
}

/// The band the composer dock stacks above the composer, or nothing when it is off or calm.
pub fn band(s: &App, p: &Pal) -> Option<El> {
    opencode_feature_ambience::view(s, p.dark)
}

/// The tactile layer's geometry for this frame, read off the composer the shell just laid out, and
/// the layer itself. Layered over the whole window so the rings are not clipped by the dock.
pub fn effects(s: &App, p: &Pal, cx: &mut Cx<App>) -> El {
    let composer = cx.window_layout("composer");
    let caret = cx.caret("composer");
    opencode_feature_ambience::note_geometry(composer, caret);
    let weather = s.kernel.slots.untracked(&WEATHER);
    let accent = opencode_ui::focus::color(p);
    let rev = weather.effects().rev();
    let keyed = (rev, composer.map(|r| r.map(f32::to_bits)), caret.map(|r| r.map(f32::to_bits)), accent.to_oklab().map(f32::to_bits));
    let live = s.settings.composer_typing_effect && weather.enabled() && !weather.calm();
    rune::region_with("ambience-effects", (live, keyed), || {
        opencode_feature_ambience::effects_layer(weather, accent).unwrap_or_else(|| rune::el().key("ambience-effects"))
    })
}
