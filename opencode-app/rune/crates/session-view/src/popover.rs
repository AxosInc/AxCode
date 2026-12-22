
pub use opencode_ui::popover::*;

pub fn scrim<S: crate::TimelineHost>(key: impl Into<String>, close: impl Fn(&mut S, &mut rune::Tx) + 'static) -> rune::El {
    opencode_ui::popover::scrim_with(key, |s: &S| s.knobs(), close)
}