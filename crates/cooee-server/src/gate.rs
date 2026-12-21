//! The layers around every route: the gate (only this cooee's names, then a paired device or an open call), request
//! timing for `perf.log`, `ETag`s on typed GETs, and gzip.

use std::{net::SocketAddr, sync::Arc};

use crate::http::{ApiError, Paired, Result, facts, if_none_match, now};
use axum::{
    body::{Body, HttpBody, to_bytes},
    extract::{ConnectInfo, MatchedPath, Request, State},
    http::{HeaderValue, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use cooee_core::{
    Devices,
    pairing::{Pass, pass},
};

/// Where the typed API lives; the gate reads paths below it.
pub const API: &str = "/api/v1";

mod gzip;
pub(crate) use gzip::gzip;

/// The gate's names and the paired devices.
pub(crate) struct Gate {
    pub(crate) names: Vec<String>,
    pub(crate) devices: Devices,
}

/// `path` below [`API`] (`/` alone when it is the root, unchanged when it isn't under it).
pub(crate) fn below(path: &str) -> &str {
    match path.strip_prefix(API) {
        Some("") => "/",
        Some(rest) if rest.starts_with('/') => rest,
        _ => path,
    }
}

/// The open calls past core's: the health check, the status heartbeat, and the HMAC-signed alerts webhook.
const OPEN: [&str; 3] = ["/health", "/status", "/hooks/alerts"];

/// Trusts `X-Forwarded-For` only from a loopback peer (Tailscale serve, or this Mac): a caller reaching cooee
/// directly is counted by its own address, so it can't get a fresh pairing-tries bucket per request. A
/// dual-stack listener sees an IPv4 peer as `::ffff:a.b.c.d`, so the peer is read in its canonical form. With
/// no peer known at all, the header is dropped rather than trusted.
fn own_address(req: &mut Request) {
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip().to_canonical());
    match peer {
        Some(ip) if ip.is_loopback() => {}
        Some(ip) => {
            if let Ok(v) = HeaderValue::from_str(&ip.to_string()) {
                req.headers_mut().insert("x-forwarded-for", v);
            }
        }
        None => {
            req.headers_mut().remove("x-forwarded-for");
        }
    }
}

pub(crate) async fn gate(State(gate): State<Arc<Gate>>, mut req: Request, next: Next) -> Response {
    own_address(&mut req);
    let path = below(req.uri().path()).to_owned();
    let uri_host = req.uri().host().map(str::to_owned);
    let passed = pass(
        (&gate.names, &gate.devices),
        &facts(req.headers()),
        (&path, uri_host.as_deref()),
        now(),
    );
    match passed {
        Pass::Paired(d) => {
            req.extensions_mut().insert(Paired(d));
            next.run(req).await
        }
        Pass::Open => next.run(req).await,
        Pass::Refused(401, _) if OPEN.contains(&path.as_str()) => next.run(req).await,
        Pass::Unpaired | Pass::Asking(_) => {
            let why = "pair this device first: run `cooee pair` on the machine";
            ApiError::said(StatusCode::UNAUTHORIZED, why).into_response()
        }
        Pass::Refused(status, why) => {
            let status = StatusCode::from_u16(status).unwrap_or(StatusCode::FORBIDDEN);
            ApiError::said(status, why).into_response()
        }
    }
}

pub(crate) async fn timing(req: Request, next: Next) -> Response {
    let start = cooee_core::clock::instant();
    let method = req.method().clone();
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map_or("(none)", |p| match p.as_str() {
            "" => "/",
            p => p,
        })
        .to_owned();
    let response = next.run(req).await;
    let status = response.status().as_u16();
    cooee_core::perf::request(method.as_str(), &route, status, start);
    response
}

/// The most of a response the server holds whole to squeeze or tag it; a bigger one, or one of unknown size, is
/// sent as it comes.
pub(crate) const HELD: usize = 16 << 20;

/// Whether `body` is known to fit in [`HELD`].
pub(crate) fn held(body: &Body) -> bool {
    let Ok(max) = u64::try_from(HELD) else {
        return false;
    };
    HttpBody::size_hint(body).upper().is_some_and(|n| n <= max)
}

pub(crate) async fn validators(req: Request, next: Next) -> Response {
    let get = req.method() == Method::GET;
    let asked: Vec<String> = if_none_match(req.headers())
        .into_iter()
        .map(str::to_owned)
        .collect();
    let response = next.run(req).await;
    let headers = response.headers();
    let typed = headers
        .get("content-type")
        .and_then(|k| k.to_str().ok())
        .is_some_and(|k| k.starts_with(cooee_core::api::codec::CONTENT_TYPE));
    if !get || response.status() != 200 || !typed || headers.contains_key("etag") {
        return response;
    }
    tag(response, &asked)
        .await
        .unwrap_or_else(IntoResponse::into_response)
}

pub(crate) fn not_modified(tag: &str) -> Result<Response> {
    Ok(Response::builder()
        .status(304)
        .header("ETag", format!("\"{tag}\""))
        .body(Body::empty())?)
}

async fn tag(response: Response, asked: &[String]) -> Result<Response> {
    let (mut parts, body) = response.into_parts();
    if !held(&body) {
        return Ok(Response::from_parts(parts, body));
    }
    let whole = to_bytes(body, HELD).await?;
    let tag = cooee_core::sha256(&whole);
    if asked.contains(&tag) {
        return not_modified(&tag);
    }
    parts
        .headers
        .insert("etag", HeaderValue::try_from(format!("\"{tag}\""))?);
    Ok(Response::from_parts(parts, Body::from(whole)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::header;

    fn forwarded(peer: Option<&str>) -> Option<String> {
        let mut req = Request::builder()
            .header("x-forwarded-for", "1.2.3.4")
            .body(Body::empty())
            .unwrap();
        if let Some(p) = peer {
            req.extensions_mut()
                .insert(ConnectInfo(p.parse::<SocketAddr>().unwrap()));
        }
        own_address(&mut req);
        header(req.headers(), "x-forwarded-for").map(str::to_owned)
    }

    #[test]
    fn only_a_loopback_peer_is_trusted_to_say_who_it_forwards() {
        assert_eq!(forwarded(Some("127.0.0.1:9")).as_deref(), Some("1.2.3.4"));
        assert_eq!(forwarded(Some("[::1]:9")).as_deref(), Some("1.2.3.4"));
        assert_eq!(forwarded(Some("10.0.0.7:9")).as_deref(), Some("10.0.0.7"));
    }

    #[test]
    fn a_dual_stack_loopback_peer_is_trusted_and_its_remote_peers_are_named_plainly() {
        let mapped = Some("[::ffff:127.0.0.1]:9");
        assert_eq!(forwarded(mapped).as_deref(), Some("1.2.3.4"));
        let remote = Some("[::ffff:10.0.0.7]:9");
        assert_eq!(forwarded(remote).as_deref(), Some("10.0.0.7"));
    }

    #[test]
    fn with_no_known_peer_the_forwarded_header_is_dropped() {
        assert_eq!(forwarded(None), None);
    }

    #[test]
    fn a_path_below_the_api_is_read_without_its_prefix() {
        assert_eq!(below("/api/v1/pair"), "/pair");
        assert_eq!(below("/api/v1"), "/");
        assert_eq!(below("/api/v1x/pair"), "/api/v1x/pair");
        assert_eq!(below("/pair"), "/pair");
    }
}
