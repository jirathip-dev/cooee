//! `UniFFI` loopback Kokoro streaming TTS client in Rust (`reqwest` + Int16 PCM -> f32 decoding).
//!
//! Keeps all HTTP networking in Rust per Ardia rule 1; Swift only schedules the decoded PCM chunks.

use std::sync::Arc;
use std::time::Duration;

use reqwest::header::CONTENT_TYPE;
use serde::Serialize;

use crate::{FfiError, runtime};

const KOKORO_SAMPLE_RATE: u32 = 24_000;
/// 100 ms of 24 kHz mono Int16 PCM (2,400 samples * 2 bytes).
const CHUNK_BYTES: usize = 4_800;

/// Receives decoded mono float32 PCM chunks from [`KokoroClient::synthesize`].
#[uniffi::export(with_foreign)]
pub trait PcmChunkListener: Send + Sync {
    fn on_chunk(&self, samples: Vec<f32>, sample_rate: u32);
}

#[derive(Serialize)]
struct KokoroRequest<'a> {
    input: &'a str,
    voice: &'a str,
    language: &'a str,
    response_format: &'static str,
}

/// Loopback-only HTTP Kokoro TTS client owned by Rust.
#[derive(uniffi::Object)]
pub struct KokoroClient {
    endpoint: String,
    http: reqwest::Client,
}

/// Builds a [`KokoroClient`] from `COOEE_KOKORO_URL` when set to a loopback URL.
#[uniffi::export]
#[must_use]
pub fn kokoro_client_from_env() -> Option<Arc<KokoroClient>> {
    let raw = std::env::var("COOEE_KOKORO_URL").ok()?;
    KokoroClient::new(raw).ok()
}

#[uniffi::export]
impl KokoroClient {
    /// Creates a loopback-only Kokoro HTTP client for `endpoint` (`127.0.0.1`, `localhost`, or `[::1]`).
    #[uniffi::constructor]
    pub fn new(endpoint: String) -> Result<Arc<Self>, FfiError> {
        let parsed = reqwest::Url::parse(&endpoint).map_err(|_| FfiError::BadUrl {
            url: endpoint.clone(),
        })?;
        let is_http = matches!(parsed.scheme(), "http" | "https");
        let is_loopback = matches!(parsed.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
        if !is_http || !is_loopback {
            return Err(FfiError::BadUrl { url: endpoint });
        }
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .read_timeout(Duration::from_secs(30))
            .build()?;
        Ok(Arc::new(Self { endpoint, http }))
    }

    #[must_use]
    pub fn endpoint(&self) -> String {
        self.endpoint.clone()
    }

    /// Streams Int16 PCM from the loopback Kokoro endpoint, decoding to mono `f32` chunks on `listener`.
    pub async fn synthesize(
        &self,
        text: String,
        voice: String,
        language: String,
        listener: Arc<dyn PcmChunkListener>,
    ) -> Result<(), FfiError> {
        let http = self.http.clone();
        let endpoint = self.endpoint.clone();
        runtime::run(async move {
            stream_pcm(&http, &endpoint, &text, &voice, &language, &*listener).await
        })
        .await
    }
}

async fn stream_pcm(
    http: &reqwest::Client,
    endpoint: &str,
    text: &str,
    voice: &str,
    language: &str,
    listener: &dyn PcmChunkListener,
) -> Result<(), FfiError> {
    let payload = KokoroRequest {
        input: text,
        voice,
        language,
        response_format: "pcm",
    };
    let body = serde_json::to_vec(&payload).map_err(|e| FfiError::Local { why: e.to_string() })?;
    let mut resp = http
        .post(endpoint)
        .header(CONTENT_TYPE, "application/json")
        .body(body)
        .send()
        .await?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(FfiError::Http {
            status,
            text: format!("Kokoro TTS returned {status}"),
        });
    }

    let mut pending: Vec<u8> = Vec::with_capacity(CHUNK_BYTES);
    while let Some(chunk) = resp.chunk().await? {
        pending.extend_from_slice(&chunk);
        while pending.len() >= CHUNK_BYTES {
            let tail = pending.split_off(CHUNK_BYTES);
            let samples = decode_int16_pcm(&pending);
            pending = tail;
            if !samples.is_empty() {
                runtime::blocking(|| listener.on_chunk(samples, KOKORO_SAMPLE_RATE));
            }
        }
    }
    if pending.len() >= 2 {
        let samples = decode_int16_pcm(&pending);
        if !samples.is_empty() {
            runtime::blocking(|| listener.on_chunk(samples, KOKORO_SAMPLE_RATE));
        }
    }
    Ok(())
}

fn decode_int16_pcm(bytes: &[u8]) -> Vec<f32> {
    let scale = 1.0_f32 / f32::from(i16::MAX);
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[lo, hi]| f32::from(i16::from_le_bytes([lo, hi])) * scale)
        .collect()
}
