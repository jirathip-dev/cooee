use cooee_proto::routines::local;

const DAY: u64 = 86_400_000;
const WEEKDAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The time now, and how far this computer's clock is from UTC.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Clock {
    pub now_ms: u64,
    pub offset_min: i32,
}

impl Clock {
    #[cfg(any(target_os = "macos", test))]
    #[must_use]
    pub(crate) fn read_offset() -> Option<i32> {
        let out = std::process::Command::new("/bin/date")
            .arg("+%z")
            .output()
            .ok()?;
        offset(String::from_utf8(out.stdout).ok()?.trim())
    }

    /// A sidebar row's time: `now`, `9:12` today, `Tue` this week, then `12 Dec`.
    #[must_use]
    pub fn row(self, at: u64) -> String {
        match (self.now_ms.saturating_sub(at), self.days_ago(at)) {
            (0..60_000, _) => "now".to_owned(),
            (_, 0) => self.time(at),
            (_, 1..7) => self.weekday(at).to_owned(),
            _ => self.date(at),
        }
    }

    /// The line over a run of messages: `Today 9:38`, `Yesterday 9:38`, `Tue 9:38`, then `12 Dec 9:38`.
    #[must_use]
    pub fn divider(self, at: u64) -> String {
        let day = match self.days_ago(at) {
            0 => "Today".to_owned(),
            1 => "Yesterday".to_owned(),
            2..7 => self.weekday(at).to_owned(),
            _ => self.date(at),
        };
        format!("{day} {}", self.time(at))
    }

    #[must_use]
    pub(crate) fn breaks(self, before: u64, at: u64) -> bool {
        at.saturating_sub(before) >= 3_600_000 || self.day(before) != self.day(at)
    }

    fn day(self, at: u64) -> u64 {
        at.saturating_add_signed(i64::from(self.offset_min) * 60_000) / DAY
    }

    fn days_ago(self, at: u64) -> u64 {
        self.day(self.now_ms).saturating_sub(self.day(at))
    }

    fn weekday(self, at: u64) -> &'static str {
        let index = usize::try_from(self.day(at) % 7).unwrap_or(0);
        WEEKDAYS.get(index).copied().unwrap_or_default()
    }

    fn time(self, at: u64) -> String {
        let text = local(at, self.offset_min);
        let time = text.split_once(' ').map_or("", |(_, time)| time);
        time.strip_prefix('0').unwrap_or(time).to_owned()
    }

    fn date(self, at: u64) -> String {
        let text = local(at, self.offset_min);
        let mut parts = text.split(['-', ' ']).skip(1);
        let month = parts.next().and_then(|m| m.parse::<usize>().ok());
        let day = parts.next().unwrap_or_default().trim_start_matches('0');
        let month = month.and_then(|m| MONTHS.get(m.checked_sub(1)?));
        format!("{day} {}", month.copied().unwrap_or_default())
    }
}

#[cfg(any(target_os = "macos", test))]
fn offset(text: &str) -> Option<i32> {
    let number: i32 = text.parse().ok()?;
    (text.len() == 5).then_some(number / 100 * 60 + number % 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: u64 = 3_600_000;
    const FRI: u64 = 1_798_160_400_000;

    #[test]
    fn times_shorten_as_they_get_older() {
        let clock = Clock {
            now_ms: FRI + 9 * HOUR,
            offset_min: 0,
        };
        assert_eq!(clock.row(clock.now_ms - 5_000), "now");
        assert_eq!(clock.divider(clock.now_ms), "Today 10:00");
        assert_eq!(clock.row(FRI + HOUR), "2:00");
        assert_eq!(clock.divider(FRI - 2 * HOUR), "Yesterday 23:00");
        assert_eq!(clock.row(FRI - 3 * DAY), "Tue");
        assert_eq!(clock.row(FRI - 20 * DAY), "5 Dec");
    }

    #[test]
    fn the_day_turns_at_local_midnight() {
        let clock = Clock {
            now_ms: FRI + 16 * HOUR,
            offset_min: 420,
        };
        assert_eq!(clock.divider(FRI + 15 * HOUR), "Yesterday 23:00");
        assert!(clock.breaks(FRI + 15 * HOUR + HOUR / 2, FRI + 16 * HOUR));
        assert!(!clock.breaks(FRI, FRI + HOUR / 2));
        assert!(clock.breaks(FRI, FRI + HOUR));
    }

    #[test]
    fn offsets_read_as_minutes() {
        assert_eq!(offset("+0700"), Some(420));
        assert_eq!(offset("-0330"), Some(-210));
        assert_eq!(offset("UTC"), None);
    }
}
