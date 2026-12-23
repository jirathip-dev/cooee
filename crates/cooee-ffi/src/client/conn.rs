//! The connection a client and its streams share: the API's base, this device's kind, the token, the retry wait.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use cooee_proto::api::codec;
use cooee_proto::pairing::COOKIE;
use reqwest::header::{CONTENT_TYPE, COOKIE as COOKIE_HEADER, HeaderMap, SET_COOKIE};
use serde::{Serialize, de::DeserializeOwned};

use crate::FfiError;
use crate::models::Server;

/// Where the typed API lives under a server's URL.
const API: &str = "/api/v1";

/// How long a plain request may take, and how long any read may stall (a stream's keep-alive comes every 15s):
/// the legacy `URLSession`'s 60s request timeout.
const TIMEOUT: Duration = Duration::from_secs(60);

/// The shortest wait between a stream's reconnects, so `retry_ms = 0` doesn't spin.
pub(crate) const MIN_RETRY: Duration = Duration::from_millis(100);

/// The most of a plain answer's body read (health, status, pairing are a few hundred bytes): a wrong or hostile
/// server can't stream an extension out of memory before the timeout.
pub(crate) const MAX_BODY: usize = 1 << 20;

/// The unmarked refusals pairing answers with a typed body (wrong code, expired or gone, rate-limited).
const TYPED_REFUSALS: [u16; 3] = [403, 410, 429];

#[derive(Clone)]
pub(crate) struct Conn {
    http: reqwest::Client,
    url: String,
    device: String,
    token: Arc<Mutex<Option<String>>>,
    pub(crate) retry: Duration,
    /// A plain request's whole budget (streams have only the read timeout).
    timeout: Duration,
    /// The most of a plain answer's body read before it's refused.
    max_body: usize,
}

/// An answer: its status, headers and body.
pub(crate) struct Reply {
    pub(crate) status: u16,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Conn {
    pub(crate) fn new(server: &Server, device: String, retry_ms: u64) -> Result<Self, FfiError> {
        let bad = || FfiError::BadUrl {
            url: server.url.clone(),
        };
        let parsed = reqwest::Url::parse(&server.url).map_err(|_| bad())?;
        // Paths go after the URL as text, so a query, fragment or userinfo would break (or leak into) every request.
        let extra = parsed.query().is_some()
            || parsed.fragment().is_some()
            || !parsed.username().is_empty()
            || parsed.password().is_some();
        if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() || extra {
            return Err(bad());
        }
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(TIMEOUT)
            .build()?;
        Ok(Self {
            http,
            url: server.url.trim_end_matches('/').to_owned(),
            device,
            token: Arc::new(Mutex::new(server.token.clone())),
            retry: Duration::from_millis(retry_ms).max(MIN_RETRY),
            timeout: TIMEOUT,
            max_body: MAX_BODY,
        })
    }

    pub(crate) fn server(&self) -> Server {
        Server {
            url: self.url.clone(),
            token: self.token(),
        }
    }

    pub(crate) fn token(&self) -> Option<String> {
        self.token
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn set_token(&self, token: Option<String>) {
        *self.token.lock().unwrap_or_else(PoisonError::into_inner) = token;
    }

    /// Holds `token`, if a pairing answered with one; keeps the one held otherwise.
    pub(crate) fn keep(&self, token: Option<&String>) {
        if let Some(token) = token {
            self.set_token(Some(token.clone()));
        }
    }

    /// A request for `path` below the API, as this device, with the cookie once paired.
    pub(crate) fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let mut r = self
            .http
            .request(method, format!("{}{API}{path}", self.url))
            .header("cooee-device", &self.device);
        if let Some(token) = self.token() {
            r = r.header(COOKIE_HEADER, format!("{COOKIE}={token}"));
        }
        r
    }

    pub(crate) async fn get(&self, path: &str) -> Result<Reply, FfiError> {
        let r = self.request(reqwest::Method::GET, path);
        Reply::read(r.timeout(self.timeout).send().await?, self.max_body).await
    }

    pub(crate) async fn get_bytes(&self, path: &str, max: usize) -> Result<Vec<u8>, FfiError> {
        let r = self.request(reqwest::Method::GET, path);
        let reply = Reply::read(r.timeout(self.timeout).send().await?, max).await?;
        Ok(reply.ok()?.body)
    }

    pub(crate) async fn post<T: Serialize + ?Sized>(
        &self,
        path: &str,
        body: &T,
    ) -> Result<Reply, FfiError> {
        let r = self
            .request(reqwest::Method::POST, path)
            .header(CONTENT_TYPE, codec::CONTENT_TYPE)
            .body(codec::encode(body)?)
            .timeout(self.timeout);
        Reply::read(r.send().await?, self.max_body).await
    }

    pub(crate) async fn put<T: Serialize + ?Sized>(
        &self,
        path: &str,
        body: &T,
    ) -> Result<Reply, FfiError> {
        let r = self
            .request(reqwest::Method::PUT, path)
            .header(CONTENT_TYPE, codec::CONTENT_TYPE)
            .body(codec::encode(body)?)
            .timeout(self.timeout);
        Reply::read(r.send().await?, self.max_body).await
    }

    pub(crate) async fn delete(&self, path: &str) -> Result<Reply, FfiError> {
        let r = self.request(reqwest::Method::DELETE, path);
        Reply::read(r.timeout(self.timeout).send().await?, self.max_body).await
    }

    pub(crate) async fn delete_body<T: Serialize + ?Sized>(
        &self,
        path: &str,
        body: &T,
    ) -> Result<Reply, FfiError> {
        let r = self
            .request(reqwest::Method::DELETE, path)
            .header(CONTENT_TYPE, codec::CONTENT_TYPE)
            .body(codec::encode(body)?)
            .timeout(self.timeout);
        Reply::read(r.send().await?, self.max_body).await
    }
}

impl Reply {
    /// The answer, its body read in chunks and refused once past `max` bytes (or a `Content-Length` past it): a
    /// `2xx` that big is an answer that didn't decode, any other status still its refusal (without its words).
    async fn read(mut r: reqwest::Response, max: usize) -> Result<Self, FfiError> {
        let (status, headers) = (r.status().as_u16(), r.headers().clone());
        let too_big = || {
            if !success(status) {
                return Self::refusal(status, &HeaderMap::new(), &[]);
            }
            FfiError::Decode {
                why: format!("The server's answer was over {max} bytes."),
            }
        };
        if r.content_length()
            .is_some_and(|n| usize::try_from(n).map_or(true, |n| n > max))
        {
            return Err(too_big());
        }
        let mut body = Vec::new();
        while let Some(chunk) = r.chunk().await? {
            if body.len() + chunk.len() > max {
                return Err(too_big());
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Self {
            status,
            headers,
            body,
        })
    }

    /// The refusal a non-`2xx` is (redirects aren't followed, so a `3xx` is one too), with the server's own words
    /// when it marked them.
    pub(crate) fn refusal(status: u16, headers: &HeaderMap, body: &[u8]) -> FfiError {
        let own = headers.get("cooee-error").is_some_and(|v| v == "1");
        FfiError::Http {
            status,
            text: if own {
                String::from_utf8_lossy(body).into_owned()
            } else {
                String::new()
            },
        }
    }

    /// Itself when it succeeded (`2xx`), else its refusal.
    pub(crate) fn ok(self) -> Result<Self, FfiError> {
        if !success(self.status) {
            return Err(Self::refusal(self.status, &self.headers, &self.body));
        }
        Ok(self)
    }

    /// Itself when it carries a typed answer (a `2xx`, or pairing's unmarked `403`/`410`/`429`); a marked
    /// refusal or any other status (a `3xx`, a `404` from a host that isn't cooee, a `5xx`) is an error.
    pub(crate) fn typed(self) -> Result<Self, FfiError> {
        let own = self.headers.get("cooee-error").is_some_and(|v| v == "1");
        if own || !(success(self.status) || TYPED_REFUSALS.contains(&self.status)) {
            return Err(Self::refusal(self.status, &self.headers, &self.body));
        }
        Ok(self)
    }

    pub(crate) fn decode<T: DeserializeOwned>(&self) -> Result<T, FfiError> {
        Ok(codec::decode(&self.body)?)
    }

    /// The `cooee` cookie it set, if any (not `cooee_claim`).
    pub(crate) fn token(&self) -> Option<String> {
        cookie(&self.headers, COOKIE)
    }

    /// The token a pairing that said `Paired` set: without one the device couldn't make a single request, and the
    /// spent code can't be retried.
    pub(crate) fn paired_token(&self) -> Result<String, FfiError> {
        self.token().ok_or_else(|| FfiError::Unpaired {
            why: "The server paired this device but set no cooee cookie.".into(),
        })
    }
}

/// Whether `status` is a success (`2xx`).
pub(crate) fn success(status: u16) -> bool {
    (200..300).contains(&status)
}

/// Cookie `name`'s non-empty value in `headers`' `Set-Cookie`s.
fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|c| c.split(';').next()?.trim().split_once('='))
        .find(|(n, v)| *n == name && !v.is_empty())
        .map(|(_, v)| v.to_owned())
}

#[cfg(test)]
mod tests;
