//! Observability primitives: crash JSONL records, RFC 3339 timestamps, and signed alert webhooks.

mod alert;
mod time;

use serde::{Deserialize, Serialize};

pub use alert::{
    ALERT_WEBHOOK_SECRET, AlertBatch, AlertError, AlertEvent, AlertKind, AlertPayload, AlertStatus,
    GenericAlert, sign, verify,
};
pub use time::{parse_rfc3339_ms, rfc3339};

/// Cooee's service identifier in status heartbeats and crash logs.
pub const SERVICE: &str = "cooee";

/// Default crash JSONL filename under `~/.local/state/cooee/`.
pub const CRASHES_FILE: &str = "crashes.jsonl";

/// Maximum UTF-8 byte length of a single JSONL record line (including trailing `\n`).
pub const MAX_RECORD_BYTES: usize = 8192;

const MAX_MESSAGE_CHARS: usize = 500;
const MAX_FINGERPRINT_CHARS: usize = 128;
const MAX_DETAIL_CHARS: usize = 4000;

/// Fault severity recorded in `crashes.jsonl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CrashKind {
    Panic,
    Crash,
    Error,
}

impl CrashKind {
    /// Lowercase wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Panic => "panic",
            Self::Crash => "crash",
            Self::Error => "error",
        }
    }
}

/// One JSONL crash/panic/error record written to `crashes.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrashRecord {
    pub kind: CrashKind,
    #[serde(default)]
    pub service: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    pub at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
}

impl CrashRecord {
    /// Builds a `CrashRecord`, truncating fields to bounded sizes.
    #[must_use]
    pub fn new(
        kind: CrashKind,
        at_ms: u64,
        version: &str,
        fingerprint: Option<&str>,
        message: &str,
        detail: Option<&str>,
        pid: u32,
    ) -> Self {
        let first_line = message.lines().next().unwrap_or_default().trim();
        let msg = if first_line.is_empty() {
            kind.as_str().to_owned()
        } else {
            cut(first_line, MAX_MESSAGE_CHARS)
        };
        let fp = fingerprint
            .map(str::trim)
            .filter(|f| !f.is_empty())
            .map(|f| cut(f, MAX_FINGERPRINT_CHARS));
        let title = match &fp {
            Some(f) => cut(
                &format!("{} at {f}: {msg}", kind.as_str()),
                MAX_MESSAGE_CHARS,
            ),
            None => cut(&format!("{}: {msg}", kind.as_str()), MAX_MESSAGE_CHARS),
        };
        let detail = detail
            .map(str::trim_end)
            .filter(|d| !d.is_empty())
            .map(|d| cut(d, MAX_DETAIL_CHARS));
        Self {
            kind,
            service: SERVICE.to_owned(),
            instance: None,
            at: rfc3339(at_ms),
            version: (!version.is_empty()).then(|| version.to_owned()),
            fingerprint: fp,
            title,
            message: msg,
            detail,
            pid: Some(pid),
        }
    }

    /// Attributes this record to a named instance (`None` for the default `cooee` instance).
    #[must_use]
    pub fn with_instance(mut self, instance: Option<&str>) -> Self {
        self.instance = instance.and_then(normalize_instance).map(str::to_owned);
        self
    }

    /// Whether this record belongs to `instance` (records without an explicit `instance` field
    /// belong to the default instance or a per-instance crash log).
    #[must_use]
    pub fn matches_instance(&self, instance: &str) -> bool {
        let want = normalize_instance(instance);
        self.instance
            .as_deref()
            .is_none_or(|have| normalize_instance(have) == want)
    }

    /// Serializes as one UTF-8 JSON line ending in `\n`, guaranteed <= [`MAX_RECORD_BYTES`].
    #[must_use]
    pub fn to_json_line(&self) -> String {
        let mut line = serde_json::to_string(self).unwrap_or_default();
        if line.len() >= MAX_RECORD_BYTES {
            let mut trimmed = self.clone();
            trimmed.detail = None;
            line = serde_json::to_string(&trimmed).unwrap_or_default();
        }
        line.push('\n');
        line
    }

    /// Parses one JSONL line if it is a valid `CrashRecord`.
    #[must_use]
    pub fn parse_line(line: &str) -> Option<Self> {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if !trimmed.starts_with('{') {
            return None;
        }
        serde_json::from_str(trimmed).ok()
    }

    /// Timestamp of this record in Unix milliseconds.
    #[must_use]
    pub fn at_ms(&self) -> Option<u64> {
        parse_rfc3339_ms(&self.at)
    }
}

fn normalize_instance(instance: &str) -> Option<&str> {
    let trimmed = instance.trim();
    (!trimmed.is_empty() && trimmed != SERVICE).then_some(trimmed)
}

fn cut(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_record_round_trips_as_generic_jsonl() {
        let rec = CrashRecord::new(
            CrashKind::Panic,
            1_797_239_523_000,
            "0.1.0",
            Some("src/hub.rs:42"),
            "index out of bounds\nsecond line",
            Some("0: cooee::hub::run\n1: std::sys"),
            1234,
        );
        let line = rec.to_json_line();
        assert!(line.ends_with('\n'));
        assert!(line.len() <= MAX_RECORD_BYTES);

        let parsed = CrashRecord::parse_line(&line).unwrap();
        assert_eq!(parsed, rec);
        assert_eq!(parsed.at, "2026-12-14T09:12:03Z");
        assert_eq!(parsed.at_ms(), Some(1_797_239_523_000));
        assert_eq!(parsed.message, "index out of bounds");
        assert_eq!(parsed.title, "panic at src/hub.rs:42: index out of bounds");
        assert_eq!(parsed.fingerprint.as_deref(), Some("src/hub.rs:42"));
    }

    #[test]
    fn oversized_detail_is_dropped_to_stay_under_8_kib() {
        let huge = "\n".repeat(4000);
        let rec = CrashRecord::new(
            CrashKind::Crash,
            1_797_239_523_000,
            "0.1.0",
            Some("serve:bind"),
            "bind failed",
            Some(&format!("x{huge}y")),
            42,
        );
        let line = rec.to_json_line();
        assert!(line.len() <= MAX_RECORD_BYTES, "len={}", line.len());
        let parsed = CrashRecord::parse_line(&line).unwrap();
        assert_eq!(parsed.detail, None);
        assert_eq!(parsed.message, "bind failed");
    }

    #[test]
    fn crash_record_attributes_named_instances_and_omits_default() {
        let base = CrashRecord::new(
            CrashKind::Crash,
            1_797_239_523_000,
            "0.1.0",
            Some("serve"),
            "boom",
            None,
            7,
        );
        let default_rec = base.clone().with_instance(Some("cooee"));
        assert_eq!(default_rec.instance, None);
        assert!(!default_rec.to_json_line().contains("\"instance\""));
        assert!(default_rec.matches_instance("cooee"));

        let named = base.clone().with_instance(Some("work"));
        assert_eq!(named.instance.as_deref(), Some("work"));
        assert!(named.to_json_line().contains("\"instance\":\"work\""));
        assert!(named.matches_instance("work"));
        assert!(!named.matches_instance("cooee"));
        assert!(!named.matches_instance("other"));

        let long_a = format!("{}a", "x".repeat(128));
        let long_b = format!("{}b", "x".repeat(128));
        let long_rec = base.with_instance(Some(&long_a));
        assert_eq!(long_rec.instance.as_deref(), Some(long_a.as_str()));
        let parsed = CrashRecord::parse_line(&long_rec.to_json_line()).unwrap();
        assert!(parsed.matches_instance(&long_a));
        assert!(!parsed.matches_instance(&long_b));
        assert!(!parsed.matches_instance(&"x".repeat(128)));
        assert!(!parsed.matches_instance("cooee"));
    }
}
