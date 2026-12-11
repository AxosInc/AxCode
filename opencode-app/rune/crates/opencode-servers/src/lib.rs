
#![forbid(unsafe_code)]

pub mod controllers;
pub mod health;
pub mod home;
pub mod home_load;
pub mod migration;
pub mod plugin_server;
pub mod registry;
pub mod resolution;
pub mod settings;
pub mod sidecar;
pub mod tab_load;
pub mod tabs;

pub use opencode_kit::servers::{HttpBase, ProbeResult, Route, ServerKey, ServerScope, TabKey};
pub use registry::{Credentials, ServerConn};