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
    assert!(matches!(&rows[2], Row::Folded(f) if f.text == "You picked 2 seats"));
    assert!(matches!(&rows[3], Row::Card { item: 2, .. }), "{rows:?}");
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
    assert!(matches!(&rows[2], Row::Agent { .. }), "{rows:?}");
    assert!(matches!(&rows[3], Row::File(f) if f.about() == "84 KB"));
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
