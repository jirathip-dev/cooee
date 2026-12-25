use super::*;

fn page(items: &serde_json::Value, skipped: usize) -> Slice {
    Slice {
        skipped_before: skipped,
        cursor: "c.1".into(),
        ..slice(items, "done", "")
    }
}

fn ids(chat: &Chat) -> Vec<u64> {
    chat.items.iter().map(|i| i.id).collect()
}

#[test]
fn a_refresh_keeps_older_messages_what_is_unsent_and_the_read_mark() {
    let mut c = chat(&json!([you(3, 0, "a"), you(4, 0, "b")]), "working", "half");
    c.prepend_older(page(&json!([you(1, 0, "x"), you(2, 0, "y")]), 7));
    assert_eq!(c.take_read_mark(), Some(4));
    c.sending("r5", "arrived");
    c.sending("lost", "still going");
    c.refresh(page(&json!([you(4, 0, "b"), you(5, 0, "arrived")]), 10));
    assert_eq!((ids(&c), c.skipped_before()), (vec![1, 2, 3, 4, 5], 7));
    assert_eq!(c.unsent, [("lost".to_owned(), "still going".to_owned())]);
    assert_eq!((c.cursor.as_str(), c.queues()), ("c.1", false));
    assert_eq!(c.name, "Analyst");
    assert_eq!((c.take_read_mark(), c.take_read_mark()), (Some(5), None));
}

#[test]
fn a_refresh_leaves_no_hidden_gap_when_much_was_missed() {
    let mut c = chat(&json!([you(3, 0, "a")]), "done", "");
    c.refresh(page(&json!([you(60, 0, "b")]), 59));
    assert_eq!((ids(&c), c.skipped_before()), (vec![60], 59));
    c.refresh(page(&json!([]), 0));
    assert_eq!(ids(&c), Vec::<u64>::new());
}

#[test]
fn a_field_waits_only_while_its_card_does() {
    let mut c = chat(&json!([approval(4, "cargo test")]), "needs", "");
    assert!(c.waits_on(("t1", 4), NOW));
    assert!(!c.waits_on(("t1", 5), NOW) && !c.waits_on(("t2", 4), NOW));
    let mut answered = approval(4, "cargo test");
    answered["chosen"] = json!("allow");
    c.apply(event("item", &answered));
    assert!(!c.waits_on(("t1", 4), NOW));
}
