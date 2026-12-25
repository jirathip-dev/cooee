use cooee_proto::Clock;

/// The time on this device: now, and its offset from UTC in minutes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct DeviceClock {
    pub now_ms: u64,
    pub offset_min: i32,
}

impl From<DeviceClock> for Clock {
    fn from(c: DeviceClock) -> Self {
        Self {
            now_ms: c.now_ms,
            offset_min: c.offset_min,
        }
    }
}

/// A chat row's time: `now`, `9:12` today, `Tue` this week, then `12 Dec`.
#[uniffi::export]
#[must_use]
pub fn row_time(at: u64, clock: DeviceClock) -> String {
    Clock::from(clock).row(at)
}

/// The line over the message sent at `at`, when one is due after `before`: `Today 9:38`.
#[uniffi::export]
#[must_use]
pub fn day_line(before: Option<u64>, at: u64, clock: DeviceClock) -> Option<String> {
    let clock = Clock::from(clock);
    let due = before.is_none_or(|before| clock.breaks(before, at));
    due.then(|| clock.divider(at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_line_shows_first_and_after_an_hour() {
        let clock = DeviceClock {
            now_ms: 36_000_000,
            offset_min: 0,
        };
        assert_eq!(day_line(None, 34_680_000, clock).unwrap(), "Today 9:38");
        assert_eq!(day_line(Some(34_680_000), 34_690_000, clock), None);
        assert_eq!(row_time(34_680_000, clock), "9:38");
    }
}
