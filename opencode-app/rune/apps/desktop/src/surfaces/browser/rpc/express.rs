
use std::sync::mpsc::Receiver;

use opencode_kernel::Slot;
use opencode_kit::browser_rpc::CONTROL_EVENT;
use opencode_kit::client::Incoming;

use crate::App;
use crate::windows::peer;

static EXPRESS: Slot<Express> = Slot::new();

#[derive(Default)]
struct Express {
    sub: Option<(String, Receiver<Incoming>)>,
}

pub fn poll(s: &mut App) {
    let current = peer::base(s).map(str::to_owned);
    let st = s.kernel.slots.get_or_default(&EXPRESS);
    if st.sub.as_ref().map(|(base, _)| base) != current.as_ref() {
        st.sub = None;
    }
    let Some((_, rx)) = &st.sub else {
        let sub = s.workspace_panes.browser.host.message_waker().and_then(|wake| peer::subscribe_to(s, CONTROL_EVENT, wake));
        s.kernel.slots.get_or_default(&EXPRESS).sub = sub;
        return;
    };
    let frames: Vec<serde_json::Value> = rx
        .try_iter()
        .filter_map(|m| match m {
            Incoming::Event { data, .. } if matches!(data["type"].as_str(), Some("command" | "cancel")) => Some(data),
            _ => None,
        })
        .collect();
    let key = crate::servers::runtime::active(s).clone();
    for data in &frames {
        super::on_control_event(s, &key, data);
    }
}