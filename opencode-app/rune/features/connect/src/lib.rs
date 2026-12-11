
#![forbid(unsafe_code)]

pub mod catalog;
pub mod dialog;
pub mod form;
pub mod machine;
pub mod picker_reads;
pub mod run;
pub mod steps;
mod ui;
pub mod unpaid;
pub mod usage_limit;
pub mod view;
pub mod welcome;

use rune::machine::Effects;
use rune::{Key, KeyEvent, TextEdit, Tx};
use serde_json::Value;
use opencode_kit::model::Model;
use opencode_kit::servers::ServerKey;

pub use catalog::{
    CatalogRead, Catalogs, ProviderInfo, SyncAfter, integration_of, integrations, invalidate_catalogs,
    on_credential_or_integration_updated, provider_infos, seed_catalogs, sync_catalogs,
};
pub use picker_reads::{PickerList, PickerRead, PickerReads};
pub use run::{ConnectJob, ConnectReply, ConnectRequest, apply_reply, execute_request};

use dialog::{Accounts, Dialog, Event, Provider, Step};

pub const OVERLAY_ID: &str = "dialog.connect";
pub const WELCOME_OVERLAY_ID: &str = "dialog.connect.welcome";
pub const USAGE_LIMIT_OVERLAY_ID: &str = "dialog.connect.usage-limit";
pub const UNPAID_OVERLAY_ID: &str = "dialog.connect.unpaid";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum AuthHost {
    #[default]
    Local,
    Remote(String),
}

pub struct Open {
    pub server: ServerKey,
    pub dialog: Dialog,
    pub auth_host: AuthHost,
    pub dir: Option<String>,
    pub scope: Option<String>,
    pub search: TextEdit,
    pub active: Option<String>,
    pub entry: TextEdit,
    pub field: TextEdit,
    pub menu: Option<String>,
    pub rename: TextEdit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CopyStatus {
    #[default]
    Idle,
    Copied,
    Failed,
}

#[derive(Default)]
pub enum Modal {
    #[default]
    Closed,
    Dialog(Box<Open>),
    Welcome,
    UsageLimit { workspace: bool, copy: CopyStatus },
    Unpaid { active: Option<usize> },
}

pub enum ModalEvent {
    OpenDialog(Box<Open>),
    CloseDialog { show_welcome: bool },
    OpenWelcome,
    CloseWelcome,
    OpenUsageLimit { workspace: bool, seen_at: i64 },
    UsageLimitCopy(CopyStatus),
    CloseUsageLimit,
    OpenUnpaid,
    CloseUnpaid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalEffect {
    OpenOverlay(&'static str),
    CloseOverlay(&'static str),
    MarkWelcomeSeen,
    MarkUsageLimitSeen(i64),
    FocusComposer,
}

impl Modal {
    fn overlay_id(&self) -> Option<&'static str> {
        match self {
            Self::Closed => None,
            Self::Dialog(_) => Some(OVERLAY_ID),
            Self::Welcome => Some(WELCOME_OVERLAY_ID),
            Self::UsageLimit { .. } => Some(USAGE_LIMIT_OVERLAY_ID),
            Self::Unpaid { .. } => Some(UNPAID_OVERLAY_ID),
        }
    }

    pub fn step(&mut self, event: ModalEvent) -> Effects<ModalEffect> {
        let prev = self.overlay_id();
        match (self, event) {
            (m, ModalEvent::OpenDialog(open)) => {
                *m = Self::Dialog(open);
                match prev {
                    Some(id) if id != OVERLAY_ID => Effects::two(ModalEffect::CloseOverlay(id), ModalEffect::OpenOverlay(OVERLAY_ID)),
                    _ => Effects::one(ModalEffect::OpenOverlay(OVERLAY_ID)),
                }
            }
            (m @ Self::Dialog(_), ModalEvent::CloseDialog { show_welcome: true }) => {
                *m = Self::Welcome;
                let mut effects = Effects::two(ModalEffect::CloseOverlay(OVERLAY_ID), ModalEffect::MarkWelcomeSeen);
                effects.push(ModalEffect::OpenOverlay(WELCOME_OVERLAY_ID));
                effects
            }
            (m @ Self::Dialog(_), ModalEvent::CloseDialog { show_welcome: false }) => {
                *m = Self::Closed;
                Effects::two(ModalEffect::CloseOverlay(OVERLAY_ID), ModalEffect::FocusComposer)
            }
            (m @ Self::Closed, ModalEvent::OpenWelcome) => {
                *m = Self::Welcome;
                Effects::two(ModalEffect::MarkWelcomeSeen, ModalEffect::OpenOverlay(WELCOME_OVERLAY_ID))
            }
            (m @ Self::Welcome, ModalEvent::CloseWelcome) => {
                *m = Self::Closed;
                Effects::two(ModalEffect::CloseOverlay(WELCOME_OVERLAY_ID), ModalEffect::FocusComposer)
            }
            (m @ Self::Closed, ModalEvent::OpenUsageLimit { workspace, seen_at }) => {
                *m = Self::UsageLimit { workspace, copy: CopyStatus::Idle };
                Effects::two(ModalEffect::MarkUsageLimitSeen(seen_at), ModalEffect::OpenOverlay(USAGE_LIMIT_OVERLAY_ID))
            }
            (Self::UsageLimit { copy, .. }, ModalEvent::UsageLimitCopy(next)) => {
                *copy = next;
                Effects::none()
            }
            (m @ Self::UsageLimit { .. }, ModalEvent::CloseUsageLimit) => {
                *m = Self::Closed;
                Effects::two(ModalEffect::CloseOverlay(USAGE_LIMIT_OVERLAY_ID), ModalEffect::FocusComposer)
            }
            (m, ModalEvent::OpenUnpaid) => {
                *m = Self::Unpaid { active: None };
                match prev {
                    Some(id) if id != UNPAID_OVERLAY_ID => Effects::two(ModalEffect::CloseOverlay(id), ModalEffect::OpenOverlay(UNPAID_OVERLAY_ID)),
                    _ => Effects::one(ModalEffect::OpenOverlay(UNPAID_OVERLAY_ID)),
                }
            }
            (m @ Self::Unpaid { .. }, ModalEvent::CloseUnpaid) => {
                *m = Self::Closed;
                Effects::two(ModalEffect::CloseOverlay(UNPAID_OVERLAY_ID), ModalEffect::FocusComposer)
            }
            _ => Effects::none(),
        }
    }
}

#[derive(Default)]
pub struct Connect {
    pub modal: Modal,
    scratch_search: TextEdit,
    scratch_entry: TextEdit,
    scratch_field: TextEdit,
    scratch_rename: TextEdit,
}

impl Connect {
    pub fn is_open(&self) -> bool {
        matches!(self.modal, Modal::Dialog(_))
    }

    pub fn is_welcome_open(&self) -> bool {
        matches!(self.modal, Modal::Welcome)
    }

    pub fn is_usage_limit_open(&self) -> bool {
        matches!(self.modal, Modal::UsageLimit { .. })
    }

    pub fn usage_limit(&self) -> Option<(bool, CopyStatus)> {
        match self.modal {
            Modal::UsageLimit { workspace, copy } => Some((workspace, copy)),
            _ => None,
        }
    }

    pub fn is_unpaid_open(&self) -> bool {
        matches!(self.modal, Modal::Unpaid { .. })
    }

    pub fn unpaid_active(&self) -> Option<Option<usize>> {
        match self.modal {
            Modal::Unpaid { active } => Some(active),
            _ => None,
        }
    }

    pub fn is_modal_open(&self) -> bool {
        !matches!(self.modal, Modal::Closed)
    }

    pub fn dialog(&self) -> Option<&Open> {
        match &self.modal {
            Modal::Dialog(open) => Some(open),
            _ => None,
        }
    }

    pub fn dialog_mut(&mut self) -> Option<&mut Open> {
        match &mut self.modal {
            Modal::Dialog(open) => Some(open),
            _ => None,
        }
    }

    pub(crate) fn search_mut(&mut self) -> &mut TextEdit {
        match &mut self.modal {
            Modal::Dialog(o) => &mut o.search,
            _ => &mut self.scratch_search,
        }
    }

    pub(crate) fn entry_mut(&mut self) -> &mut TextEdit {
        match &mut self.modal {
            Modal::Dialog(o) => &mut o.entry,
            _ => &mut self.scratch_entry,
        }
    }

    pub(crate) fn field_mut(&mut self) -> &mut TextEdit {
        match &mut self.modal {
            Modal::Dialog(o) => &mut o.field,
            _ => &mut self.scratch_field,
        }
    }

    pub(crate) fn rename_mut(&mut self) -> &mut TextEdit {
        match &mut self.modal {
            Modal::Dialog(o) => &mut o.rename,
            _ => &mut self.scratch_rename,
        }
    }
}

pub trait ConnectHost: opencode_kernel::AppEnv + opencode_kernel::AppFeedback + opencode_kernel::AppOverlays {
    fn connect(&self) -> &Connect;
    fn connect_mut(&mut self) -> &mut Connect;
    fn catalogs(&self) -> &Catalogs;
    fn catalogs_mut(&mut self) -> &mut Catalogs;

    fn server_key(&self) -> ServerKey {
        ServerKey::sidecar()
    }

    fn active_directory(&self) -> String;
    fn agent_directory(&self) -> Option<String> {
        let dir = self.active_directory();
        (!dir.is_empty()).then_some(dir)
    }
    fn server_connected(&self) -> bool {
        self.is_live()
    }
    fn picker_scope(&self) -> String {
        "draft".into()
    }
    fn auth_host(&self) -> AuthHost {
        AuthHost::Local
    }
    fn window_id(&self) -> &str {
        ""
    }

    fn can_write(&self) -> bool {
        self.is_live()
    }

    fn chatgpt_welcome_seen(&self) -> bool {
        false
    }
    fn mark_chatgpt_welcome_seen(&mut self) {}
    fn chatgpt_usage_limit_seen_at(&self) -> Option<i64> {
        None
    }
    fn mark_chatgpt_usage_limit_seen(&mut self, _at_ms: i64) {}
    fn current_model_key(&self) -> Option<String> {
        None
    }
    fn select_free_model(&mut self, _provider: &str, _id: &str, _tx: &mut Tx) {}

    fn models(&self) -> &[Model];
    fn load_providers(&mut self, list: &Value);
    fn load_config(&mut self, list: &Value);
    fn load_models(&mut self, list: &Value);
    fn load_agents(&mut self, list: &Value);
    fn reveal_models(&mut self, keys: &[String]);
    fn apply_connected_model(&mut self, key: &str, variant: Option<&str>, scope: Option<&str>, tx: &mut Tx);
    fn on_models_changed(&mut self, tx: &mut Tx) {
        let _ = tx;
    }

    fn picker_reads(&self) -> &PickerReads;
    fn picker_reads_mut(&mut self) -> &mut PickerReads;

    fn before_dialog_open(&mut self) {}
    fn auto_focus_composer(&mut self, tx: &mut Tx) {
        let _ = tx;
    }
    fn open_external(&mut self, url: &str, tx: &mut Tx) -> bool {
        harness_log::open_url(tx, url)
    }
    fn spawn_job(&mut self, job: ConnectJob);
}

fn focused(text: &str) -> TextEdit {
    let mut t = TextEdit::new(text);
    t.focused = true;
    t
}

pub(crate) fn apply_modal(host: &mut dyn ConnectHost, event: ModalEvent, tx: &mut Tx) {
    let effects = host.connect_mut().modal.step(event);
    for effect in effects {
        match effect {
            ModalEffect::OpenOverlay(id) => {
                let return_focus = tx.focused().map(str::to_owned);
                host.on_overlay_opened(id, return_focus);
            }
            ModalEffect::CloseOverlay(id) => host.on_overlay_closed(id),
            ModalEffect::MarkWelcomeSeen => host.mark_chatgpt_welcome_seen(),
            ModalEffect::MarkUsageLimitSeen(at_ms) => host.mark_chatgpt_usage_limit_seen(at_ms),
            ModalEffect::FocusComposer => host.auto_focus_composer(tx),
        }
    }
}

pub fn open(host: &mut dyn ConnectHost, provider: Option<&str>, from_settings: bool, tx: &mut Tx) {
    open_with(host, provider, from_settings, false, tx);
}

pub fn open_accounts(host: &mut dyn ConnectHost, provider: &str, from_settings: bool, tx: &mut Tx) {
    open_with(host, Some(provider), from_settings, true, tx);
}

fn open_with(host: &mut dyn ConnectHost, provider: Option<&str>, from_settings: bool, accounts_step: bool, tx: &mut Tx) {
    tx.instant();
    host.before_dialog_open();
    let server = host.server_key();
    let dir = (!from_settings).then(|| host.active_directory()).filter(|d| !d.is_empty());
    let scope = (!from_settings).then(|| host.picker_scope());
    let auth_host = host.auth_host();
    apply_modal(
        host,
        ModalEvent::OpenDialog(Box::new(Open {
            server,
            dialog: Dialog::default(),
            auth_host,
            dir: dir.clone(),
            scope,
            search: focused(""),
            active: None,
            entry: TextEdit::new(""),
            field: TextEdit::new(""),
            menu: None,
            rename: TextEdit::new(""),
        })),
        tx,
    );
    fresh_inputs(host);
    catalog::sync_catalogs(host, dir);
    if let Some(id) = provider {
        let accounts = accounts_of(host, id);
        connect_event(host, Event::Selected { provider: id.to_owned(), from_picker: accounts_step, accounts }, tx);
    }
}

pub fn activate_account(host: &mut dyn ConnectHost, provider_name: &str, account_id: &str, account_label: &str) {
    run::activate_account(host, provider_name, account_id, account_label);
}

pub fn close(host: &mut dyn ConnectHost, tx: &mut Tx) {
    if !host.connect().is_open() {
        return;
    }
    tx.instant();
    let show_welcome = host.connect().dialog().is_some_and(|o| o.dialog.chatgpt_welcome) && !host.chatgpt_welcome_seen();
    connect_event(host, Event::Disposed, tx);
    apply_modal(host, ModalEvent::CloseDialog { show_welcome }, tx);
}

pub fn preview_step(host: &mut dyn ConnectHost, provider: &str, step: Step) {
    open(host, None, false, &mut Tx::default());
    if let Some(open) = host.connect_mut().dialog_mut() {
        open.dialog = Dialog {
            session: 1,
            provider: Some(Provider { id: provider.into(), accounts: Accounts::default(), step, closed: false }),
            ..Dialog::default()
        };
        let in_models = matches!(open.dialog.provider.as_ref().map(|p| &p.step), Some(Step::Models));
        open.search = if in_models { focused("") } else { TextEdit::new("") };
        open.active = None;
    }
}

pub fn connect_dir(host: &dyn ConnectHost) -> Option<&str> {
    let server = host.server_key();
    host.connect().dialog().filter(|o| o.server == server).and_then(|o| o.dir.as_deref())
}

pub fn accounts_of(host: &dyn ConnectHost, id: &str) -> Accounts {
    let Some(i) = catalog::integration_of(host, connect_dir(host), id) else { return Accounts::default() };
    let list = i.accounts();
    Accounts {
        count: list.len(),
        active: list.first().map(|a| a.id.clone()),
        problem: list.first().is_some_and(|a| a.status.is_some()),
    }
}

pub fn connect_event(host: &mut dyn ConnectHost, event: Event, tx: &mut Tx) {
    let (effects, moved, scope) = {
        let Some(open) = host.connect_mut().dialog_mut() else { return };
        let scope = open.scope.clone();
        let (next, effects) = dialog::transition(&open.dialog, event);
        let moved = steps::inputs_id(&open.dialog) != steps::inputs_id(&next);
        open.dialog = next;
        (effects, moved, scope)
    };
    if moved {
        fresh_inputs(host);
        let in_models = host.connect().dialog().and_then(|o| o.dialog.provider.as_ref()).is_some_and(|p| matches!(p.step, Step::Models));
        if in_models {
            tx.focus("connect-models-search", false);
        } else if host.connect().dialog().is_some_and(|o| o.dialog.provider.is_some()) {
            tx.focus("connect-focus-host", false);
        }
    }
    for effect in effects {
        run::run_effect(host, effect, scope.as_deref(), tx);
    }
}

fn fresh_inputs(host: &mut dyn ConnectHost) {
    let Some(open) = host.connect_mut().dialog_mut() else { return };
    let value = steps::field_default(&open.dialog);
    let in_models = open.dialog.provider.as_ref().is_some_and(|p| matches!(p.step, Step::Models));
    open.field = focused(&value);
    open.entry = focused("");
    if in_models {
        open.search = focused("");
        open.active = None;
    } else {
        open.search.focused = open.dialog.provider.is_none();
    }
    open.menu = None;
}

pub fn catalogs_changed(host: &mut dyn ConnectHost, tx: &mut Tx) {
    let server = host.server_key();
    let Some((id, claude)) = host
        .connect()
        .dialog()
        .filter(|o| o.server == server)
        .and_then(|o| o.dialog.provider.as_ref())
        .map(|p| (p.id.clone(), matches!(p.step, Step::Claude { .. })))
    else {
        return;
    };
    let accounts = accounts_of(host, &id);
    connect_event(host, Event::AccountsSynced(accounts.clone()), tx);
    if claude {
        let models = !connection_models(host, &id).is_empty();
        connect_event(host, Event::ClaudeStatus { problem: accounts.problem, models }, tx);
    }
}

pub fn connection_models(host: &dyn ConnectHost, id: &str) -> Vec<Model> {
    let infos = catalog::provider_infos(host, connect_dir(host)).unwrap_or_default();
    let of = |provider: &str| provider == id || infos.iter().any(|p| p.id == provider && p.integration.as_deref() == Some(id));
    host.models().iter().filter(|m| of(&m.provider)).cloned().collect()
}

pub fn has_models(host: &dyn ConnectHost, provider: &str) -> bool {
    !steps::connection_groups(host, provider).is_empty()
}

pub fn provider_name(host: &dyn ConnectHost, id: &str) -> String {
    let dir = connect_dir(host);
    catalog::integration_of(host, dir, id)
        .map(|i| i.name.clone())
        .or_else(|| catalog::provider_infos(host, dir).and_then(|ps| ps.iter().find(|p| p.id == id).map(|p| p.name.clone())))
        .unwrap_or_else(|| id.to_owned())
}

pub fn key(host: &mut dyn ConnectHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if welcome::key(host, ev, tx) || usage_limit::key(host, ev, tx) || unpaid::key(host, ev, tx) {
        return true;
    }
    let (menu_open, in_picker, in_models) = match host.connect().dialog() {
        Some(open) => (
            open.menu.is_some(),
            open.dialog.provider.is_none(),
            open.dialog.provider.as_ref().is_some_and(|p| matches!(p.step, Step::Models)),
        ),
        None => return false,
    };
    if ev.key == Key::Escape {
        if menu_open {
            tx.instant();
            if let Some(open) = host.connect_mut().dialog_mut() {
                open.menu = None;
            }
            return true;
        }
        close(host, tx);
        return true;
    }
    if in_picker {
        return view::picker_key(host, ev, tx);
    }
    if in_models {
        return steps::models::models_key(host, ev, tx);
    }
    false
}