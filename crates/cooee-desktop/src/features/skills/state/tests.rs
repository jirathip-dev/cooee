use super::*;

fn notes() -> SkillDraft {
    SkillDraft {
        name: "trip-notes".into(),
        description: "Turns plans into a page".into(),
        body: "1. Pack".into(),
    }
}

fn linked() -> LinkedSkill {
    LinkedSkill {
        link: "https://github.com/acme/kit".into(),
        skill: notes(),
        commit: "1".repeat(40),
        source: "https://github.com/acme/kit/blob/1/SKILL.md".into(),
    }
}

fn edit(s: &Skills) -> &Edit {
    match &s.page {
        Page::Edit(edit) => edit,
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_opened_skill_is_edited_field_by_field_and_saved_once_it_differs() {
    let mut s = Skills::opened(notes());
    assert_eq!(edit(&s).name.text(), "Trip notes");
    assert_eq!(s.submitted(), None);
    assert!(s.lines());
    s.words().unwrap().before("1. Pack\n2. Go");
    s.next();
    assert!(!s.lines());
    s.words().unwrap().before("Trip plans");
    s.focus(Part::When);
    s.words().unwrap().before("For trips");
    let want = SkillDraft {
        name: "trip-plans".into(),
        description: "For trips".into(),
        body: "1. Pack\n2. Go".into(),
    };
    assert_eq!(s.submitted(), Some(Change::Save("trip-notes".into(), want)));
}

#[test]
fn a_refused_save_says_why_and_keeps_what_was_typed() {
    let mut s = Skills::opened(notes());
    s.words().unwrap().before("New text");
    let change = s.submitted().unwrap();
    assert!(s.begin(change.clone()));
    assert!(!s.begin(change), "one change at a time");
    assert!(s.words().is_none());
    s.ask(true);
    assert!(!s.finish(Err("There is a skill “Bills” already.".into())));
    assert_eq!(
        s.problem.as_deref(),
        Some("There is a skill “Bills” already.")
    );
    assert_eq!(s.words().unwrap().text(), "New text");
}

#[test]
fn removing_asks_first_and_escape_only_takes_the_question_back() {
    let mut s = Skills::opened(notes());
    s.ask(true);
    assert!(s.words().is_none());
    assert_eq!(s.submitted(), Some(Change::Remove("trip-notes".into())));
    assert!(s.back());
    assert_eq!(s.submitted(), None);
    assert!(!s.back(), "then it closes");
    assert!(s.begin(Change::Remove("trip-notes".into())));
    assert!(s.finish(Ok(None)), "and it closes once it is gone");
}

#[test]
fn a_linked_skill_is_shown_before_it_is_added_and_going_back_keeps_the_link() {
    let mut s = Skills::ways(Vec::new());
    assert_eq!(s.submitted(), None);
    s.show(Page::Link);
    assert_eq!(s.submitted(), None);
    s.words().unwrap().before(" https://github.com/acme/kit ");
    let read = s.submitted().unwrap();
    assert_eq!(read, Change::Read("https://github.com/acme/kit".into()));
    assert!(s.begin(read.clone()));
    assert!(!s.finish(Err("no SKILL.md there".into())));
    assert_eq!(s.link.text().trim(), "https://github.com/acme/kit");
    assert!(s.begin(read));
    assert!(!s.finish(Ok(Some(linked()))));
    assert_eq!(s.problem, None);
    assert_eq!(s.submitted(), Some(Change::Add(linked())));
    assert!(s.back());
    assert_eq!(
        (&s.page, s.link.text().trim()),
        (&Page::Link, "https://github.com/acme/kit")
    );
    assert!(s.back());
    assert_eq!(s.page, Page::Ways);
    assert!(!s.back());
}

#[test]
fn the_ways_page_offers_the_library_and_takes_one_ask_at_a_time() {
    let bills = SkillItem {
        name: "bills".into(),
        description: "Reads a bill".into(),
    };
    let mut s = Skills::ways(vec![bills]);
    let names: Vec<_> = s.library.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["bills"]);
    assert!(s.begin(Change::Library("bills".into())));
    assert!(!s.begin(Change::Teach("thread-1".into())));
    assert_eq!(s.changing, Some(Change::Library("bills".into())));
    assert!(!s.finish(Err("The bot is busy.".into())), "it stays open");
    assert_eq!(s.library.len(), 1);
    assert!(s.begin(Change::Teach("thread-1".into())));
    assert_eq!(s.problem, None);
    assert!(s.finish(Ok(None)), "and closes once the bot is asked");
}
