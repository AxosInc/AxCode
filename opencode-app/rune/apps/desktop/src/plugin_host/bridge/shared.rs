
use std::cell::RefCell;

#[derive(Default)]
pub struct Shared {
    pub facts: Facts,
    pub images: RefCell<crate::plugin_host::images::Images>,
    pub videos: RefCell<opencode_plugin_runtime::video::Videos>,
    pub audio: RefCell<opencode_plugin_runtime::audio::Audio>,
}

#[derive(Default)]
pub struct Facts {
    pub server_version: Option<String>,
    pub health: std::collections::HashMap<String, String>,
}