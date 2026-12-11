
use opencode_kit::model::Pending;
use rune::Tx;

pub trait AutoAcceptHost: opencode_kernel::AppEnv + opencode_kernel::AppFeedback {
    fn auto_accept_default(&self) -> bool;
    fn project_auto_accept(&self, project_id: &str) -> Option<bool>;
    fn set_auto_accept_default(&mut self, on: bool);
    fn set_project_auto_accept_override(&mut self, project_id: &str, on: Option<bool>);

    fn project_id_for_session(&self, session_id: &str) -> Option<&str>;

    fn pending(&self) -> &[Pending];
    fn reply_permission(&mut self, id: &str, decision: &str);
}

pub fn set_auto_accept(host: &mut dyn AutoAcceptHost, on: bool) {
    host.set_auto_accept_default(on);
    answer_auto_accepted(host);
}

pub fn set_project_auto_accept(host: &mut dyn AutoAcceptHost, project: &str, on: Option<bool>) {
    host.set_project_auto_accept_override(project, on);
    answer_auto_accepted(host);
}

pub fn auto_accepts(host: &dyn AutoAcceptHost, session: &str) -> bool {
    host.project_id_for_session(session)
        .and_then(|id| host.project_auto_accept(id))
        .unwrap_or_else(|| host.auto_accept_default())
}

pub fn auto_accept_project(host: &dyn AutoAcceptHost) -> Option<String> {
    let id = host.active_session_id()?;
    host.project_id_for_session(id).map(str::to_owned)
}

pub fn auto_accepting(host: &dyn AutoAcceptHost) -> bool {
    match auto_accept_project(host) {
        Some(p) => host.project_auto_accept(&p).unwrap_or_else(|| host.auto_accept_default()),
        None => host.auto_accept_default(),
    }
}

pub fn toggle_auto_accept(host: &mut dyn AutoAcceptHost, tx: &mut Tx) {
    use opencode_i18n::t;
    tx.instant();
    let project = auto_accept_project(host);
    let active = !auto_accepting(host);
    let default = host.auto_accept_default();
    match &project {
        None => set_auto_accept(host, active),
        Some(p) => set_project_auto_accept(host, p, (active != default).then_some(active)),
    }
    let (title, description) = match (active, project.is_some()) {
        (false, _) => (t!("toast.permissions.autoaccept.off.title"), t!("toast.permissions.autoaccept.off.description")),
        (true, true) => (t!("toast.permissions.autoaccept.project.title"), t!("toast.permissions.autoaccept.project.description")),
        (true, false) => (t!("toast.permissions.autoaccept.on.title"), t!("toast.permissions.autoaccept.on.description")),
    };
    host.toast_say(title.to_owned(), description.to_owned());
}

pub fn auto_answer(host: &mut dyn AutoAcceptHost, id: &str) {
    let ro: &dyn AutoAcceptHost = &*host;
    let covered = ro.pending().iter().any(|p| {
        matches!(p, Pending::Permission { id: pid, session, required: false, .. } if pid == id && auto_accepts(ro, session))
    });
    if covered {
        host.reply_permission(id, "once");
    }
}

fn answer_auto_accepted(host: &mut dyn AutoAcceptHost) {
    let ro: &dyn AutoAcceptHost = &*host;
    let open: Vec<String> = ro
        .pending()
        .iter()
        .filter_map(|p| match p {
            Pending::Permission { id, session, required: false, .. } if auto_accepts(ro, session) => Some(id.clone()),
            _ => None,
        })
        .collect();
    for id in open {
        host.reply_permission(&id, "once");
    }
}