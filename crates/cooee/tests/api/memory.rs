use cooee_core::{agents::Agent, api::Said, memory::Note};
use serde_json::json;

use crate::{served, support::Cooee};

fn ada(cooee: &Cooee) -> Agent {
    cooee.post("/personas", &json!({ "name": "Ada", "agent": "fake-acp" }))
}

#[test]
fn a_personas_memory_and_the_owners_facts_are_added_replaced_dropped_and_cleared() {
    let (cooee, _shed) = served("api-memory", "");
    ada(&cooee);
    let note: Option<Note> = cooee.post("/personas/ada/memory", &json!({ "text": "Likes tea." }));
    let note = note.expect("a note");
    let path = format!("/personas/ada/memory/{}", note.id);
    let r = cooee.send("PUT", &path, &[], &json!({ "text": "Likes green tea." }));
    assert_eq!(r.status, 200, "{}", r.text());
    let notes: Vec<Note> = cooee.typed("/personas/ada/memory");
    assert_eq!(
        notes.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(),
        ["Likes green tea."]
    );
    let id = notes[0].id.clone();
    let r = cooee.send(
        "DELETE",
        &format!("/personas/ada/memory/{id}"),
        &[],
        &json!({}),
    );
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(cooee.typed::<Vec<Note>>("/personas/ada/memory"), []);
    let _: Option<Note> = cooee.post("/owner/memory", &json!({ "text": "Lives in Sydney." }));
    let facts: Vec<Note> = cooee.typed("/owner/memory");
    assert_eq!(facts.len(), 1);
    let r = cooee.send("DELETE", "/owner/memory", &[], &json!({}));
    assert_eq!(r.typed::<Said>().text, "cleared");
    assert_eq!(cooee.typed::<Vec<Note>>("/owner/memory"), []);
}

#[test]
fn a_refused_edit_says_why_in_words_and_keeps_the_note() {
    let (cooee, _shed) = served("api-memory-refused", "");
    ada(&cooee);
    let note: Option<Note> = cooee.post("/personas/ada/memory", &json!({ "text": "Likes tea." }));
    let note = note.expect("a note");
    assert_eq!(note.by, "owner");
    let put = |id: &str, text: &str| {
        let path = format!("/personas/ada/memory/{id}");
        let r = cooee.send("PUT", &path, &[], &json!({ "text": text }));
        assert_eq!(r.status, 400, "{}", r.text());
        r.text()
    };
    let gone = put("nope", "Likes milk.");
    assert!(gone.contains("That note is already gone."), "{gone}");
    let long = put(&note.id, &"x".repeat(2001));
    assert!(long.contains("Memory holds 2000 characters"), "{long}");
    assert_eq!(cooee.typed::<Vec<Note>>("/personas/ada/memory"), [note]);
    let r = cooee.send("DELETE", "/personas/ada/memory", &[], &json!({}));
    assert_eq!(r.typed::<Said>().text, "cleared");
    assert_eq!(cooee.typed::<Vec<Note>>("/personas/ada/memory"), []);
}
