
mod product;
#[cfg(feature = "resources")]
pub mod resources;
#[cfg(target_os = "windows")]
mod win;

pub use product::{AXCODE_EXE, EXE, HOMEPAGE, OPENCODE_SCHEME, PUBLISHER, Product, default_name, side_by_side};
#[cfg(target_os = "windows")]
pub use win::{Identity, RECEIPT, close_running, has_receipt, installed_by_setup, write_receipt, default_root, installed_root, other_installs, refresh, register, remove_dir, repair_scheme, running_under, settle_identity, unregister};
#[cfg(target_os = "windows")]
pub use win::folders::{documents, downloads, local_app_data, protected_folders, roaming_app_data};