//! `[hooks] bind`'s own listener (legacy `routines/hooks.rs`): `POST /hooks/github`, `POST /hooks/in/{id}`,
//! `POST /hooks/mail/{persona}` and `POST /hooks/alerts`, each signed and answered by core's routines runner;
//! no gate, no devices, no other route, so the public webhook URL reaches nothing else.

use std::{io, net::SocketAddr, sync::Arc};

use axum::{
    Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Path, State},
    http::HeaderMap,
    response::Response,
    routing::post,
};
use cooee_core::routines::runtime::Runner;

use crate::{
    Hub,
    http::{ApiError, Result, header, now},
};

type Hooked = Arc<Runner<Hub>>;

fn answer((status, text): (u16, String)) -> Result<Response> {
    Ok(Response::builder().status(status).body(Body::from(text))?)
}

fn h(headers: &HeaderMap, name: &str) -> String {
    header(headers, name).unwrap_or_default().to_owned()
}

async fn github(State(r): State<Hooked>, headers: HeaderMap, body: Bytes) -> Result<Response> {
    let named = (
        h(&headers, "x-github-event"),
        h(&headers, "x-github-delivery"),
        h(&headers, "x-hub-signature-256"),
    );
    let done =
        tokio::task::spawn_blocking(move || r.hook((&named.0, &named.1, &named.2), &body, now()));
    answer(done.await.unwrap_or_else(|e| (500, e.to_string())))
}

type Answered = fn(&Hooked, &str, (&str, &str), &[u8], u64) -> (u16, String);

async fn signed(
    (r, id, headers): (Hooked, String, &HeaderMap),
    body: Bytes,
    answered: Answered,
) -> Result<Response> {
    let (key, sig) = (h(headers, "idempotency-key"), h(headers, "x-signature-256"));
    let done = tokio::task::spawn_blocking(move || answered(&r, &id, (&key, &sig), &body, now()));
    answer(done.await.unwrap_or_else(|e| (500, e.to_string())))
}

async fn inbound(
    State(r): State<Hooked>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response> {
    signed((r, id, &headers), body, Runner::inbound).await
}

async fn mail(
    State(r): State<Hooked>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response> {
    signed((r, id, &headers), body, Runner::mail_in).await
}

pub(crate) async fn alerts(
    State(r): State<Hooked>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response> {
    let (key, sig) = (
        h(&headers, "idempotency-key"),
        h(&headers, "x-signature-256"),
    );
    let done = tokio::task::spawn_blocking(move || r.alerts_in((&key, &sig), &body, now()));
    answer(done.await.unwrap_or_else(|e| (500, e.to_string())))
}

/// The hooks' router.
pub(crate) fn router(runner: Hooked) -> Router {
    Router::new()
        .route("/hooks/github", post(github))
        .route("/hooks/in/{id}", post(inbound))
        .route("/hooks/mail/{id}", post(mail))
        .route("/hooks/alerts", post(alerts))
        .fallback(async || ApiError::not_found())
        .layer(DefaultBodyLimit::max(2 << 20))
        .with_state(runner)
}

/// Serves the hooks on `bind` (on the running tokio runtime) until the server stops (`until`).
pub(crate) fn listen(
    runner: &Hooked,
    bind: SocketAddr,
    until: crate::stop::Until,
) -> io::Result<()> {
    let listener = std::net::TcpListener::bind(bind)?;
    listener.set_nonblocking(true)?;
    let listener = tokio::net::TcpListener::from_std(listener)?;
    tokio::spawn(crate::serve::served(
        listener,
        router(Arc::clone(runner)),
        until,
    ));
    Ok(())
}
