use super::*;
use crate::routines::local;

const MIN: u64 = 60_000;
const MON: u64 = 1_731_283_200_000;

fn draft(repeat: Repeat) -> RoutineDraft {
    RoutineDraft {
        name: "Morning plan".to_owned(),
        prompt: "List three things".to_owned(),
        repeat,
        time: "7:30".to_owned(),
        ..RoutineDraft::blank("ada".to_owned(), "2024-11-12".to_owned())
    }
}

fn read(cron: &str, ends_at: Option<u64>) -> RoutineDraft {
    let mut d = RoutineDraft::default();
    d.read_schedule(&Schedule::parse(cron).unwrap(), ends_at, 420);
    d
}

#[test]
fn each_repeat_becomes_a_cron_and_reads_back_as_itself() {
    let weekly = RoutineDraft {
        days: vec![Weekday::Sun, Weekday::Mon],
        ..draft(Repeat::Weekly)
    };
    let custom = RoutineDraft {
        cron: " */15 9-17 * *  1-5 ".to_owned(),
        ..draft(Repeat::Custom)
    };
    let cases = [
        (draft(Repeat::EveryDay), "30 7 * * *", "Every day at 7:30"),
        (weekly, "30 7 * * 1,0", "Mon, Sun at 7:30"),
        (
            draft(Repeat::EveryFewHours),
            "30 7-23/4 * * *",
            "Every 4 hours from 7:30",
        ),
        (
            draft(Repeat::Once),
            "30 7 12 11 *",
            "Once on 2024-11-12 at 7:30",
        ),
        (custom, "*/15 9-17 * * 1-5", "*/15 9-17 * * 1-5"),
    ];
    for (d, cron, says) in cases {
        assert_eq!(d.faults(), []);
        let (schedule, ends_at) = d.schedule(MON, 420).unwrap();
        assert_eq!(String::from(schedule.clone()), cron);
        assert_eq!(ends_at.is_some(), d.repeat == Repeat::Once);
        let back = read(cron, ends_at);
        assert_eq!((back.repeat, back.says().as_str()), (d.repeat, says));
        assert!(back.runs_like(&d) && d.runs_like(&back), "{cron}");
    }
}

#[test]
fn a_once_run_ends_a_minute_after_it_and_a_past_one_is_refused_by_its_date() {
    let d = draft(Repeat::Once);
    let (_, ends_at) = d.schedule(MON, 420).unwrap();
    assert_eq!(local(ends_at.unwrap(), 420), "2024-11-12 07:31");
    let late = d.schedule(MON + 3 * 1440 * MIN, 420).unwrap_err();
    assert_eq!(late.to_string(), "BAD_DATE: Pick a time later than now.");
    let next_year = RoutineDraft {
        date: "2025-11-12".to_owned(),
        ..d.clone()
    };
    assert!(!d.runs_like(&next_year));
}

#[test]
fn a_schedule_the_sheet_has_no_fields_for_stays_custom() {
    for cron in ["0 9 1 * *", "0 9 1 6 *", "0,30 9 * * *", "0 9-17/3 * * *"] {
        let d = read(cron, None);
        assert_eq!((d.repeat, d.cron.as_str()), (Repeat::Custom, cron));
    }
    let weekdays = read("5 8 * * 1-5", None);
    assert_eq!(weekdays.says(), "Weekdays at 8:05");
    assert_eq!(read("0 9 * * 7", None).days, [Weekday::Sun]);
}

#[test]
fn every_wrong_value_is_explained_at_its_field() {
    let fields = |d: &RoutineDraft| -> Vec<_> { d.faults().iter().map(|f| f.field).collect() };
    let empty = RoutineDraft {
        name: " ".to_owned(),
        prompt: String::new(),
        time: "7.30".to_owned(),
        ..draft(Repeat::EveryDay)
    };
    let all = [RoutineField::Name, RoutineField::Time, RoutineField::Prompt];
    assert_eq!(fields(&empty), all.map(Some));
    for time in ["24:00", "7:60", "7:3", "+7:30", ""] {
        let time = time.to_owned();
        let d = RoutineDraft {
            time,
            ..draft(Repeat::EveryDay)
        };
        assert_eq!(fields(&d), [Some(RoutineField::Time)], "{}", d.time);
    }
    let weekly = RoutineDraft {
        days: Vec::new(),
        ..draft(Repeat::Weekly)
    };
    assert_eq!(fields(&weekly), [Some(RoutineField::Days)]);
    let once = RoutineDraft {
        date: "2024-02-30".to_owned(),
        ..draft(Repeat::Once)
    };
    assert_eq!(fields(&once), [Some(RoutineField::Date)]);
    let custom = RoutineDraft {
        cron: "*/5 * * * *".to_owned(),
        ..draft(Repeat::Custom)
    };
    assert_eq!(
        custom.faults(),
        [RoutineField::Repeat.fault("\"*/5 * * * *\" runs more often than every 15 minutes.")]
    );
    let github = RoutineDraft {
        event: Some(Happening::Github),
        repo: "app".to_owned(),
        ..draft(Repeat::EveryDay)
    };
    assert_eq!(
        fields(&github),
        [RoutineField::Repo, RoutineField::Events].map(Some)
    );
}

#[test]
fn a_scripts_text_is_not_checked_and_github_events_are_named_once() {
    let d = RoutineDraft {
        script: true,
        prompt: "echo {{".to_owned(),
        event: Some(Happening::Github),
        repo: " O/app".to_owned(),
        events: "push, pull_request.opened push".to_owned(),
        ..draft(Repeat::EveryDay)
    };
    assert_eq!(d.faults(), []);
    assert_eq!(d.event_names(), ["push", "pull_request.opened"]);
    let same = RoutineDraft {
        repo: "o/app".to_owned(),
        events: "push,pull_request.opened".to_owned(),
        ..d.clone()
    };
    assert!(d.runs_like(&same));
}

#[test]
fn a_refusal_reads_back_to_its_field_as_a_sentence() {
    let fault = RoutineField::Time.fault("Write the time like 7:30.");
    assert_eq!(RoutineFault::read(&fault.to_string()), fault);
    let hooks = RoutineFault::read("NO_HOOKS: [hooks] isn't set up on this Mac");
    assert_eq!(hooks.field, Some(RoutineField::Event));
    let full = RoutineFault::read("TOO_MANY: there are 50 routines already");
    assert_eq!(
        (full.field, full.why.as_str()),
        (None, "There are 50 routines already.")
    );
    let down = RoutineFault::read("error sending request: refused");
    assert_eq!(down.why, "Error sending request: refused.");
}
