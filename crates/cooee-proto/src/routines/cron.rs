use serde::{Deserialize, Serialize};

const DAY: i64 = 1440;
const NAMES: [&str; 5] = ["minute", "hour", "day-of-month", "month", "day-of-week"];
const RANGES: [(u8, u8); 5] = [(0, 59), (0, 23), (1, 31), (1, 12), (0, 7)];
const DAYS: [&str; 7] = [
    "Sundays",
    "Mondays",
    "Tuesdays",
    "Wednesdays",
    "Thursdays",
    "Fridays",
    "Saturdays",
];

/// Five-field cron in the Mac's local time: minute hour day-of-month month day-of-week; `*`, `n`, `a-b`, `*/s`, `a-b/s` and comma lists; day-of-week 0–7 (0 and 7 Sunday); day-of-month and day-of-week both set: either matches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Schedule {
    text: String,
    fields: [u64; 5],
    either_day: bool,
}

impl Schedule {
    /// The schedule `text` says.
    pub fn parse(text: &str) -> Result<Self, String> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let bad = |why: String| format!("BAD_SCHEDULE: {text:?} {why}");
        let Ok(five) = <[&str; 5]>::try_from(words.as_slice()) else {
            return Err(bad(
                "isn't 5 fields: minute hour day-of-month month day-of-week".to_owned(),
            ));
        };
        let mut fields = [0; 5];
        for ((f, w), (range, name)) in fields
            .iter_mut()
            .zip(five)
            .zip(RANGES.into_iter().zip(NAMES))
        {
            *f = field(w, range).ok_or_else(|| bad(format!("has a bad {name}")))?;
        }
        let [_, _, dom, _, dow] = five;
        if (fields[4] >> 7) & 1 == 1 {
            fields[4] = (fields[4] | 1) & !(1 << 7);
        }
        let s = Self {
            text: words.join(" "),
            fields,
            either_day: !dom.starts_with('*') && !dow.starts_with('*'),
        };
        let times = s.times();
        let wrap = times.first().map_or(DAY, |f| f + DAY) - times.last().copied().unwrap_or(0);
        let gap = times
            .iter()
            .zip(times.iter().skip(1))
            .map(|(a, b)| b - a)
            .fold(wrap, i64::min);
        if gap < 15 {
            return Err(bad("runs more often than every 15 minutes".to_owned()));
        }
        if !(0..146_097).any(|day| s.on(day)) {
            return Err(bad("never runs: no such date".to_owned()));
        }
        Ok(s)
    }

    /// The newest due time at or before `now` (ms), in UTC offset `offset_min`; None in the year before it.
    #[must_use]
    pub fn latest(&self, now: u64, offset_min: i32) -> Option<u64> {
        let offset = i64::from(offset_min);
        let local = i64::try_from(now / 60_000).ok()? + offset;
        let (today, minute) = (local.div_euclid(DAY), local.rem_euclid(DAY));
        let times = self.times();
        (0..=366).find_map(|back| {
            let day = today - back;
            let until = if back == 0 { minute } else { DAY - 1 };
            let t = times
                .iter()
                .rev()
                .find(|t| **t <= until)
                .filter(|_| self.on(day))?;
            let at = (day * DAY + t - offset).checked_mul(60_000)?;
            u64::try_from(at).ok()
        })
    }

    /// The first due time after `now` (ms), in UTC offset `offset_min`; None when it is over a year away.
    #[must_use]
    pub fn next(&self, now: u64, offset_min: i32) -> Option<u64> {
        let offset = i64::from(offset_min);
        let local = i64::try_from(now / 60_000).ok()? + offset;
        let (today, minute) = (local.div_euclid(DAY), local.rem_euclid(DAY));
        let times = self.times();
        (0..=366).find_map(|ahead| {
            let day = today + ahead;
            let from = if ahead == 0 { minute } else { -1 };
            let t = times.iter().find(|t| **t > from).filter(|_| self.on(day))?;
            let at = (day * DAY + t - offset).checked_mul(60_000)?;
            u64::try_from(at).ok()
        })
    }

    /// In words: "Mondays 09:00", "every day 18:30", else the cron text.
    #[must_use]
    pub fn describe(&self) -> String {
        let w: Vec<&str> = self.text.split(' ').collect();
        let Ok([m, h, dom, mon, dow]) = <[&str; 5]>::try_from(w.as_slice()) else {
            return self.text.clone();
        };
        let (Ok(m), Ok(h)) = (m.parse::<u8>(), h.parse::<u8>()) else {
            return self.text.clone();
        };
        let day = dow.parse::<usize>().ok().and_then(|d| DAYS.get(d % 7));
        match (dom, mon, dow, day) {
            ("*", "*", "*", _) => format!("every day {h:02}:{m:02}"),
            ("*", "*", _, Some(d)) => format!("{d} {h:02}:{m:02}"),
            _ => self.text.clone(),
        }
    }

    fn has(&self, f: usize, n: i64) -> bool {
        self.fields.get(f).is_some_and(|b| (b >> n) & 1 == 1)
    }

    fn times(&self) -> Vec<i64> {
        let hours = (0..24).filter(|h| self.has(1, *h));
        hours
            .flat_map(|h| (0..60).filter(|m| self.has(0, *m)).map(move |m| h * 60 + m))
            .collect()
    }

    fn on(&self, day: i64) -> bool {
        let (_, month, date) = civil(day);
        let (d, w) = (self.has(2, date), self.has(4, (day + 4).rem_euclid(7)));
        self.has(3, month) && if self.either_day { d || w } else { d && w }
    }
}

impl TryFrom<String> for Schedule {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        Self::parse(&text)
    }
}

impl From<Schedule> for String {
    fn from(s: Schedule) -> Self {
        s.text
    }
}

fn field(word: &str, (lo, hi): (u8, u8)) -> Option<u64> {
    let mut bits = 0;
    for item in word.split(',') {
        let (range, step) = match item.split_once('/') {
            Some((r, s)) => (r, Some(s.parse::<u8>().ok().filter(|s| *s > 0)?)),
            None => (item, None),
        };
        let (a, b) = match range.split_once('-') {
            _ if range == "*" => (lo, hi),
            Some((a, b)) => (a.parse().ok()?, b.parse().ok()?),
            None => range
                .parse()
                .ok()
                .map(|n| (n, if step.is_some() { hi } else { n }))?,
        };
        if a < lo || b > hi || a > b {
            return None;
        }
        bits |= (a..=b)
            .step_by(step.unwrap_or(1).into())
            .fold(0, |m, n| m | (1 << n));
    }
    Some(bits)
}

fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        yoe + era * 400 + i64::from(month <= 2),
        month,
        doy - (153 * mp + 2) / 5 + 1,
    )
}

/// Time `at` (ms) in UTC offset `offset_min` as `YYYY-MM-DD HH:MM`.
#[must_use]
pub fn local(at: u64, offset_min: i32) -> String {
    let m = i64::try_from(at / 60_000).unwrap_or(0) + i64::from(offset_min);
    let ((y, mo, d), t) = (civil(m.div_euclid(DAY)), m.rem_euclid(DAY));
    format!("{y:04}-{mo:02}-{d:02} {:02}:{:02}", t / 60, t % 60)
}

#[must_use]
pub fn parse_local(text: &str, offset_min: i32) -> Option<u64> {
    let (date, time) = text.split_once(' ')?;
    let mut d = date.splitn(3, '-').map(str::parse::<i64>);
    let (y, mo, d) = (d.next()?.ok()?, d.next()?.ok()?, d.next()?.ok()?);
    let (h, m) = time.split_once(':')?;
    let (h, m) = (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?);
    let fits = (0..=9999).contains(&y)
        && (1..=12).contains(&mo)
        && (1..=31).contains(&d)
        && (0..24).contains(&h)
        && (0..60).contains(&m);
    if !fits {
        return None;
    }
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((mo + 9) % 12) + 2) / 5 + d - 1;
    let day = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    let at = u64::try_from((day * DAY + h * 60 + m - i64::from(offset_min)) * 60_000).ok()?;
    (local(at, offset_min) == text).then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000;
    const MON: u64 = 1_731_283_200_000;

    #[test]
    fn latest_is_the_newest_due_time_in_local_time() {
        let s = Schedule::parse("0 9 * * 1").unwrap();
        assert_eq!(s.describe(), "Mondays 09:00");
        let nine = MON + 2 * 60 * MIN;
        assert_eq!(s.latest(nine, 420), Some(nine));
        assert_eq!(s.latest(nine + 3 * MIN, 420), Some(nine));
        assert_eq!(s.latest(nine - MIN, 420), Some(nine - 7 * 1440 * MIN));
        assert_eq!(local(nine, 420), "2024-11-11 09:00");
        assert_eq!(local(nine, 0), "2024-11-11 02:00");
        assert_eq!(parse_local("2024-11-11 09:00", 420), Some(nine));
        assert_eq!(
            parse_local("2024-03-01 00:00", 0).map(|at| local(at, 0)),
            Some("2024-03-01 00:00".to_owned())
        );
        for bad in [
            "2024-02-30 09:00",
            "2024-11-11 9:00",
            "2024-11-11 24:00",
            "tomorrow",
        ] {
            assert_eq!(parse_local(bad, 0), None, "{bad}");
        }
        let daily = Schedule::parse("30 18 * * *").unwrap();
        assert_eq!(daily.describe(), "every day 18:30");
        assert_eq!(daily.latest(MON, 0), Some(MON - 330 * MIN));
    }

    #[test]
    fn next_is_the_first_due_time_still_to_come() {
        let s = Schedule::parse("0 9 * * 1").unwrap();
        let nine = MON + 2 * 60 * MIN;
        assert_eq!(s.next(nine - MIN, 420), Some(nine));
        assert_eq!(s.next(nine, 420), Some(nine + 7 * 1440 * MIN));
        let never = Schedule::parse("0 0 29 2 *").unwrap();
        assert_eq!(never.next(MON, 0), None);
    }

    #[test]
    fn day_of_month_and_day_of_week_both_set_match_either() {
        let s = Schedule::parse("0 0 1 * 5").unwrap();
        assert_eq!(s.latest(MON, 0), Some(MON - 3 * 1440 * MIN));
        let first = Schedule::parse("0 0 1 * *").unwrap();
        assert_eq!(first.latest(MON, 0), Some(MON - 10 * 1440 * MIN));
        let sunday = Schedule::parse("0 0 * * 7").unwrap();
        assert_eq!(sunday.latest(MON, 0), Some(MON - 1440 * MIN));
    }

    #[test]
    fn steps_ranges_and_the_fifteen_minute_floor() {
        assert!(Schedule::parse("*/15 9-17 * * 1-5").is_ok());
        assert!(Schedule::parse("0,30 * * * *").is_ok());
        for bad in [
            "*/5 * * * *",
            "0,10 9 * * *",
            "5,55 0,23 * * *",
            "* 9 * * *",
            "0 9 * *",
            "60 9 * * *",
            "0 9 * * mon",
            "0 9 0 * *",
            "0 9 * * */0",
        ] {
            let e = Schedule::parse(bad).unwrap_err();
            assert!(e.starts_with("BAD_SCHEDULE: "), "{bad}: {e}");
        }
        assert!(
            Schedule::parse("*/5 * * * *")
                .unwrap_err()
                .ends_with("runs more often than every 15 minutes")
        );
        assert!(Schedule::parse("0 0 29 2 *").is_ok());
        assert_eq!(
            field("9/1", (0, 23)),
            Some((9..=23).fold(0, |m, n| m | (1 << n)))
        );
        assert_eq!(field("9", (0, 23)), Some(1 << 9));
        for never in ["0 0 30 2 *", "0 0 31 4,6 *", "0 0 30,31 2 *"] {
            let e = Schedule::parse(never).unwrap_err();
            assert!(e.ends_with("never runs: no such date"), "{never}: {e}");
        }
        let s: Schedule = serde_json::from_str("\"0  9 * * 1\"").unwrap();
        assert_eq!(serde_json::to_string(&s).unwrap(), "\"0 9 * * 1\"");
    }

    #[test]
    fn a_huge_year_or_time_is_none_not_an_overflow() {
        assert_eq!(parse_local("999999999999999-01-01 00:00", 0), None);
        assert_eq!(parse_local("2024-99999999999999999-01 00:00", 0), None);
        assert_eq!(parse_local("2024-01-01 99999999999999999:00", 0), None);
        assert_eq!(
            parse_local("2024-11-11 09:00", 420),
            Some(MON + 2 * 60 * MIN)
        );
        let s = Schedule::parse("0 9 * * *").unwrap();
        assert_eq!(s.latest(u64::MAX, 0), None);
    }
}
