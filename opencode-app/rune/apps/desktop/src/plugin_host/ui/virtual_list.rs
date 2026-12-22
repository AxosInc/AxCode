
use opencode_kernel::Slot;

use crate::App;

#[derive(Default)]
pub struct VirtualListScroll;

pub(crate) static VIRTUAL_LIST_SCROLL: Slot<VirtualListScroll> = Slot::new();

pub fn clear_plugin(_app: &mut App, _plugin: &str) {}