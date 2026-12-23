//! The HTTP side's shared pieces: the [`AppState`] every route reads, [`ApiError`] (a plain-text body, `cooee-error:
//! 1` when cooee itself said it), and the [`Json`] extractor and response, which cross the network through core's
//! [`codec`] so no route names the wire format.

use std::{convert::Infallible, future::ready, io, path::PathBuf, sync::Arc};

use axum::{
    extract::{FromRef, FromRequest, FromRequestParts, OptionalFromRequestParts, Request},
    http::{HeaderMap, HeaderValue, StatusCode, header::CONTENT_TYPE, request::Parts},
    response::{IntoResponse, Response},
};
use cooee_core::{
    Config, Device, Devices, ShedError,
    api::codec,
    connectors::Connectors,
    logins::Logins,
    pairing::{Headers, Pairing},
    routines::runtime::Runner,
};
use serde::{Serialize, de::DeserializeOwned};

use crate::{Hub, HubError, recipe::Data, turns::Turns};

pub(crate) type Result<T, E = ApiError> = std::result::Result<T, E>;

/// What every route reads.
#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) hub: Arc<Hub>,
    pub(crate) runner: Arc<Runner<Hub>>,
    pub(crate) logins: Arc<Logins>,
    pub(crate) config: Arc<Config>,
    pub(crate) connectors: Arc<Connectors>,
    pub(crate) pairing: Arc<Pairing>,
    pub(crate) data: Arc<Data>,
    /// Crash JSONL file path (`~/.local/state/cooee/crashes.jsonl`).
    pub(crate) crashes: PathBuf,
    /// When this server started (Unix ms).
    pub(crate) started: u64,
}

impl AppState {
    /// What a turn runs on.
    pub(crate) fn turns(&self) -> Turns {
        Turns {
            hub: Arc::clone(&self.hub),
            logins: Arc::clone(&self.logins),
            data: Arc::clone(&self.data),
        }
    }

    /// The paired devices.
    pub(crate) fn devices(&self) -> Devices {
        Devices::new(&self.data.0)
    }
}

impl FromRef<AppState> for Arc<Hub> {
    fn from_ref(s: &AppState) -> Self {
        Arc::clone(&s.hub)
    }
}

impl FromRef<AppState> for Arc<Runner<Hub>> {
    fn from_ref(s: &AppState) -> Self {
        Arc::clone(&s.runner)
    }
}

/// A failed call: its status and plain-text reason.
#[derive(Debug)]
pub(crate) struct ApiError {
    status: StatusCode,
    text: String,
    own: bool,
}

impl ApiError {
    /// cooee's own refusal: the app shows `text` as is.
    pub(crate) fn said(status: StatusCode, text: impl Into<String>) -> Self {
        Self {
            status,
            text: text.into(),
            own: true,
        }
    }

    pub(crate) fn bad_request(why: impl std::fmt::Display) -> Self {
        Self::framework(StatusCode::BAD_REQUEST, format!("bad request: {why}"))
    }

    pub(crate) fn not_found() -> Self {
        Self::framework(StatusCode::NOT_FOUND, "not found")
    }

    fn internal() -> Self {
        Self::framework(StatusCode::INTERNAL_SERVER_ERROR, "internal server error")
    }

    fn framework(status: StatusCode, text: impl Into<String>) -> Self {
        Self {
            status,
            text: text.into(),
            own: false,
        }
    }

    fn rejected(status: StatusCode, why: impl std::fmt::Display) -> Self {
        if status == StatusCode::PAYLOAD_TOO_LARGE {
            Self::framework(status, "content too large")
        } else {
            Self::bad_request(why)
        }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut response = (self.status, self.text).into_response();
        if self.own {
            let one = HeaderValue::from_static("1");
            response.headers_mut().insert("cooee-error", one);
        }
        response
    }
}

impl From<HubError> for ApiError {
    fn from(e: HubError) -> Self {
        let (status, body) = match e {
            e @ HubError::NoThread(_) => (StatusCode::NOT_FOUND, e.to_string()),
            e @ HubError::Refused(_) => (StatusCode::BAD_REQUEST, e.to_string()),
            e @ HubError::Stale(_) => (StatusCode::CONFLICT, e.to_string()),
            HubError::Shed(e) if let Some(said) = cooee_core::Shed::all_limited(&e) => {
                (StatusCode::TOO_MANY_REQUESTS, said)
            }
            HubError::Shed(e)
                if e.code() == Some(cooee_core::shed_proto::ErrorCode::NoSuchTerminal) =>
            {
                let gone = "Not delivered: this thread's agent is gone.";
                (StatusCode::GONE, gone.to_owned())
            }
            HubError::Shed(e @ (ShedError::Rpc(_) | ShedError::Bad(_))) => {
                cooee_core::note!("cooee: {e}");
                let doctor = "shed couldn't do that: run cooee doctor on the Mac.";
                (StatusCode::BAD_GATEWAY, doctor.to_owned())
            }
            e @ HubError::Shed(_) => (StatusCode::BAD_GATEWAY, e.to_string()),
            e @ HubError::Store(_) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        };
        Self::said(status, body)
    }
}

macro_rules! internal {
    ($($t:ty),*) => {$(
        impl From<$t> for ApiError {
            fn from(_: $t) -> Self {
                Self::internal()
            }
        }
    )*};
}

internal!(
    io::Error,
    tokio::task::JoinError,
    axum::Error,
    axum::http::Error,
    axum::http::header::InvalidHeaderValue,
    axum::http::status::InvalidStatusCode,
    codec::CodecError
);

/// A typed body: decoded from a request and encoded into a response through core's codec.
pub(crate) struct Json<T>(pub(crate) T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for Json<T> {
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self> {
        let kind = header(req.headers(), "content-type").unwrap_or_default();
        let kind = kind.split(';').next().unwrap_or_default().trim();
        if !kind.eq_ignore_ascii_case(codec::CONTENT_TYPE) {
            let want = codec::CONTENT_TYPE;
            let why = format!("expected request with `Content-Type: {want}`");
            return Err(ApiError::rejected(StatusCode::UNSUPPORTED_MEDIA_TYPE, why));
        }
        let bytes = axum::body::Bytes::from_request(req, state)
            .await
            .map_err(|e| ApiError::rejected(e.status(), e.body_text()))?;
        codec::decode(&bytes)
            .map(Self)
            .map_err(|e| ApiError::bad_request(format!("invalid body: {e}")))
    }
}

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        match codec::encode(&self.0) {
            Ok(body) => {
                let kind = HeaderValue::from_static(codec::CONTENT_TYPE);
                ([(CONTENT_TYPE, kind)], body).into_response()
            }
            Err(e) => {
                cooee_core::note!("cooee: encoding a response: {e}");
                ApiError::internal().into_response()
            }
        }
    }
}

pub(crate) fn now() -> u64 {
    crate::now()
}

/// A plain-text answer with `status` (cooee's own words).
pub(crate) fn plain(status: u16, text: &str) -> Result<Response> {
    Ok(ApiError::said(StatusCode::from_u16(status)?, text).into_response())
}

pub(crate) fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

/// What pairing reads of `headers`.
pub(crate) fn facts(headers: &HeaderMap) -> Headers<'_> {
    Headers {
        host: header(headers, "host"),
        origin: header(headers, "origin"),
        forwarded: header(headers, "x-forwarded-for"),
        device: header(headers, "cooee-device"),
        agent: header(headers, "user-agent"),
        cookie: header(headers, "cookie"),
    }
}

/// The `If-None-Match` tags, unquoted and without `W/`.
pub(crate) fn if_none_match(headers: &HeaderMap) -> Vec<&str> {
    header(headers, "if-none-match").map_or_else(Vec::new, |m| {
        m.split(',')
            .map(|t| {
                let t = t.trim();
                t.strip_prefix("W/").unwrap_or(t).trim_matches('"')
            })
            .filter(|t| !t.is_empty())
            .collect()
    })
}

/// The paired device a request came from.
#[derive(Clone)]
pub(crate) struct Paired(pub(crate) Device);

impl<S: Send + Sync> FromRequestParts<S> for Paired {
    type Rejection = ApiError;

    fn from_request_parts(parts: &mut Parts, _: &S) -> impl Future<Output = Result<Self>> + Send {
        let found = parts.extensions.get::<Self>().cloned();
        let missing = || ApiError::said(StatusCode::UNAUTHORIZED, "pair this device first");
        ready(found.ok_or_else(missing))
    }
}

impl<S: Send + Sync> OptionalFromRequestParts<S> for Paired {
    type Rejection = Infallible;

    fn from_request_parts(
        parts: &mut Parts,
        _: &S,
    ) -> impl Future<Output = Result<Option<Self>, Infallible>> + Send {
        ready(Ok(parts.extensions.get::<Self>().cloned()))
    }
}

/// Runs `f` on the hub off the async runtime.
pub(crate) async fn blocking<T: Send + 'static>(
    hub: &Arc<Hub>,
    f: impl FnOnce(&Hub) -> Result<T, HubError> + Send + 'static,
) -> Result<T, HubError> {
    let hub = Arc::clone(hub);
    tokio::task::spawn_blocking(move || f(&hub))
        .await
        .map_err(|e| HubError::Refused(e.to_string()))?
}

/// Runs `f` off the async runtime.
pub(crate) async fn off<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, HubError> + Send + 'static,
) -> Result<T, HubError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| HubError::Refused(e.to_string()))?
}

/// A hub call's answer: its value as a typed body, or its error.
pub(crate) struct Answer<T>(pub(crate) Result<T, HubError>);

impl<T: Serialize> IntoResponse for Answer<T> {
    fn into_response(self) -> Response {
        match self.0 {
            Ok(value) => Json(value).into_response(),
            Err(e) => ApiError::from(e).into_response(),
        }
    }
}

/// The bearer token of `headers`, or empty.
pub(crate) fn bearer(headers: &HeaderMap) -> String {
    let token = header(headers, "authorization").and_then(|a| a.strip_prefix("Bearer "));
    token.unwrap_or_default().to_owned()
}

/// The inline media type (image or voice-note audio) of file `name`, if it is one.
pub(crate) fn inline_media(name: &std::path::Path) -> Option<&'static str> {
    let ext = name
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    match ext.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "heic" => Some("image/heic"),
        "avif" => Some("image/avif"),
        "m4a" => Some("audio/mp4"),
        "aac" => Some("audio/aac"),
        "wav" => Some("audio/wav"),
        "caf" => Some("audio/x-caf"),
        _ => None,
    }
}

/// `r` with the larger body limit a thread's uploads need.
pub(crate) fn threads(r: axum::Router<AppState>) -> axum::Router<AppState> {
    r.layer(axum::extract::DefaultBodyLimit::max(64 << 20))
}
