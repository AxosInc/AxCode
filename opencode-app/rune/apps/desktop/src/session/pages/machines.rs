
pub use opencode_runtime::machines::pages::{
    BRIDGE, Bridge, BridgeEffect, BridgeEvent, HOLD, Histories, History, HistoryEffect, HistoryEvent, Key, LATEST, OpenEvent, Stall,
};

pub type Opening = opencode_runtime::machines::pages::Opening<crate::Route>;