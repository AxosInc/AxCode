
#![forbid(unsafe_code)]

pub mod line_comments;
pub mod quote;

pub use line_comments::{LineComments, LineCommentsHost, Range, Spot, Surface};
pub use quote::{FollowUp, OUTLINE_QUOTE, Pending, QuoteHost, Quotes, SendResult};