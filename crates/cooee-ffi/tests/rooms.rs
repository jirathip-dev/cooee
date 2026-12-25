use std::sync::{Arc, Mutex};

use axum::{Json, Router, extract::State, routing::post};
use serde_json::{Value, json};

use crate::common::{client, serve};

type Heard = Arc<Mutex<Vec<Value>>>;

async fn create(State(heard): State<Heard>, Json(body): Json<Value>) -> Json<Value> {
    heard.lock().unwrap().push(body);
    Json(json!({ "id": "room" }))
}

async fn seat(State(heard): State<Heard>, Json(body): Json<Value>) -> Json<Value> {
    heard.lock().unwrap().push(body);
    Json(json!(["ada", "bo"]))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_group_is_made_and_its_bots_are_added_moved_and_removed() {
    let heard = Heard::default();
    let router = Router::new()
        .route("/api/v1/rooms", post(create))
        .route("/api/v1/threads/room/members", post(seat))
        .with_state(Arc::clone(&heard));
    let c = client(&serve(router).await, Some("tok"));
    let bots = vec!["ada".to_owned(), "bo".to_owned()];
    let id = c.create_group(String::new(), bots, "k1".into()).await;
    assert_eq!(id.unwrap(), "room");
    let room = || "room".to_owned();
    c.seat_bot(room(), "cy".into(), None).await.unwrap();
    c.seat_bot(room(), "cy".into(), Some(0)).await.unwrap();
    c.unseat_bot(room(), "ada".into()).await.unwrap();
    assert!(c.unseat_bot("../x".into(), "ada".into()).await.is_err());
    let want = [
        json!({ "title": "", "members": ["ada", "bo"], "random_id": "k1" }),
        json!({ "persona": "cy", "remove": false, "at": null }),
        json!({ "persona": "cy", "remove": false, "at": 0 }),
        json!({ "persona": "ada", "remove": true, "at": null }),
    ];
    assert_eq!(*heard.lock().unwrap(), want);
}
