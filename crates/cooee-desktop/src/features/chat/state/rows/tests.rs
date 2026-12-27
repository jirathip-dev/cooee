use cooee_birds::BirdLook;
use cooee_proto::BirdSpecies;
use serde_json::{Value, json};

use super::*;

const NOW: Clock = Clock {
    now_ms: 72_000,
    offset_min: 0,
};

fn chat_of(items: &Value, state: &str) -> Chat {
    let slice = json!({ "items": items, "skipped_before": 0, "skipped_after": 0, "queue": [],
        "turn": { "text": "", "state": state, "note": "15:00" }, "cursor": "b.1" });
    let slice = serde_json::from_value(slice).unwrap();
    let bird = BirdLook::new(BirdSpecies::Galah, 0);
    Chat::new("t1", ("Trip", "Chief"), bird, slice)
}

fn rows_of(items: &Value, state: &str) -> Vec<Row> {
    chat_of(items, state).rows(NOW)
}

fn card(id: u64, card: &Value, sent: &Value) -> Value {
    json!({ "id": id, "at": 0, "seq": id, "kind": "card", "card": card, "sent": sent })
}

#[test]
fn a_bots_card_waits_with_its_buttons_then_folds_to_the_answer() {
    let ask = json!({ "kind": "choice", "question": "Seats?", "options": [{ "value": "2", "label": "2 seats" }] });
    let sent = json!({ "answer": { "kind": "choice", "choice": "2" }, "line": "2 seats", "by": "Mac", "at": 1 });
    let items = json!([card(1, &ask, &sent), card(2, &ask, &Value::Null)]);
    let rows = rows_of(&items, "done");
    assert!(matches!(&rows[1], Row::Folded(f) if f.text == "You picked 2 seats"));
    assert!(matches!(&rows[2], Row::Card { item: 2, .. }), "{rows:?}");
}

#[test]
fn a_bots_table_reads_as_part_of_its_reply() {
    let table =
        json!({ "kind": "table", "title": "Ferries", "columns": ["Leaves"], "rows": [["9:20"]] });
    let rows = rows_of(&json!([card(1, &table, &Value::Null)]), "done");
    let Some(Row::Agent { blocks, .. }) = rows.last() else {
        panic!("no bubble: {rows:?}")
    };
    let cells = vec![vec!["Leaves".to_owned()], vec!["9:20".to_owned()]];
    assert_eq!(blocks.last(), Some(&Block::Table(cells)));
}

#[test]
fn a_limit_shows_one_failure_that_holds_the_other_accounts() {
    let items = json!([{ "id": 7, "at": 0, "seq": 0, "kind": "approval", "tool": "claude capped", "form": "fallback",
        "options": [{ "id": "codex", "name": "codex", "kind": "" }, { "id": "wait", "name": "wait", "kind": "" }] }]);
    let rows = rows_of(&items, "limited");
    assert!(
        !rows.iter().any(|r| matches!(r, Row::Card { .. })),
        "{rows:?}"
    );
    assert!(
        matches!(rows.last(), Some(Row::Failed(f)) if f.item == Some(7) && f.accounts.len() == 1)
    );
}

#[test]
fn a_bots_file_follows_its_reply_without_a_new_speaker() {
    let items = json!([
        { "id": 1, "at": 0, "seq": 1, "kind": "agent", "text": "Here it is.", "stop_reason": "end_turn" },
        { "id": 2, "at": 0, "seq": 2, "kind": "file", "name": "1-0-a.pdf", "title": "Plan.pdf", "size": 84000 },
    ]);
    let rows = rows_of(&items, "done");
    assert!(matches!(&rows[1], Row::Agent { .. }), "{rows:?}");
    assert!(matches!(&rows[2], Row::File(f) if f.about() == "84 KB"));
}

#[test]
fn a_page_sent_again_is_found_by_its_title() {
    let file = |id: u64, name: &str, title: &str| json!({ "id": id, "at": 0, "seq": id, "kind": "file", "name": name, "title": title, "size": 9 });
    let items = json!([
        file(1, "1-0-page.html", "Plan"),
        file(2, "2-0-page.html", "Plan"),
        file(3, "3-0-plan.pdf", "Plan"),
        file(4, "4-0-page.html", "Costs"),
    ]);
    let chat = chat_of(&items, "done");
    let mut first = SentFile::own("1-0-page.html");
    assert_eq!(
        chat.newest_file(&first),
        None,
        "the owner's own file isn't the bot's"
    );
    first.title = "Plan".to_owned();
    assert_eq!(chat.newest_file(&first).unwrap().name, "2-0-page.html");
}

fn said(id: u64, speaker: &str, text: &str) -> Value {
    json!({ "id": id, "at": 0, "seq": id, "kind": "agent", "text": text, "stop_reason": "end_turn", "speaker": speaker })
}

fn hear(chat: &mut Chat, name: &str, data: &Value) {
    let event = cooee_ffi::StreamEvent::parse(name, &data.to_string());
    chat.apply(event.unwrap().unwrap());
}

fn speakers(chat: &Chat) -> Vec<String> {
    let rows = chat.rows(NOW).into_iter();
    let names = rows.filter_map(|r| match r {
        Row::Speaker { bot } => Some(bot),
        _ => None,
    });
    names.collect()
}

#[test]
fn a_group_names_each_bot_over_its_run_and_follows_the_turn() {
    let items = json!([
        said(1, "ada", "one"),
        said(2, "ada", "two"),
        said(3, "bo", "three")
    ]);
    let mut chat = chat_of(&items, "working");
    assert_eq!(speakers(&chat), ["ada", "bo"]);
    let turn = json!({ "member": "ada", "reason": "round", "doing": "Making a page" });
    hear(&mut chat, "room-turn", &turn);
    assert_eq!(chat.taking.as_ref().unwrap().doing, "Making a page");
    hear(&mut chat, "text", &json!({ "text": "fo" }));
    assert_eq!(speakers(&chat), ["ada", "bo", "ada"]);
    hear(&mut chat, "room-stop", &json!({ "reason": "done" }));
    assert_eq!(chat.taking, None);
}

#[test]
fn a_group_bots_answered_ask_goes_once_it_speaks() {
    let mut chat = chat_of(&json!([]), "blocked");
    let ask = |chosen: &Value| {
        json!({ "member": "ada", "session": "s", "item": { "id": 1, "at": 0, "seq": 1, "kind": "approval",
            "tool": "Open it", "options": [{ "id": "allow", "name": "Allow", "kind": "allow_once" }],
            "tapped": chosen, "chosen": chosen } })
    };
    hear(&mut chat, "room-ask", &ask(&Value::Null));
    hear(&mut chat, "item", &said(4, "ada", "waiting"));
    assert!(matches!(chat.rows(NOW).last(), Some(Row::Card { .. })));
    hear(&mut chat, "room-ask", &ask(&json!("allow")));
    assert!(matches!(chat.rows(NOW).last(), Some(Row::Folded(_))));
    hear(&mut chat, "item", &said(5, "bo", "me too"));
    assert!(matches!(chat.rows(NOW).last(), Some(Row::Folded(_))));
    hear(&mut chat, "item", &said(6, "ada", "done"));
    assert!(matches!(chat.rows(NOW).last(), Some(Row::Agent { .. })));
}

#[test]
fn a_kind_this_app_does_not_know_asks_for_an_update() {
    let approval = json!({ "id": 1, "at": 0, "kind": "approval", "tool": "Scan", "form": "retina",
        "options": [{ "id": "approve", "name": "Approve", "kind": "" }], "card": { "kind": "retina" } });
    for newer in [
        json!({ "id": 1, "at": 0, "seq": 1, "kind": "hologram", "beams": [1] }),
        approval,
    ] {
        let rows = rows_of(&json!([newer]), "done");
        let line = Row::Note("Update Cooee to see this".to_owned());
        assert_eq!(rows.last(), Some(&line));
    }
}

#[test]
fn a_newer_ask_in_a_group_asks_for_an_update_until_its_bot_goes_on() {
    let line = Row::Note("Update Cooee to see this".to_owned());
    let ask = |session: &str, waits: bool| {
        json!({ "member": "ada", "session": session, "item": { "id": 1, "at": 0, "seq": 1,
            "kind": "retina", "beams": [1], "waits": waits } })
    };
    let slice = json!({ "items": [], "skipped_before": 0, "skipped_after": 0, "queue": [],
        "turn": { "text": "", "state": "blocked" }, "cursor": "b.1", "asks": [ask("s1", true)] });
    let bird = BirdLook::new(BirdSpecies::Galah, 0);
    let slice = serde_json::from_value(slice).unwrap();
    let mut chat = Chat::new("room", ("Trip", ""), bird, slice);
    assert_eq!(
        chat.rows(NOW),
        std::slice::from_ref(&line),
        "the first load"
    );
    assert_eq!(chat.mood(), cooee_proto::BirdMood::NeedsYou);
    hear(&mut chat, "room-ask", &ask("s2", true));
    assert_eq!(
        chat.rows(NOW),
        [line.clone(), line.clone()],
        "a streamed ask"
    );
    hear(&mut chat, "room-ask", &ask("s2", false));
    hear(&mut chat, "item", &said(4, "ada", "waiting"));
    let notes = |chat: &Chat| chat.rows(NOW).iter().filter(|r| **r == line).count();
    assert_eq!(notes(&chat), 1, "only the open ask stays");
    hear(&mut chat, "room-ask", &ask("s1", false));
    hear(&mut chat, "item", &said(5, "ada", "done"));
    assert_eq!(notes(&chat), 0);
}

#[test]
fn a_newer_ask_waiting_before_the_page_asks_for_an_update() {
    let slice = json!({ "items": [], "skipped_before": 9, "skipped_after": 0, "queue": [],
        "turn": { "text": "", "state": "blocked" }, "cursor": "b.1",
        "waiting": { "id": 1, "at": 0, "seq": 1, "kind": "retina", "waits": true } });
    let bird = BirdLook::new(BirdSpecies::Galah, 0);
    let chat = Chat::new(
        "t1",
        ("Trip", ""),
        bird,
        serde_json::from_value(slice).unwrap(),
    );
    let line = Row::Note("Update Cooee to see this".to_owned());
    assert_eq!(chat.rows(NOW), [line]);
}
