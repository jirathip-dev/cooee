//! The typed API Rust callers use (the GPUI desktop): a `GET` decoded into core's own type with the cookie sent, a
//! `POST` sending core's body, and a refusal kept as the server's words.
#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

use axum::Router;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use cooee_proto::api::{Home, Said, codec};

use crate::common::{client, refused, serve};

fn paired(headers: &HeaderMap) -> bool {
    headers
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|c| c.contains("cooee=tok"))
}

async fn home(headers: HeaderMap) -> Response {
    if !paired(&headers) {
        return (
            StatusCode::UNAUTHORIZED,
            [("cooee-error", "1")],
            "Pair first.",
        )
            .into_response();
    }
    let body = r#"{"threads":[{"id":"t1","title":"Kestrel Q3","agent":"codex","account":"","profile":"","persona":"analyst","persona_name":"Analyst","persona_role":"","folder":"/tmp","state":"working","last":"Adding up","at":5,"unread":true,"unseen":2,"archived":false,"setup":false}],"personas":[]}"#;
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], body).into_response()
}

async fn echo(body: axum::body::Bytes) -> Response {
    let said: Said = codec::decode(&body).unwrap();
    let body = codec::encode(&Said {
        text: format!("got {}", said.text),
    })
    .unwrap();
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], body).into_response()
}

async fn fake() -> String {
    let app = Router::new()
        .route("/api/v1/home", get(home))
        .route("/api/v1/echo", post(echo));
    serve(app).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_typed_get_decodes_cores_own_answer() {
    let url = fake().await;
    let home: Home = client(&url, Some("tok")).get_typed("/home").await.unwrap();
    let first = home.threads.first().unwrap();
    assert_eq!(first.title, "Kestrel Q3");
    assert_eq!(first.unseen, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_typed_post_sends_cores_body() {
    let url = fake().await;
    let said: Said = client(&url, Some("tok"))
        .post_typed("/echo", Said { text: "hi".into() })
        .await
        .unwrap();
    assert_eq!(said.text, "got hi");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_typed_call_keeps_a_refusal() {
    let url = fake().await;
    let err = client(&url, None)
        .get_typed::<Home>("/home")
        .await
        .unwrap_err();
    assert_eq!(err, refused(401, "Pair first."));
}
