use crate::common::{client, serve};
use axum::{
    Json, Router,
    extract::Query,
    http::{HeaderMap, header},
    routing::get,
};
use cooee_proto::api::{Find, SliceQuery};
use serde_json::{Value, json};

async fn search(headers: HeaderMap, Query(f): Query<Find>) -> Json<Value> {
    assert!(
        headers
            .get(header::COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("cooee=tok")
    );
    assert_eq!(f.q, "🐦 & 50% C++ #4?");
    assert_eq!(f.thread.as_deref(), Some("s1"));
    let hit = |id| json!({"thread":id,"item":101,"at":345,"who":"owner","snippet":"🐦 C++","marks":[[2,5]]});
    Json(json!([hit("s2"), hit("s1"), hit("s1")]))
}

async fn around(Query(q): Query<SliceQuery>) -> Json<Value> {
    assert_eq!(q.before, Some(24));
    assert_eq!(q.after, Some(24));
    assert!(q.around.is_some());
    Json(json!({"items":[
        {"id":100,"kind":"note","text":"internal","at":1},
        {"id":101,"kind":"you","random_id":"a","text":"🐦 C++","at":2},
        {"id":102,"kind":"agent","stop_reason":"end_turn","text":"OK","at":3}],
        "turn":{"state":"done","text":""},"skipped_before":97,"skipped_after":240,
        "cursor":"mock.3","waiting":null,"queue":[]}))
}

#[tokio::test(flavor = "multi_thread")]
async fn search_uses_cookie_escapes_terms_and_jumps_without_advancing_read_progress() {
    let router = Router::new()
        .route("/api/v1/search", get(search))
        .route("/api/v1/threads/s1/messages", get(around));
    let c = client(&serve(router).await, Some("tok"));
    let hits = c
        .search_messages(" 🐦 & 50% C++ #4? ".into(), Some("s1".into()))
        .await
        .unwrap();
    assert_eq!(hits.len(), 1);
    let hit = &hits[0];
    assert_eq!(hit.thread, "s1");
    assert_eq!(hit.parts[1].text, "C++");
    assert!(hit.parts[1].marked);
    let lines = c
        .message_context(hit.thread.clone(), hit.item)
        .await
        .unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].who, "owner");
    assert_eq!(lines[1].text, "OK");
    assert!(c.message_context(hit.thread.clone(), 99).await.is_err());
    assert!(c.message_context("../else".into(), 101).await.is_err());
    let empty = c.search_messages(" ".into(), None).await.unwrap();
    assert_eq!(empty, []);
    assert!(c.search_messages("word ".repeat(1200), None).await.is_err());
}
