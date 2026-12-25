use crate::routines::local;

const DAY: u64 = 86_400_000;
const WEEKDAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
const DAYS: [&str; 7] = [
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The time now, and how far this device's clock is from UTC.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Clock {
    pub now_ms: u64,
    pub offset_min: i32,
}

impl Clock {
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

    /// A time still to come: `today at 18:00`, `tomorrow at 7:30`, `Tue at 7:30`, then `12 Dec at 7:30`.
    #[must_use]
    pub fn ahead(self, at: u64) -> String {
        let day = match self.day(at).saturating_sub(self.day(self.now_ms)) {
            0 => "today".to_owned(),
            1 => "tomorrow".to_owned(),
            2..7 => self.weekday(at).to_owned(),
            _ => self.date(at),
        };
        format!("{day} at {}", self.time(at))
    }

    /// The day in a sentence: `today`, `yesterday`, `on Monday`, `last week`, then `on 12 Dec`.
    #[must_use]
    pub fn on(self, at: u64) -> String {
        match self.days_ago(at) {
            0 => "today".to_owned(),
            1 => "yesterday".to_owned(),
            2..7 => format!("on {}", self.named(at, DAYS)),
            7..14 => "last week".to_owned(),
            _ => format!("on {}", self.date(at)),
        }
    }

    /// Whether a line is due between messages: an hour passed, or the day turned.
    #[must_use]
    pub fn breaks(self, before: u64, at: u64) -> bool {
        at.saturating_sub(before) >= 3_600_000 || self.day(before) != self.day(at)
    }

    fn day(self, at: u64) -> u64 {
        at.saturating_add_signed(i64::from(self.offset_min) * 60_000) / DAY
    }

    fn days_ago(self, at: u64) -> u64 {
        self.day(self.now_ms).saturating_sub(self.day(at))
    }

    fn weekday(self, at: u64) -> &'static str {
        self.named(at, WEEKDAYS)
    }

    fn named(self, at: u64, days: [&'static str; 7]) -> &'static str {
        let index = usize::try_from(self.day(at) % 7).unwrap_or(0);
        days.get(index).copied().unwrap_or_default()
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
        assert_eq!(clock.ahead(FRI + 17 * HOUR), "today at 18:00");
        assert_eq!(clock.ahead(FRI + 30 * HOUR), "tomorrow at 7:00");
        assert_eq!(clock.ahead(FRI + 4 * DAY), "Tue at 1:00");
        assert_eq!(clock.ahead(FRI + 7 * DAY), "1 Jan at 1:00");
    }

    #[test]
    fn a_day_in_a_sentence_is_named_until_it_is_two_weeks_old() {
        let clock = Clock {
            now_ms: FRI + 9 * HOUR,
            offset_min: 0,
        };
        let said = [0, 1, 4, 6, 7, 13, 14, 20].map(|days| clock.on(FRI - days * DAY));
        assert_eq!(
            said,
            [
                "today",
                "yesterday",
                "on Monday",
                "on Saturday",
                "last week",
                "last week",
                "on 11 Dec",
                "on 5 Dec"
            ]
        );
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
}
