use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use cooee_proto::api::codec;
use cooee_proto::pairing::COOKIE;
use reqwest::header::{CONTENT_TYPE, COOKIE as COOKIE_HEADER, HeaderMap, SET_COOKIE};
use serde::{Serialize, de::DeserializeOwned};

use crate::FfiError;
use crate::models::Server;

const API: &str = "/api/v1";

const TIMEOUT: Duration = Duration::from_secs(60);

pub(crate) const MIN_RETRY: Duration = Duration::from_millis(100);

pub(crate) const MAX_BODY: usize = 32 << 20;

const TYPED_REFUSALS: [u16; 3] = [403, 410, 429];

#[derive(Clone)]
pub(crate) struct Conn {
    http: reqwest::Client,
    url: String,
    device: String,
    token: Arc<Mutex<Option<String>>>,
    pub(crate) retry: Duration,
    timeout: Duration,
    max_body: usize,
}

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

    pub(crate) fn origin(&self) -> String {
        let parsed = reqwest::Url::parse(&self.url);
        parsed.map_or_else(|_| self.url.clone(), |u| u.origin().ascii_serialization())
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

    pub(crate) fn keep(&self, token: Option<&String>) {
        if let Some(token) = token {
            self.set_token(Some(token.clone()));
        }
    }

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

    pub(crate) fn ok(self) -> Result<Self, FfiError> {
        if !success(self.status) {
            return Err(Self::refusal(self.status, &self.headers, &self.body));
        }
        Ok(self)
    }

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

    pub(crate) fn token(&self) -> Option<String> {
        cookie(&self.headers, COOKIE)
    }

    pub(crate) fn paired_token(&self) -> Result<String, FfiError> {
        self.token().ok_or_else(|| FfiError::Unpaired {
            why: "The server paired this device but set no cooee cookie.".into(),
        })
    }
}

pub(crate) fn success(status: u16) -> bool {
    (200..300).contains(&status)
}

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
