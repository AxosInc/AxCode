
use std::time::Duration;

pub const AFTER: Duration = Duration::from_secs(1);

pub fn quiet_for() -> Duration {
    static FIRST: std::sync::OnceLock<rune::time::Instant> = std::sync::OnceLock::new();
    let first = *FIRST.get_or_init(rune::time::Instant::now);
    rune::last_input().unwrap_or(first).elapsed()
}