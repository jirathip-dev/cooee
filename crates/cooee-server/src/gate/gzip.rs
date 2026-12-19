//! Gzip for text answers: only whole `200`-style bodies to a `GET`/`POST`-like call that accepts it. A `HEAD`
//! answer, a partial (`206` or `Content-Range`) answer and a bodiless one are sent as they are, so a range
//! client's byte offsets still describe the bytes it gets.

use std::io::Write;

use axum::{
    body::{Body, to_bytes},
    extract::Request,
    http::{HeaderMap, HeaderValue, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use flate2::write::GzEncoder;

use super::{HELD, held};
use crate::http::Result;

/// The `q` of each coding in an `Accept-Encoding` value, by lower-cased name; a `q` that isn't a number from 0 to 1
/// counts as 0, so a garbled entry refuses its coding rather than leaving it to a `*`.
fn codings(value: &str) -> impl Iterator<Item = (String, f32)> + '_ {
    value.split(',').filter_map(|e| {
        let mut parts = e.split(';').map(str::trim);
        let name = parts.next().filter(|n| !n.is_empty())?.to_ascii_lowercase();
        let q = parts
            .find_map(|p| p.strip_prefix("q=").or_else(|| p.strip_prefix("Q=")))
            .map_or(1.0, |q| {
                let q = q.parse::<f32>().ok();
                q.filter(|q| (0.0..=1.0).contains(q)).unwrap_or(0.0)
            });
        Some((name, q))
    })
}

/// Whether `headers` accept gzip, every `Accept-Encoding` line read as one list: a `gzip` entry decides; without
/// one, a `*` entry does.
fn accepts_gzip(headers: &HeaderMap) -> bool {
    let lines = headers.get_all("accept-encoding").iter();
    let value = lines
        .filter_map(|v| v.to_str().ok())
        .collect::<Vec<_>>()
        .join(",");
    let q = |name: &str| codings(&value).find(|(n, _)| n == name).map(|(_, q)| q);
    q("gzip").or_else(|| q("*")).is_some_and(|q| q > 0.0)
}

/// Whether `req` gets a squeezed answer: never for `HEAD`, whose headers would then describe a body never sent.
fn accepts(req: &Request) -> bool {
    req.method() != Method::HEAD && accepts_gzip(req.headers())
}

pub(crate) async fn gzip(req: Request, next: Next) -> Response {
    let accepts = accepts(&req);
    compress(accepts, next.run(req).await).await
}

/// Whether `response` is a whole body that may be squeezed: not partial and not bodiless.
fn whole(response: &Response) -> bool {
    let status = response.status();
    let bodiless = [StatusCode::NO_CONTENT, StatusCode::NOT_MODIFIED].contains(&status);
    status != StatusCode::PARTIAL_CONTENT
        && !bodiless
        && !response.headers().contains_key("content-range")
}

/// `response`, squeezed when the caller `accepts` gzip and it is whole text worth squeezing; such a response
/// varies by `Accept-Encoding` whether or not it is squeezed this time.
async fn compress(accepts: bool, mut response: Response) -> Response {
    let kind = response.headers().get("content-type");
    let kind = kind.and_then(|k| k.to_str().ok()).unwrap_or("");
    let text = kind.starts_with("text/") && !kind.starts_with("text/event-stream");
    let squeezable = text
        || [cooee_core::api::codec::CONTENT_TYPE, "image/svg+xml"]
            .iter()
            .any(|k| kind.starts_with(k));
    if !squeezable || !whole(&response) || response.headers().contains_key("content-encoding") {
        return response;
    }
    if !varies_by_encoding(response.headers()) {
        let vary = HeaderValue::from_static("accept-encoding");
        response.headers_mut().append("vary", vary);
    }
    if !accepts {
        return response;
    }
    squeeze(response)
        .await
        .unwrap_or_else(IntoResponse::into_response)
}

/// Whether `headers` already say the response varies by `Accept-Encoding` (or by everything, `*`).
fn varies_by_encoding(headers: &HeaderMap) -> bool {
    headers
        .get_all("vary")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .any(|v| v == "*" || v.eq_ignore_ascii_case("accept-encoding"))
}

async fn squeeze(response: Response) -> Result<Response> {
    let (mut parts, body) = response.into_parts();
    if !held(&body) {
        return Ok(Response::from_parts(parts, body));
    }
    let whole = to_bytes(body, HELD).await?;
    if whole.len() <= 1024 {
        return Ok(Response::from_parts(parts, Body::from(whole)));
    }
    // Squeezing up to [`HELD`] bytes is CPU work: it runs off the async threads.
    let zipped = tokio::task::spawn_blocking(move || {
        let mut zip = GzEncoder::new(Vec::new(), flate2::Compression::default());
        zip.write_all(&whole)?;
        zip.finish()
    })
    .await??;
    let headers = &mut parts.headers;
    headers.remove("content-length");
    headers.insert("content-encoding", HeaderValue::from_static("gzip"));
    if let Some(tag) = headers.get("etag").and_then(|t| t.to_str().ok())
        && !tag.starts_with("W/")
    {
        let weak = HeaderValue::try_from(format!("W/{tag}"))?;
        headers.insert("etag", weak);
    }
    Ok(Response::from_parts(parts, Body::from(zipped)))
}

#[cfg(test)]
mod tests;
