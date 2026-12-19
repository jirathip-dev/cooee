//! Pairing by request against a fake cooee: asking shows the check word, a claim polls `Waiting` then `Paired`
//! (keeping the cookie's token), cancelling says what the server said, and a `Paired` without a cookie is an
//! error that keeps the token already held. A pairing Swift cancelled before it answered keeps no token, one that
//! answered while Swift had stopped awaiting it keeps the token (the server already paired), a `404`
//! from a host that isn't cooee is a refusal (not a decode error), and a token that can't be a header isn't retried.
#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

mod common;

use axum::Router;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use common::{client, serve};
use cooee_core::api::{ClaimRef, ClaimState, PairAsked, PairCode, PairOutcome, Said, codec};
use cooee_ffi::FfiError;
use cooee_ffi::models::ClaimResult;

const COOKIE: (header::HeaderName, &str) = (header::SET_COOKIE, "cooee=tok; Path=/; HttpOnly");

async fn request() -> Response {
    let asked = PairAsked {
        word: "otter".into(),
        claim: "c1".into(),
    };
    codec::encode(&asked).unwrap().into_response()
}

async fn claim(body: axum::body::Bytes) -> Response {
    let ClaimRef { claim } = codec::decode(&body).unwrap();
    match claim.as_str() {
        "c1" => ([COOKIE], codec::encode(&ClaimState::Paired).unwrap()).into_response(),
        "bare" => codec::encode(&ClaimState::Paired).unwrap().into_response(),
        "slow" => {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            ([COOKIE], codec::encode(&ClaimState::Paired).unwrap()).into_response()
        }
        "missing" => StatusCode::NOT_FOUND.into_response(),
        _ => (
            StatusCode::ACCEPTED,
            codec::encode(&ClaimState::Waiting).unwrap(),
        )
            .into_response(),
    }
}

async fn cancel(body: axum::body::Bytes) -> Response {
    let ClaimRef { claim } = codec::decode(&body).unwrap();
    codec::encode(&Said::new(format!("{claim} cancelled")))
        .unwrap()
        .into_response()
}

/// Pairs every code, but never sets the cookie.
async fn pair(body: axum::body::Bytes) -> Response {
    let PairCode { .. } = codec::decode(&body).unwrap();
    codec::encode(&PairOutcome::Paired).unwrap().into_response()
}

async fn fake() -> String {
    let app = Router::new()
        .route("/api/v1/pair", post(pair))
        .route("/api/v1/pair/request", post(request))
        .route("/api/v1/pair/claim", post(claim))
        .route("/api/v1/pair/cancel", post(cancel));
    serve(app).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_shows_its_word_and_its_claim_pairs_once_answered() {
    let c = client(&fake().await, None);
    let asked = c.pair_request().await.unwrap();
    assert_eq!((asked.word.as_str(), asked.claim.as_str()), ("otter", "c1"));
    assert_eq!(
        c.pair_claim("later".into()).await.unwrap(),
        ClaimResult::Waiting
    );
    assert_eq!(c.server().token, None);
    assert_eq!(
        c.pair_claim(asked.claim).await.unwrap(),
        ClaimResult::Paired {
            token: "tok".into()
        }
    );
    assert_eq!(c.server().token.as_deref(), Some("tok"));
    assert_eq!(c.pair_cancel("c2".into()).await.unwrap(), "c2 cancelled");
}

#[tokio::test(flavor = "multi_thread")]
async fn paired_without_a_cookie_is_an_error_and_keeps_the_token_held() {
    let c = client(&fake().await, Some("old"));
    assert!(matches!(
        c.pair_claim("bare".into()).await,
        Err(FfiError::Unpaired { .. })
    ));
    assert!(matches!(
        c.pair("123456".into()).await,
        Err(FfiError::Unpaired { .. })
    ));
    assert_eq!(c.server().token.as_deref(), Some("old"));
    let spent = c.pair("123456".into()).await.unwrap_err();
    assert!(!spent.retryable(), "a spent code can't pair on a retry");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_pairing_keeps_no_token() {
    let c = client(&fake().await, None);
    let call = c.pair_claim("slow".into());
    let cancelled = tokio::time::timeout(std::time::Duration::from_millis(50), call).await;
    assert!(
        cancelled.is_err(),
        "the claim answered before it was cancelled"
    );
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    assert_eq!(c.server().token, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pairing_that_answered_keeps_its_token_though_nobody_awaited_the_answer() {
    let c = client(&fake().await, None);
    {
        let mut call = std::pin::pin!(c.pair_claim("slow".into()));
        let started =
            tokio::time::timeout(std::time::Duration::from_millis(50), call.as_mut()).await;
        assert!(started.is_err(), "the claim answered before it was left");
        // Swift stops awaiting: the answer lands with nobody polling, then the call is dropped.
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    }
    assert_eq!(c.server().token.as_deref(), Some("tok"));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unmarked_404_is_a_refusal_not_a_typed_answer() {
    let c = client(&fake().await, None);
    assert_eq!(
        c.pair_claim("missing".into()).await,
        Err(FfiError::Http {
            status: 404,
            text: String::new()
        })
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_token_that_cant_be_a_header_fails_locally_and_isnt_retried() {
    let c = client(&fake().await, None);
    c.set_token(Some("bad\ntoken".into()));
    let e = c.pair_request().await.unwrap_err();
    assert!(matches!(e, FfiError::Local { .. }), "{e:?}");
    assert!(!e.retryable());
}
