use super::{Schedule, local};
use crate::api::{Happening, Repeat, RoutineDraft, Weekday};

impl Repeat {
    /// Every choice, as the sheet offers them; `Custom` only for a routine that has it already.
    pub const ALL: [Self; 5] = [
        Self::EveryDay,
        Self::Weekly,
        Self::EveryFewHours,
        Self::Once,
        Self::Custom,
    ];

    /// Its name in the sheet.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::EveryDay => "Every day",
            Self::Weekly => "Weekly",
            Self::EveryFewHours => "Every few hours",
            Self::Once => "Once",
            Self::Custom => "Custom",
        }
    }
}

impl Weekday {
    /// The week, Monday first.
    pub const ALL: [Self; 7] = [
        Self::Mon,
        Self::Tue,
        Self::Wed,
        Self::Thu,
        Self::Fri,
        Self::Sat,
        Self::Sun,
    ];

    /// Its short name.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Mon => "Mon",
            Self::Tue => "Tue",
            Self::Wed => "Wed",
            Self::Thu => "Thu",
            Self::Fri => "Fri",
            Self::Sat => "Sat",
            Self::Sun => "Sun",
        }
    }

    pub(super) const fn cron(self) -> u8 {
        match self {
            Self::Sun => 0,
            Self::Mon => 1,
            Self::Tue => 2,
            Self::Wed => 3,
            Self::Thu => 4,
            Self::Fri => 5,
            Self::Sat => 6,
        }
    }
}

impl Happening {
    /// Its name in the sheet, after "When".
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Webhook => "A web request arrives",
            Self::Github => "Something on GitHub",
            Self::Mail => "Mail arrives",
        }
    }
}

impl RoutineDraft {
    /// Takes `schedule` apart into the sheet's fields; `ends_at` tells a once one, on UTC offset `offset_min` minutes.
    pub fn read_schedule(&mut self, schedule: &Schedule, ends_at: Option<u64>, offset_min: i32) {
        let text = String::from(schedule.clone());
        let words: Vec<&str> = text.split(' ').collect();
        self.repeat = Repeat::Custom;
        self.cron.clone_from(&text);
        let Ok([m, h, dom, month, dow]) = <[&str; 5]>::try_from(words.as_slice()) else {
            return;
        };
        let (from, step) = match h.split_once("-23/") {
            Some((from, step)) => (from, step.parse::<u8>().ok()),
            None => (h, None),
        };
        let (Ok(m), Ok(from)) = (m.parse::<u8>(), from.parse::<u8>()) else {
            return;
        };
        let time = format!("{from}:{m:02}");
        let once = ends_at.map(|at| local(at.saturating_sub(60_000), offset_min));
        let once = once.and_then(|at| Some(at.split_once(' ')?.0.to_owned()));
        let read = match (step, dom, month, dow) {
            (Some(n), "*", "*", "*") if Self::HOURS.contains(&n) => {
                self.hours = n;
                Repeat::EveryFewHours
            }
            (None, "*", "*", "*") => Repeat::EveryDay,
            (None, "*", "*", dow) => match weekdays(dow) {
                Some(days) => {
                    self.days = days;
                    Repeat::Weekly
                }
                None => return,
            },
            (None, _, _, "*") => {
                let dated = Self {
                    repeat: Repeat::Once,
                    time: time.clone(),
                    date: once.unwrap_or_default(),
                    ..Self::default()
                };
                if dated.cron_text().as_deref() != Some(&text) {
                    return;
                }
                self.date = dated.date;
                Repeat::Once
            }
            _ => return,
        };
        self.repeat = read;
        self.time = time;
    }

    /// When it runs, in words: `Every day at 7:30`.
    #[must_use]
    pub fn says(&self) -> String {
        match self.event {
            Some(Happening::Webhook) => return "When a web request arrives".to_owned(),
            Some(Happening::Mail) => return "When mail arrives".to_owned(),
            Some(Happening::Github) => {
                return format!("On {} in {}", self.event_names().join(", "), self.repo);
            }
            None => {}
        }
        let time = &self.time;
        match self.repeat {
            Repeat::EveryDay => format!("Every day at {time}"),
            Repeat::Weekly => {
                let days = Weekday::ALL.iter().filter(|d| self.days.contains(d));
                let days: Vec<&str> = days.map(|d| d.label()).collect();
                match days.as_slice() {
                    ["Mon", "Tue", "Wed", "Thu", "Fri"] => format!("Weekdays at {time}"),
                    days => format!("{} at {time}", days.join(", ")),
                }
            }
            Repeat::EveryFewHours if self.hours == 1 => format!("Every hour from {time}"),
            Repeat::EveryFewHours => format!("Every {} hours from {time}", self.hours),
            Repeat::Once => format!("Once on {} at {time}", self.date),
            Repeat::Custom => self.cron.clone(),
        }
    }
}

fn weekdays(dow: &str) -> Option<Vec<Weekday>> {
    let mut on = [false; 7];
    for item in dow.split(',') {
        let (a, b) = item.split_once('-').unwrap_or((item, item));
        for day in a.parse::<usize>().ok()?..=b.parse().ok()? {
            *on.get_mut(day % 7)? = true;
        }
    }
    let days = Weekday::ALL.into_iter();
    let days = days.filter(|d| on.get(usize::from(d.cron())) == Some(&true));
    Some(days.collect())
}
