use super::*;
use RoutineField::{Events, Name, Prompt, Repo, Time};

fn morning() -> RoutineSheet {
    RoutineSheet {
        id: "r-1".to_owned(),
        draft: RoutineDraft {
            name: "Morning plan".to_owned(),
            prompt: "Read my calendar.".to_owned(),
            time: "7:30".to_owned(),
            ..RoutineDraft::blank("chief".to_owned(), "2026-12-26".to_owned())
        },
        on: true,
        offers: vec![Happening::Webhook, Happening::Github],
        ..RoutineSheet::default()
    }
}

fn open(sheet: RoutineSheet) -> Routine {
    let bot = ("chief".to_owned(), "Chief".to_owned());
    Routine::new("t-1".to_owned(), bot, sheet)
}

#[test]
fn a_wrong_value_is_said_next_to_its_field_until_it_is_right() {
    let mut r = open(morning());
    r.sheet.draft.time = "7.30".to_owned();
    r.sheet.draft.prompt.clear();
    assert!(r.faults().is_empty(), "nothing is said before Save");
    assert!(r.try_save().is_none());
    let time = Some(RoutineField::Time);
    assert_eq!(r.fault(time).unwrap(), "Write the time like 7:30.");
    assert_eq!(
        r.fault(Some(RoutineField::Prompt)).unwrap(),
        "Say what to do."
    );
    r.sheet.draft.time = "7:30".to_owned();
    assert_eq!(r.fault(time), None);
    r.sheet.draft.prompt = "Go.".to_owned();
    assert_eq!(r.try_save().unwrap().prompt, "Go.");
    assert_eq!(r.doing, Some(Doing::Save));
    assert!(r.try_save().is_none(), "one save at a time");
    assert!(r.typed().is_none());
}

#[test]
fn a_refused_save_keeps_what_was_typed_and_names_its_field() {
    let mut r = open(morning());
    r.sheet.draft.repeat = Repeat::Once;
    r.try_save().unwrap();
    r.failed("BAD_DATE: Pick a time later than now.");
    assert_eq!(r.sheet.draft.prompt, "Read my calendar.");
    let date = Some(RoutineField::Date);
    assert_eq!(r.fault(date).unwrap(), "Pick a time later than now.");
    r.sheet.draft.date = "2027-01-01".to_owned();
    assert_eq!(r.fault(date), None, "it is about the old date");
    r.try_save().unwrap();
    r.failed("the Mac is asleep");
    assert_eq!(r.fault(None).unwrap(), "The Mac is asleep.");
    r.try_save().unwrap();
    r.failed("BAD_REPO: a field that isn't shown");
    assert_eq!(r.fault(None).unwrap(), "A field that isn't shown.");
}

#[test]
fn tab_goes_through_the_fields_on_show() {
    let mut r = open(RoutineSheet {
        id: String::new(),
        ..morning()
    });
    let mut around = || {
        let mut seen = vec![r.field];
        r.focus_next();
        while r.field != seen[0] {
            seen.push(r.field);
            r.focus_next();
        }
        seen
    };
    assert_eq!(around(), [Name, Time, Prompt]);
    r.waits = true;
    r.event = Some(Happening::Github);
    let mut seen = Vec::new();
    for _ in 0..4 {
        seen.push(r.field);
        r.focus_next();
    }
    assert_eq!(seen, [Name, Repo, Events, Prompt]);
    r.sheet.draft.script = true;
    r.field = Prompt;
    assert_eq!(r.focus(), None, "a script is not edited here");
}

#[test]
fn what_it_waits_for_counts_only_when_it_waits() {
    let mut r = open(morning());
    assert_eq!(r.draft().event, None);
    r.waits = true;
    assert_eq!(r.draft().event, Some(Happening::Webhook));
    r.sheet.offers.clear();
    r.event = None;
    assert_eq!(r.events(), []);
    assert!(r.try_save().is_none(), "nothing reaches this Mac");
    let mail = RoutineDraft {
        event: Some(Happening::Mail),
        ..morning().draft
    };
    let r = open(RoutineSheet {
        draft: mail,
        ..morning()
    });
    assert!(r.waits);
    assert_eq!(r.events().last(), Some(&Happening::Mail));
}

#[test]
fn a_custom_schedule_stays_a_choice_while_the_sheet_is_open() {
    assert!(!open(morning()).repeats().contains(&Repeat::Custom));
    let mut sheet = morning();
    sheet.draft.cron = "*/5 9 * * 1".to_owned();
    sheet.draft.repeat = Repeat::Custom;
    let mut r = open(sheet);
    r.sheet.draft.repeat = Repeat::Weekly;
    assert!(r.repeats().contains(&Repeat::Custom));
}

#[test]
fn a_new_webhook_shows_its_address_and_other_saves_close() {
    let mut r = open(morning());
    r.waits = true;
    assert_eq!(r.address(), None);
    r.try_save().unwrap();
    let saved = RoutineSheet {
        url: Some("https://mac.example/hooks/in/r-1".to_owned()),
        draft: r.draft(),
        ..morning()
    };
    assert!(!r.saved(saved.clone()));
    assert_eq!(r.address(), Some("https://mac.example/hooks/in/r-1"));
    assert_eq!((r.doing, &r.key), (None, &Key::Hidden));
    r.try_save().unwrap();
    assert!(r.saved(saved));
}
