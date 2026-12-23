//! The routines' wire types: Settings › routines (the default cap, each routine's cap and today's tally, the
//! paused heartbeats), a cap to set, and the New routine form and its draft, whose schedule becomes a cron here.

use serde::{Deserialize, Serialize};

pub use cooee_proto::api::*;

use crate::routines::{
    FAILS, Mode, Paused, Routine, Stall, UNREAD, local, parse_local, runtime::Guarded,
};

/// `GET /routines/guards`: the default cap, each routine as a row, and each paused heartbeat.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineGuards {
    /// The default cap: runs a day.
    pub per_day: u32,
    /// The routines.
    pub rows: Vec<GuardRow>,
    /// The paused heartbeats.
    pub beats: Vec<PausedBeat>,
}

/// A routine as Settings › routines shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardRow {
    /// The routine.
    pub routine: Routine,
    /// Its line: when it runs, its kind, its cap and today's tally.
    pub line: String,
    /// Why it is paused (`paused: 3 failed runs`), when it is: it can be resumed.
    pub paused: Option<String>,
    /// Whether it hit its cap today.
    pub capped: bool,
}

/// A paused heartbeat: its persona, and why.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PausedBeat {
    /// The persona's id.
    pub persona: String,
    /// Its name.
    pub name: String,
    /// Why it is paused.
    pub paused: String,
}

/// A cap: runs a day (`POST /routines/cap`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerDay {
    /// The runs a day.
    pub per_day: String,
}

/// Why a routine or heartbeat is paused, in the owner's words.
#[must_use]
pub fn paused_text(why: &Paused) -> String {
    match why {
        Paused::Owner => "paused".to_owned(),
        Paused::ChatGone { .. } => "paused: its chat is gone".to_owned(),
        Paused::Ended(_) => "ended".to_owned(),
        Paused::Stalled { by: Stall::Failing } => format!("paused: {FAILS} failed runs"),
        Paused::Stalled { by: Stall::Unread } => format!("paused: {UNREAD} unread runs"),
    }
}

impl From<&Guarded> for GuardRow {
    fn from(g: &Guarded) -> Self {
        let (r, t) = (&g.routine, g.today);
        let kind = match r.script.as_ref().map(|s| s.mode) {
            Some(Mode::Wake) => " · wake script",
            Some(Mode::Post) => " · post script",
            None => "",
        };
        let cap = g.cap.map_or_else(
            || "no cap: it runs no agent".to_owned(),
            |c| {
                let whose = if r.per_day.is_some() {
                    "its own"
                } else {
                    "default"
                };
                let (ran, idle, capped) = (t.ran, t.idle, t.capped);
                format!(
                    "cap {} ({whose}) · today: ran {ran} · skipped {idle} idle, {capped} capped",
                    c.get()
                )
            },
        );
        let capped = r.paused.is_none() && g.cap.is_some_and(|c| t.capped > 0 || t.ran >= c.get());
        Self {
            line: format!("{}{kind} · {cap}", g.when),
            paused: r.paused.as_ref().map(paused_text),
            capped,
            routine: r.clone(),
        }
    }
}

/// How often a new routine repeats.
pub(crate) const REPEATS: [&str; 4] = ["Once", "Every day", "Weekly", "Every few hours"];

/// The hours an "every few hours" routine may wait between runs.
pub(crate) const HOURS: [u8; 7] = [1, 2, 3, 4, 6, 8, 12];

/// The week's days, as a weekly routine's cron names them (`Mon` is `1`, `Sun` is `0`).
pub(crate) const DAYS: [(&str, &str); 7] = [
    ("Mon", "1"),
    ("Tue", "2"),
    ("Wed", "3"),
    ("Thu", "4"),
    ("Fri", "5"),
    ("Sat", "6"),
    ("Sun", "0"),
];

/// `GET /threads/{id}/routine`: what the New routine form offers from a chat.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineForm {
    /// The personas' names, to pick its agent from.
    pub agents: Vec<String>,
    /// The chat's persona's name: the agent it starts with.
    pub agent: String,
    /// Today, `YYYY-MM-DD` on this Mac: the earliest date a once routine takes.
    pub today: String,
    /// How often it may repeat ([`REPEATS`]).
    pub repeats: Vec<String>,
    /// The hours between runs it may pick ([`HOURS`]).
    pub hours: Vec<u8>,
    /// The week's days: each label and its value ([`DAYS`]).
    pub days: Vec<[String; 2]>,
}

impl RoutineForm {
    /// The form for `agents`, starting on `agent`, on day `today`.
    #[must_use]
    pub fn new(agents: Vec<String>, agent: String, today: String) -> Self {
        Self {
            agents,
            agent,
            today,
            repeats: REPEATS.map(str::to_owned).into(),
            hours: HOURS.into(),
            days: DAYS.map(|(l, v)| [l.to_owned(), v.to_owned()]).into(),
        }
    }
}

/// `POST /threads/{id}/routines`: the New routine form, filled in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutineDraft {
    /// Its name.
    pub name: String,
    /// The persona's name it runs as.
    pub agent: String,
    /// What it does each time.
    pub prompt: String,
    /// One of [`REPEATS`].
    pub repeat: String,
    /// A weekly routine's days ([`DAYS`]' values).
    pub days: Vec<String>,
    /// A once routine's date, `YYYY-MM-DD`.
    pub date: String,
    /// Its time, `HH:MM`.
    pub time: String,
    /// An every-few-hours routine's first time, `HH:MM`.
    pub from: String,
    /// An every-few-hours routine's wait (`4 hours`).
    pub every: String,
}

impl RoutineDraft {
    /// Its cron and (for a once routine) when it ends, at `now` on UTC offset `offset` minutes; the owner's words
    /// for what is missing.
    pub fn when(&self, (now, offset): (u64, i32)) -> Result<(String, Option<String>), String> {
        let at = if self.repeat == "Every few hours" {
            &self.from
        } else {
            &self.time
        };
        let hm = at.split_once(':');
        let hm = hm.and_then(|(h, m)| Some((h.parse::<u8>().ok()?, m.parse::<u8>().ok()?)));
        let Some((h, m)) = hm else {
            return Err("Pick a time.".to_owned());
        };
        let every = self.every.split(' ').next().and_then(|n| n.parse().ok());
        Ok(match (self.repeat.as_str(), every) {
            ("Every day", _) => (format!("{m} {h} * * *"), None),
            ("Weekly", _) if !self.days.is_empty() => {
                (format!("{m} {h} * * {}", self.days.join(",")), None)
            }
            ("Every few hours", Some(n)) if HOURS.contains(&n) => {
                (format!("{m} {h}-23/{n} * * *"), None)
            }
            ("Once", _) => {
                let at = parse_local(&format!("{} {}", self.date, self.time), offset);
                let at = at.filter(|at| *at > now);
                let at = at.ok_or_else(|| "Pick a time later than now.".to_owned())?;
                let mut day = self.date.splitn(3, '-').skip(1).map(str::parse::<u8>);
                let (Some(Ok(month)), Some(Ok(date))) = (day.next(), day.next()) else {
                    return Err("Pick a day.".to_owned());
                };
                let cron = format!("{m} {h} {date} {month} *");
                (cron, Some(local(at.saturating_add(60_000), offset)))
            }
            _ => return Err("Pick how often it runs.".to_owned()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::RoutineDraft;
    use crate::routines::{Schedule, parse_local};

    fn draft(repeat: &str, days: &[&str], (date, time, every): (&str, &str, &str)) -> RoutineDraft {
        let hourly = repeat == "Every few hours";
        RoutineDraft {
            repeat: repeat.to_owned(),
            days: days.iter().map(|d| (*d).to_owned()).collect(),
            date: date.to_owned(),
            time: if hourly {
                String::new()
            } else {
                time.to_owned()
            },
            from: if hourly {
                time.to_owned()
            } else {
                String::new()
            },
            every: every.to_owned(),
            ..RoutineDraft::default()
        }
    }

    #[test]
    fn each_repeat_becomes_a_cron_the_routine_parser_takes_and_once_ends_after_its_one_run() {
        let now = parse_local("2026-12-14 08:00", 420).unwrap();
        let at = (now, 420);
        let cases = [
            (draft("Every day", &[], ("", "08:00", "")), "0 8 * * *"),
            (
                draft("Weekly", &["1", "5"], ("", "07:05", "")),
                "5 7 * * 1,5",
            ),
            (
                draft("Every few hours", &[], ("", "09:00", "4 hours")),
                "0 9-23/4 * * *",
            ),
            (
                draft("Once", &[], ("2026-12-14", "09:30", "")),
                "30 9 14 12 *",
            ),
        ];
        for (d, cron) in cases {
            let (when, until) = d.when(at).unwrap();
            assert_eq!(when, cron);
            Schedule::parse(&when).unwrap();
            assert_eq!(until.is_some(), d.repeat == "Once", "{when}");
        }
        let once = draft("Once", &[], ("2026-12-14", "09:30", ""));
        assert_eq!(
            once.when(at).unwrap().1.as_deref(),
            Some("2026-12-14 09:31")
        );
    }

    #[test]
    fn a_draft_missing_its_schedule_or_once_in_the_past_is_refused_in_plain_words() {
        let at = (parse_local("2026-12-14 08:00", 0).unwrap(), 0);
        let refused = [
            draft("Once", &[], ("2026-12-14", "07:59", "")),
            draft("Weekly", &[], ("", "08:00", "")),
            draft("Every day", &[], ("", "", "")),
            draft("Every few hours", &[], ("", "08:00", "5 hours")),
        ];
        let said: Vec<String> = refused.iter().map(|d| d.when(at).unwrap_err()).collect();
        assert_eq!(
            said,
            [
                "Pick a time later than now.",
                "Pick how often it runs.",
                "Pick a time.",
                "Pick how often it runs."
            ]
        );
    }
}
