//! The client against a small fake cooee: health with this device's kind, pairing that keeps the cookie's token,
//! a thread stream that types its events and ends on `reset`, a refused stream, and an offscreen bird.
#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

mod common;

use axum::Router;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use common::{Ear, Heard, client, refused, serve, until_end};
use cooee_core::api::{Health, PairCode, PairOutcome, codec};
use cooee_core::{BirdMood, BirdSpecies};
use cooee_ffi::birds::{BirdOffscreen, StageFrame};
use cooee_ffi::models::PairResult;
use cooee_ffi::{FfiError, StreamEvent};

const EVENTS: &str =
    "id: 1\nevent: text\ndata: {\"text\":\"hi\"}\n\n: ping\n\nid: 2\nevent: reset\ndata: {}\n\n";

async fn health(headers: HeaderMap) -> Response {
    if headers.get("cooee-device").is_none_or(|v| v != "Mac") {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let body = codec::encode(&Health {
        ok: true,
        version: "9.9.9".into(),
    })
    .unwrap_or_default();
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], body).into_response()
}

async fn pair(body: axum::body::Bytes) -> Response {
    let Ok(PairCode { code }) = codec::decode(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if code == "123456" {
        let body = codec::encode(&PairOutcome::Paired).unwrap_or_default();
        return ([(header::SET_COOKIE, "cooee=tok; Path=/; HttpOnly")], body).into_response();
    }
    let body = codec::encode(&PairOutcome::Wrong { left: 2 }).unwrap_or_default();
    (StatusCode::FORBIDDEN, body).into_response()
}

async fn events(headers: HeaderMap) -> Response {
    let paired = headers
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|c| c.contains("cooee=tok"));
    if !paired {
        return (StatusCode::FORBIDDEN, [("cooee-error", "1")], "Pair first.").into_response();
    }
    ([(header::CONTENT_TYPE, "text/event-stream")], EVENTS).into_response()
}

/// A fake server's URL.
async fn fake() -> String {
    let app = Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/pair", post(pair))
        .route("/api/v1/threads/{id}/events", get(events));
    serve(app).await
}

#[tokio::test(flavor = "multi_thread")]
async fn health_names_the_device_and_pairing_keeps_the_token() {
    let url = fake().await;
    let c = client(&url, None);
    assert_eq!(c.health().await.unwrap().version, "9.9.9");
    assert_eq!(
        c.pair("12-34 56".into()).await.unwrap(),
        PairResult::Paired {
            token: "tok".into()
        }
    );
    assert_eq!(c.server().token.as_deref(), Some("tok"));
    let fresh = client(&url, None);
    assert_eq!(
        fresh.pair("000000".into()).await.unwrap(),
        PairResult::Wrong { left: 2 }
    );
    assert_eq!(fresh.server().token, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_thread_stream_types_its_events_and_ends_on_reset() {
    let url = fake().await;
    let (ear, rx) = Ear::new();
    let sub = client(&url, Some("tok"))
        .events("t 1".into(), String::new(), ear)
        .unwrap();
    let want = [
        Heard::Event(StreamEvent::Text { text: "hi".into() }),
        Heard::Event(StreamEvent::Reset),
        Heard::End(None),
    ];
    assert_eq!(until_end(&rx), want);
    sub.cancel();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_stream_ends_with_the_servers_words() {
    let url = fake().await;
    let (ear, rx) = Ear::new();
    let _sub = client(&url, None)
        .events("t1".into(), String::new(), ear)
        .unwrap();
    assert_eq!(
        until_end(&rx),
        [Heard::End(Some(refused(403, "Pair first.")))]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unreachable_server_is_a_network_error() {
    let c = client("http://127.0.0.1:1", None);
    assert!(matches!(c.health().await, Err(FfiError::Network { .. })));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_offscreen_bird_is_drawn_at_its_size_and_no_larger_than_it_was_opened_for() {
    let Ok(birds) = BirdOffscreen::new(256).await else {
        eprintln!("skipped: no GPU adapter on this host");
        return;
    };
    let frame = StageFrame {
        species: BirdSpecies::Galah,
        colorway: 0,
        mood: BirdMood::Idle,
        elapsed_secs: 0.5,
        audio_level: 0.0,
        dark: false,
    };
    assert!(birds.max_side() <= 256);
    let image = birds.bird(frame, 96, 64).await.unwrap();
    assert_eq!(
        (image.width, image.height, image.rgba.len()),
        (96, 64, 96 * 64 * 4)
    );
    assert!(
        image.rgba.iter().skip(3).step_by(4).any(|&alpha| alpha > 0),
        "nothing was drawn"
    );
    assert!(matches!(
        birds.bird(frame, 257, 64).await,
        Err(FfiError::Birds { .. })
    ));
}
