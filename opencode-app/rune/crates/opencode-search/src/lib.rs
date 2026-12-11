
#![forbid(unsafe_code)]

mod arena;
pub mod file_rank;
mod fold;
pub mod fulltext;
pub mod fuzzysort;
pub mod model_search;
pub mod path_index;
pub mod query;
mod slab;
pub mod tokenizer;

pub use arena::{SUBSTRING, SearchArena};
pub use fold::{Folded, SearchFold};
pub use slab::{SlabFind, SlabMatch};