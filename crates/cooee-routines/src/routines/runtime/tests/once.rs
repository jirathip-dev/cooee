use super::{MIN, MON, ask, runner};

#[test]
fn a_once_routine_whose_time_passed_while_the_mac_slept_runs_late_then_ends() {
    let (r, fake, _) = runner("once-late", false);
    let nine = MON + 9 * 60 * MIN;
    let once = ask(
        serde_json::json!({ "name": "Once", "when": "0 9 11 11 *", "until": "2024-11-11 09:01", "prompt": "go" }),
    );
    r.create(("t-1", "tok"), once, MON).unwrap();
    r.tick(nine - MIN);
    assert_eq!(fake.with(|s| s.queued.len()), 0);
    r.tick(nine + 3 * 60 * MIN);
    r.tick(nine + 4 * 60 * MIN);
    assert_eq!(fake.with(|s| s.queued.len()), 1, "it ran once, late");
    let made = r.list().unwrap();
    assert_eq!(made[0].until(0), "ended 2024-11-11 09:01 by its end time");
}

#[test]
fn a_repeating_routine_runs_no_time_at_or_after_its_end() {
    let (r, fake, _) = runner("ended-late", false);
    let nine = MON + 9 * 60 * MIN;
    let daily = ask(
        serde_json::json!({ "name": "Daily", "when": "0 9 * * *", "until": "2024-11-12 09:00", "prompt": "due {{due}}" }),
    );
    r.create(("t-1", "tok"), daily, MON).unwrap();
    r.tick(nine + 3 * 1440 * MIN);
    let said: Vec<String> = fake.with(|s| s.queued.iter().map(|q| q.1.clone()).collect());
    assert_eq!(said, ["due 2024-11-11 09:00"]);
}
