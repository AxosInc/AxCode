
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use rune_psychoscript::{JsFn, JsVal};

pub use opencode_plugin_runtime::contribs::{Contrib, Contribs, Kind};
pub use opencode_plugin_runtime::js::Resource;

use crate::plugin_host::cx::Dep;

pub struct Half {
    pub id: Rc<str>,
    pub kind: Kind,
    pub tier: crate::plugin_host::Tier,
    pub token: Rc<()>,
    pub owns_redraw: bool,
    pub made: RefCell<Option<(u64, Contribs)>>,
    pub adopted_vm: Cell<Option<u64>>,
    pub contribs: RefCell<Contribs>,
    pub signals: RefCell<BTreeMap<(u64, String), JsVal>>,
    pub events: RefCell<Vec<(u64, String, Option<String>, JsVal)>>,
    pub fire: RefCell<HashMap<u64, JsFn>>,
    pub hot_save: RefCell<Option<JsFn>>,
    pub hot_load: RefCell<Option<JsFn>>,
    pub editors_made: Cell<usize>,
    pub resources: RefCell<HashMap<String, Resource>>,
    pub resource_attempt: Cell<u64>,
    pub resource_generation: Cell<i64>,
    pub reads: RefCell<HashMap<String, Vec<Dep>>>,
    pub catalogs: Rc<RefCell<crate::plugin_host::Catalogs>>,
    pub procs: Rc<opencode_plugin_runtime::process::service::Procs>,
    pub sockets: Rc<opencode_plugin_runtime::websocket::WebSockets>,
    pub watchers: Rc<opencode_plugin_runtime::watcher::Watchers>,
    pub bytes_stash: opencode_plugin_runtime::bytes::ByteStash,
    pub host_window_closed_seq: Cell<u64>,
    pub workspace_removed_seq: Cell<u64>,
    pub held: RefCell<Vec<(u64, crate::plugin_host::services::Held)>>,
    pub epoch: Cell<u64>,
    pub seen: RefCell<HashMap<String, u64>>,
    pub(crate) sessions_read: Cell<Option<crate::plugin_host::services::SessionInputs>>,
    pub failed: RefCell<std::collections::HashSet<String>>,
    pub empty: RefCell<std::collections::HashSet<String>>,
}

impl Half {
    pub fn new(id: &str, kind: Kind, tier: crate::plugin_host::Tier) -> Rc<Half> {
        Rc::new(Half {
            id: id.into(),
            kind,
            tier,
            token: Rc::new(()),
            owns_redraw: super::redraw::explicit(tier, id),
            made: RefCell::default(),
            adopted_vm: Cell::new(None),
            contribs: RefCell::default(),
            signals: RefCell::default(),
            events: RefCell::default(),
            fire: RefCell::default(),
            hot_save: RefCell::default(),
            hot_load: RefCell::default(),
            editors_made: Cell::new(0),
            resources: RefCell::default(),
            resource_attempt: Cell::new(0),
            resource_generation: Cell::new(0),
            reads: RefCell::default(),
            catalogs: Rc::default(),
            procs: Rc::default(),
            sockets: Rc::default(),
            watchers: Rc::default(),
            bytes_stash: opencode_plugin_runtime::bytes::ByteStash::default(),
            host_window_closed_seq: Cell::new(crate::plugin_host::services::app_meta::host_window_closed_seq()),
            workspace_removed_seq: Cell::new(crate::plugin_host::services::app_meta::workspace_removed_seq()),
            held: RefCell::default(),
            epoch: Cell::new(0),
            seen: RefCell::default(),
            sessions_read: Cell::default(),
            failed: RefCell::default(),
            empty: RefCell::default(),
        })
    }

    pub fn is_builtin(&self, id: &str) -> bool {
        self.tier == crate::plugin_host::Tier::Bundled && &*self.id == id
    }

    pub fn adopt(&self, vm: Option<u64>) -> bool {
        let made = self.made.borrow_mut().take();
        match (made, vm) {
            (Some((made_by, contribs)), Some(vm)) if made_by == vm => {
                self.adopted_vm.set(Some(vm));
                *self.contribs.borrow_mut() = contribs;
                self.signals.borrow_mut().retain(|(v, _), _| *v == vm);
                self.events.borrow_mut().retain(|(v, _, _, _)| *v == vm);
                self.fire.borrow_mut().retain(|v, _| *v == vm);
                self.hot_save.borrow_mut().take_if(|f| f.vm_id() != vm);
                self.hot_load.borrow_mut().take_if(|f| f.vm_id() != vm);
                self.resources.borrow_mut().values_mut().for_each(|r| r.value = None);
                self.reads.borrow_mut().clear();
                self.failed.borrow_mut().clear();
                self.empty.borrow_mut().clear();
                self.epoch.set(self.epoch.get() + 1);
                true
            }
            _ => false,
        }
    }
}