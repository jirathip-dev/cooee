use std::{
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// The wall clock's time now.
#[must_use]
pub fn now() -> SystemTime {
    SystemTime::now()
}

/// The monotonic clock's instant now.
#[must_use]
pub fn instant() -> Instant {
    Instant::now()
}

/// Blocks this thread for `d`.
pub fn sleep(d: Duration) {
    thread::sleep(d);
}

/// Unix seconds now.
#[must_use]
pub fn unix_now() -> u64 {
    now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Unix milliseconds now.
#[must_use]
pub fn unix_ms() -> u64 {
    now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// How long before `now` unix second `t` was: `just now`, `12 min ago`, `3 h ago`, `2 d ago`.
#[must_use]
pub fn ago(now: u64, t: u64) -> String {
    const DAY: u64 = 86_400;
    match now.saturating_sub(t) {
        0..60 => "just now".to_owned(),
        s @ 60..3600 => format!("{} min ago", s / 60),
        s @ 3600..DAY => format!("{} h ago", s / 3600),
        s => format!("{} d ago", s / DAY),
    }
}
