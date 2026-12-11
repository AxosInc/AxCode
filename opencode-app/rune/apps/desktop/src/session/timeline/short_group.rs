
use crate::App;

pub fn add_short_group(app: &mut App, sid: &str) {
    if let Some(t) = app.transcripts.get_mut(sid) {
        opencode_feature_timeline_extras::short_group::apply(t, &mut app.running, sid);
    }
}

rune_register::register!(crate::scenes::SCENE_LIST: crate::scenes::Scene = [
    ("short-group", |s| {
        crate::open_scene(s);
        s.finish_stream();
        if let crate::Route::Session { id, .. } = (*s.route).clone() {
            add_short_group(s, &id);
        }
    }),
]);