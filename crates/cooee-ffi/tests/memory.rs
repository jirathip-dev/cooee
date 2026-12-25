#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

use axum::Router;
use axum::body::Bytes;
use axum::extract::Path;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use cooee_ffi::models::{DeviceClock, note_origin};
use cooee_proto::agents::Agent;
use cooee_proto::api::{NoteText, PersonaPanel, codec};
use cooee_proto::memory::Note;

use crate::common::{client, refused, serve};

const DAY: u64 = 86_400_000;
const NOW: u64 = 1_798_192_800_000;

fn answer<T: serde::Serialize>(body: &T) -> Response {
    let body = codec::encode(body).unwrap();
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], body).into_response()
}

fn note(id: &str, text: &str, by: &str, at: u64) -> Note {
    Note {
        id: id.into(),
        text: text.into(),
        by: by.into(),
        at,
    }
}

async fn change(Path(id): Path<String>, body: Bytes) -> Response {
    let NoteText { text } = codec::decode(&body).unwrap();
    if id == "gone" {
        let marked = [("cooee-error", "1")];
        let why = "That note is already gone.";
        return (StatusCode::BAD_REQUEST, marked, why).into_response();
    }
    answer(&Some(note(&id, &text, "owner", NOW)))
}

async fn panel() -> Response {
    answer(&PersonaPanel {
        persona: Agent::default(),
        routines: Vec::new(),
        notes: vec![
            note("a1", "Likes short answers", "persona", NOW - 9 * DAY),
            note("b2", "Sam is vegetarian", "owner", NOW - 5 * DAY),
            note("c3", "Prefers window seats", "persona", NOW - 4 * DAY),
        ],
        skills: Vec::new(),
        library: Vec::new(),
        teach: Vec::new(),
    })
}

async fn fake() -> String {
    let app = Router::new()
        .route("/api/v1/personas/ada/panel", get(panel))
        .route("/api/v1/personas/ada/memory/{id}", put(change));
    serve(app).await
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edited_note_comes_back_and_a_refused_one_says_why() {
    let c = client(&fake().await, Some("tok"));
    let edit = |id: &str| c.edit_memory("ada".into(), id.into(), "Likes tea".into());
    let kept = edit("a1").await.unwrap().unwrap();
    assert_eq!(
        (kept.id.as_str(), kept.text.as_str(), kept.by.as_str()),
        ("a1", "Likes tea", "owner")
    );
    let why = edit("gone").await.unwrap_err();
    assert_eq!(why, refused(400, "That note is already gone."));
    assert!(edit("../rules").await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_panel_lists_the_newest_note_first_and_each_says_where_it_came_from() {
    let c = client(&fake().await, Some("tok"));
    let notes = c.persona_panel("ada".into()).await.unwrap().notes;
    let clock = DeviceClock {
        now_ms: NOW,
        offset_min: 0,
    };
    let said: Vec<_> = notes
        .iter()
        .map(|n| (n.text.as_str(), note_origin(n, "Chief", clock)))
        .collect();
    let want = [
        ("Prefers window seats", "From a chat on Monday"),
        ("Sam is vegetarian", "You told Chief"),
        ("Likes short answers", "From a chat last week"),
    ];
    assert_eq!(said, want.map(|(text, from)| (text, from.to_owned())));
}
