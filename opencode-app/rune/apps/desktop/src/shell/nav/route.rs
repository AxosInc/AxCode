
use opencode_kit::servers::ServerKey;

impl crate::App {
    pub(crate) fn project_navigation(&self) -> bool {
        let width = self.layout.narrow.width();
        !cfg!(target_arch = "wasm32") && (width == 0.0 || width >= 768.0)
            && self.tab_layout() == crate::layout_state::TabLayout::Vertical
            && self.settings.sidebar_organize.effective() == crate::settings::Organize::Customize
    }

    pub(crate) fn restore_project_tab(&self) -> Option<&crate::tabs::Tab> {
        self.current_tab().and_then(|id| self.tab(&id))
            .or_else(|| self.gestures.home_return_tab.as_ref().and_then(|id| self.tab(id)))
            .or_else(|| self.tabs.last())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Route {
    #[default]
    Home,
    Automations,
    Session { server: ServerKey, id: String },
    Draft(String),
}

impl Route {
    pub fn here(id: String) -> Route {
        Route::Session { server: crate::servers::runtime::current(), id }
    }

    pub fn session(server: ServerKey, id: impl Into<String>) -> Route {
        Route::Session { server, id: id.into() }
    }

    pub fn is_session(&self, id: &str) -> bool {
        matches!(self, Route::Session { id: open, .. } if open == id)
    }

    pub fn server(&self) -> Option<&ServerKey> {
        match self {
            Route::Session { server, .. } => Some(server),
            Route::Home | Route::Automations | Route::Draft(_) => None,
        }
    }
}