
use crate::App;

pub fn add_shell_fold(app: &mut App, sid: &str) {
    if let Some(t) = app.transcripts.get_mut(sid) {
        opencode_feature_timeline_extras::shell_fold::apply(t, &mut app.running, sid);
    }
}

rune_register::register!(crate::scenes::SCENE_LIST: crate::scenes::Scene = [
    ("shell-fold", |s| {
        crate::open_scene(s);
        s.finish_stream();
        if let crate::Route::Session { id, .. } = (*s.route).clone() {
            add_shell_fold(s, &id);
        }
    }),
]);