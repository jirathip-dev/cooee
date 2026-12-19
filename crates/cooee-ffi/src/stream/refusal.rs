//! A refused stream's body, read only for its words: at most [`MAX_REFUSAL`] bytes within a budget, so a huge or
//! stalled error body can't hold an extension's memory or a reconnect.

use std::time::Duration;

/// The most of a refusal's body kept: far above any words the server sends.
pub(super) const MAX_REFUSAL: usize = 64 << 10;

/// How long reading a refusal's body may take before what came is used.
pub(super) const BUDGET: Duration = Duration::from_secs(5);

/// Up to [`MAX_REFUSAL`] bytes of `response`'s body, whatever arrived within `budget`.
pub(super) async fn body(mut response: reqwest::Response, budget: Duration) -> Vec<u8> {
    let mut body = Vec::new();
    let read = async {
        while let Ok(Some(chunk)) = response.chunk().await {
            body.extend_from_slice(&chunk);
            if body.len() >= MAX_REFUSAL {
                break;
            }
        }
    };
    let _ = tokio::time::timeout(budget, read).await;
    body.truncate(MAX_REFUSAL);
    body
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;
    use axum::body::{Body, Bytes};
    use axum::routing::get;
    use futures_util::stream::{self, StreamExt};
    use std::convert::Infallible;
    use std::time::Instant;

    /// `/huge` answers 1 MiB, `/stalled` a few bytes then nothing.
    async fn server() -> String {
        let app = axum::Router::new()
            .route("/huge", get(|| async { vec![b'x'; 1 << 20] }))
            .route(
                "/stalled",
                get(|| async {
                    let first =
                        stream::iter([Ok::<_, Infallible>(Bytes::from_static(b"Pair first."))]);
                    Body::from_stream(first.chain(stream::pending()))
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        url
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_huge_body_is_capped_and_a_stalled_one_ends_at_the_budget() {
        let url = server().await;
        let huge = reqwest::get(format!("{url}/huge")).await.unwrap();
        assert_eq!(body(huge, BUDGET).await.len(), MAX_REFUSAL);
        let stalled = reqwest::get(format!("{url}/stalled")).await.unwrap();
        let started = Instant::now();
        assert_eq!(
            body(stalled, Duration::from_millis(200)).await,
            b"Pair first."
        );
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
