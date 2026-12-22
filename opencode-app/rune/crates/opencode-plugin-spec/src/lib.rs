
#![forbid(unsafe_code)]

mod color;
mod generated;
pub mod lenient;
mod macros;
mod props;
mod version;

pub use color::ColorSpec;
pub use generated::*;
pub use macros::Record;
pub use props::{PropSpec, PropType, PropsSpec};
pub use version::{Compat, ContractVersion};

pub const AUTHOR_FILES: &[(&str, &str)] = &[
    ("tsconfig.json", include_str!("../../../plugins/tsconfig.json")),
    ("opencode.d.ts", include_str!("../../../plugins/opencode.d.ts")),
    ("types/ui.d.ts", include_str!("../../../plugins/types/ui.d.ts")),
    ("types/plugin.d.ts", include_str!("../../../plugins/types/plugin.d.ts")),
    ("plugin.schema.json", include_str!("../../../plugins/plugin.schema.json")),
];