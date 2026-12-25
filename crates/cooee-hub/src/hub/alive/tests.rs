use cooee_core::{
    Item, Thread, Turn,
    api::{Haptic, Slice},
};
use serde_json::{Value, json};

use super::{feel, state, status, tally};

fn slice(items: &[Value], turn: Turn) -> Slice {
    Slice {
        taking: None,
        items: items
            .iter()
            .map(|i| serde_json::from_value(i.clone()).unwrap())
            .collect(),
        skipped_before: 0,
        skipped_after: 0,
        turn,
        cursor: String::new(),
        pending: None,
        queue: vec![],
        waiting: None,
        asks: vec![],
    }
}

fn you(reactions: &Value) -> Value {
    json!({ "id": 1, "at": 0, "kind": "you", "text": "Test", "random_id": "r", "reactions": reactions })
}

fn agent(id: u64) -> Value {
    json!({ "id": id, "at": 0, "kind": "agent", "text": "Hi", "stop_reason": "end_turn" })
}

fn felt(meta: &Thread, items: &[Value]) -> Option<(String, String, Haptic)> {
    let name = |by: &str| {
        if by.is_empty() {
            "Scout".to_owned()
        } else {
            by.to_uppercase()
        }
    };
    let f = feel(meta, &slice(items, Turn::default()), &name)?;
    Some((f.id, f.title, f.haptic))
}

fn told(id: &str, title: &str, haptic: Haptic) -> (String, String, Haptic) {
    (id.to_owned(), title.to_owned(), haptic)
}

#[test]
fn a_send_a_reaction_and_an_answer_carry_their_haptic_by_their_id() {
    let chat = Thread::default();
    let sent = felt(&chat, &[you(&json!([]))]);
    assert_eq!(sent, Some(told("feel-s1", "Sent", Haptic::Light)));
    let waved = json!([{ "by": "scout", "emoji": "👋" }]);
    let landed = felt(&chat, &[you(&waved)]);
    assert_eq!(
        landed,
        Some(told("feel-r1-1", "SCOUT reacted 👋", Haptic::Light))
    );
    let mut liked = agent(2);
    liked["reactions"] = json!([{ "by": Item::OWNER, "emoji": "👍" }]);
    let mine = felt(&chat, &[you(&json!([])), liked]);
    assert_eq!(
        mine,
        Some(told("feel-r2-1", "You reacted 👍", Haptic::Light))
    );
    let answered = json!({ "id": 2, "at": 0, "kind": "approval", "tool": "Edit", "options": [], "tapped": "allow" });
    let answered = felt(&chat, &[you(&json!([])), answered]);
    assert_eq!(answered, Some(told("feel-a2", "Answered", Haptic::Success)));
    let open = json!({ "id": 2, "at": 0, "kind": "approval", "tool": "Edit", "options": [] });
    assert_eq!(felt(&chat, &[you(&json!([])), open]), None);
}

#[test]
fn a_hatch_and_a_failure_carry_their_haptic() {
    let setup = Thread {
        setup: true,
        ..Thread::default()
    };
    let hatched = [you(&json!([])), agent(2)];
    let first = felt(&setup, &hatched);
    assert_eq!(first, Some(told("feel-h2", "Scout hatched", Haptic::Heavy)));
    assert_eq!(
        felt(&Thread::default(), &hatched),
        None,
        "only a setup chat hatches"
    );
    let again = [you(&json!([])), agent(2), you(&json!([])), agent(4)];
    assert_eq!(felt(&setup, &again), None, "and only once");

    let error = Turn {
        state: "error".to_owned(),
        note: Some("out of credit".to_owned()),
        ..Turn::default()
    };
    let row = state(&slice(&[], error)).unwrap();
    assert_eq!(
        (row.title.as_str(), row.failed),
        ("Failed · out of credit", true)
    );
    let ended = Turn {
        state: "ended".to_owned(),
        note: Some("closed".to_owned()),
        ..Turn::default()
    };
    let row = state(&slice(&[], ended)).unwrap();
    assert_eq!(
        (row.title.as_str(), row.note.as_deref()),
        ("Ended", Some("closed"))
    );
    assert_eq!(state(&slice(&[], Turn::default())), None);
}

#[test]
fn the_status_row_says_the_live_phrase_while_working_and_is_gone_once_the_reply_ends() {
    let doing = |state: &str, doing: Option<&str>| {
        let turn = Turn {
            state: state.to_owned(),
            doing: doing.map(str::to_owned),
            ..Turn::default()
        };
        status(&slice(&[you(&json!([]))], turn), Some(7))
    };
    let row = doing("working", Some("Running cargo test")).unwrap();
    assert_eq!(
        (row.phrase.as_str(), row.since),
        ("Running cargo test", Some(7))
    );
    assert_eq!(doing("working", None).unwrap().phrase, "Thinking…");
    assert_eq!(doing("done", None), None);
}

#[test]
fn reactions_tally_by_emoji_and_mark_the_owners() {
    let mut a = agent(2);
    a["reactions"] =
        json!([{ "by": "scout", "emoji": "👍" }, { "by": Item::OWNER, "emoji": "👍" }]);
    let mut b = agent(3);
    b["reactions"] = json!([{ "by": "scout", "emoji": "🎉" }]);
    let s = slice(&[a, b], Turn::default());
    let t = tally(s.items.iter());
    let shown: Vec<(&str, u32, bool)> = t
        .iter()
        .map(|t| (t.emoji.as_str(), t.count, t.mine))
        .collect();
    assert_eq!(shown, [("👍", 2, true), ("🎉", 1, false)]);
}
