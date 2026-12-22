
pub trait AppEnv {
    fn clock(&self) -> f64 {
        0.0
    }

    fn now_ms(&self) -> i64 {
        0
    }

    fn zoom(&self) -> f32 {
        1.0
    }

    fn spellcheck(&self) -> bool {
        false
    }

    fn reduced_motion(&self) -> bool {
        false
    }

    fn is_live(&self) -> bool {
        false
    }

    fn persists(&self) -> bool {
        false
    }

    fn is_headless(&self) -> bool {
        rune::is_headless()
    }

    fn waker(&self) -> Option<rune::Waker> {
        None
    }

    fn active_session_id(&self) -> Option<&str> {
        None
    }

    fn panel_session_id(&self) -> Option<&str> {
        self.active_session_id().map(|id| self.panel_root(id))
    }

    fn panel_root<'a>(&'a self, sid: &'a str) -> &'a str {
        sid
    }

    fn panel_shows(&self, sid: &str) -> bool {
        self.panel_session_id().is_some_and(|shown| shown == self.panel_root(sid))
    }
}

pub trait AppFeedback {
    fn toast_say(&mut self, _title: String, _description: String) {}
    fn toast_succeed(&mut self, _title: String, _description: String) {}
    fn toast_fail(&mut self, _title: String, _description: String) {}
}

pub trait AppOverlays {
    fn on_overlay_opened(&mut self, _id: &'static str, _return_focus: Option<String>) {}
    fn on_overlay_closed(&mut self, _id: &'static str) {}
}