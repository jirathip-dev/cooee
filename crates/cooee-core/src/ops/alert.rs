//! Signed inbound alert webhook payloads (`POST /hooks/alerts`) with HMAC-SHA256 verification.

mod format;
mod sign;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(test)]
use format::{MAX_ALERT_BODY_BYTES, MAX_ALERT_TAG_BYTES, MAX_ALERT_TITLE_BYTES};
pub use sign::{sign, verify};

/// Secret / environment variable name used by `POST /hooks/alerts`.
pub const ALERT_WEBHOOK_SECRET: &str = "ALERT_WEBHOOK_SECRET";

/// Why an inbound alert webhook request was rejected.
#[derive(Debug, thiserror::Error)]
pub enum AlertError {
    /// Missing or invalid `X-Signature-256: sha256=<hex>` header.
    #[error("the signature doesn't check out")]
    BadSignature,
    /// Malformed JSON or unsupported alert payload.
    #[error("invalid alert payload: {0}")]
    InvalidBody(String),
}

impl AlertError {
    /// HTTP status code for this rejection.
    #[must_use]
    pub const fn status(&self) -> u16 {
        match self {
            Self::BadSignature => 401,
            Self::InvalidBody(_) => 400,
        }
    }
}

/// Alert status reported in a structured event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlertStatus {
    Up,
    Down,
    Ok,
    Firing,
    Resolved,
    Warning,
    Critical,
}

impl AlertStatus {
    /// Lowercase wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::Ok => "ok",
            Self::Firing => "firing",
            Self::Resolved => "resolved",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }
}

/// Structured alert event kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlertKind {
    Signal,
    Check,
    Host,
    Reminder,
    Job,
    Alert,
    Alive,
}

impl AlertKind {
    /// Lowercase wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Signal => "signal",
            Self::Check => "check",
            Self::Host => "host",
            Self::Reminder => "reminder",
            Self::Job => "job",
            Self::Alert => "alert",
            Self::Alive => "alive",
        }
    }
}

/// One structured monitoring event (standalone or inside a `batch`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertEvent {
    pub kind: AlertKind,
    pub host: String,
    #[serde(default)]
    pub check: Option<String>,
    pub status: AlertStatus,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub at: String,
}

/// A grouped batch of alert events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertBatch {
    pub summary: String,
    pub changes: Vec<AlertEvent>,
    #[serde(default)]
    pub at: String,
}

/// A generic JSON alert payload from any monitoring tool (Alertmanager, Grafana, Uptime Kuma, or custom scripts).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenericAlert {
    pub title: String,
    pub body: String,
    pub source: Option<String>,
}

/// A verified inbound alert webhook payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlertPayload {
    /// Dead-man's switch heartbeat (`kind: "alive"`).
    Alive(AlertEvent),
    /// A single structured event (`signal`, `check`, `host`, `reminder`, `job`, or `alert`).
    Event(AlertEvent),
    /// A grouped batch (`kind: "batch"`).
    Batch(AlertBatch),
    /// A generic alert JSON payload without a `kind` discriminator.
    Generic(GenericAlert),
}

impl AlertPayload {
    /// Verifies `X-Signature-256` (`sha256=<hex>`) in constant time before decoding `body`.
    pub fn signed(signature: &str, body: &[u8], secret: &[u8]) -> Result<Self, AlertError> {
        verify(signature, body, secret)?;
        Self::parse(body)
    }

    /// Parses an already-authenticated alert JSON body.
    pub fn parse(body: &[u8]) -> Result<Self, AlertError> {
        let value: Value = serde_json::from_slice(body)
            .map_err(|e| AlertError::InvalidBody(format!("not JSON: {e}")))?;
        let Value::Object(obj) = value else {
            return Err(AlertError::InvalidBody("expected a JSON object".to_owned()));
        };
        if let Some(kind_val) = obj.get("kind") {
            let Some(kind) = kind_val.as_str().map(str::to_owned) else {
                return Err(AlertError::InvalidBody("kind must be a string".to_owned()));
            };
            return parse_kind(&kind, Value::Object(obj));
        }
        parse_generic(&obj).map(Self::Generic)
    }

    /// Whether this payload is a dead-man's switch `alive` ping.
    #[must_use]
    pub const fn is_alive(&self) -> bool {
        matches!(self, Self::Alive(_))
    }

    /// Structured events contained in this payload (empty for `Generic`).
    #[must_use]
    pub fn events(&self) -> &[AlertEvent] {
        match self {
            Self::Alive(e) | Self::Event(e) => std::slice::from_ref(e),
            Self::Batch(b) => &b.changes,
            Self::Generic(_) => &[],
        }
    }

    /// Human-readable alert title and body for delivery, bounded for APNs payload limits.
    #[must_use]
    pub fn alert_title_and_body(&self) -> (String, String) {
        format::payload_title_and_body(self)
    }

    /// Replacement tag for passive alert notifications, bounded to Apple's 64-byte `apns-collapse-id` limit.
    #[must_use]
    pub fn alert_tag(&self) -> String {
        format::payload_tag(self)
    }
}

fn parse_kind(kind: &str, value: Value) -> Result<AlertPayload, AlertError> {
    match kind {
        "alive" => serde_json::from_value(value)
            .map(AlertPayload::Alive)
            .map_err(|e| AlertError::InvalidBody(e.to_string())),
        "batch" => serde_json::from_value(value)
            .map(AlertPayload::Batch)
            .map_err(|e| AlertError::InvalidBody(e.to_string())),
        "signal" | "check" | "host" | "reminder" | "job" | "alert" => serde_json::from_value(value)
            .map(AlertPayload::Event)
            .map_err(|e| AlertError::InvalidBody(e.to_string())),
        other => Err(AlertError::InvalidBody(format!(
            "unsupported kind {other:?}"
        ))),
    }
}

fn str_field<'a>(obj: &'a serde_json::Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|k| {
        obj.get(*k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    })
}

fn nested_str<'a>(
    obj: &'a serde_json::Map<String, Value>,
    parent: &str,
    key: &str,
) -> Option<&'a str> {
    obj.get(parent)
        .and_then(Value::as_object)
        .and_then(|m| m.get(key))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn parse_generic(obj: &serde_json::Map<String, Value>) -> Result<GenericAlert, AlertError> {
    let source = str_field(obj, &["source", "service", "host", "receiver"])
        .or_else(|| nested_str(obj, "monitor", "name"))
        .map(str::to_owned);
    let status = str_field(obj, &["status", "state", "severity"]);
    let raw_title = str_field(obj, &["title", "summary", "alertname"])
        .or_else(|| nested_str(obj, "commonLabels", "alertname"))
        .or_else(|| nested_str(obj, "commonAnnotations", "summary"));
    let raw_body = str_field(obj, &["message", "msg", "description", "text"])
        .or_else(|| nested_str(obj, "commonAnnotations", "description"))
        .or_else(|| nested_str(obj, "commonAnnotations", "summary"));
    let count = obj.get("alerts").and_then(Value::as_array).map(Vec::len);

    if raw_title.is_none() && raw_body.is_none() && status.is_none() && count.is_none() {
        return Err(AlertError::InvalidBody(
            "missing alert fields (expected kind, title, message, status, or alerts)".to_owned(),
        ));
    }

    let title = match (raw_title, status, &source, count) {
        (Some(t), Some(st), _, _) => format!("Alert ({st}): {t}"),
        (Some(t), None, _, _) => format!("Alert: {t}"),
        (None, Some(st), Some(src), _) => format!("Alert ({st}): {src}"),
        (None, Some(st), None, Some(n)) => format!("Alert ({st}): {n} alerts"),
        (None, Some(st), None, None) => format!("Alert ({st})"),
        (None, None, Some(src), _) => format!("Alert: {src}"),
        (None, None, None, Some(n)) => format!("Alert: {n} alerts"),
        (None, None, None, None) => "Alert".to_owned(),
    };
    let body = raw_body
        .or(raw_title)
        .map_or_else(|| title.clone(), str::to_owned);
    Ok(GenericAlert {
        title,
        body,
        source,
    })
}
