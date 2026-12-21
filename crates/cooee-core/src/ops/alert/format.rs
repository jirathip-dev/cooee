//! Formatting and APNs size-bounding helpers for inbound alert notifications.

use super::{AlertBatch, AlertEvent, AlertPayload, GenericAlert};

/// Maximum UTF-8 byte length for APNs `apns-collapse-id` tags (Apple's hard limit is 64 bytes).
pub(super) const MAX_ALERT_TAG_BYTES: usize = 64;

/// Maximum JSON-encoded byte budget for an alert notification title.
pub(super) const MAX_ALERT_TITLE_BYTES: usize = 256;

/// Maximum JSON-encoded byte budget for an alert notification body (keeps APNs payload well under 4 KiB).
pub(super) const MAX_ALERT_BODY_BYTES: usize = 1024;

const HASH_SUFFIX_LEN: usize = 8;
const ELLIPSIS: char = '…';

pub(super) fn payload_title_and_body(payload: &AlertPayload) -> (String, String) {
    let (title, body) = match payload {
        AlertPayload::Alive(e) | AlertPayload::Event(e) => event_alert(e),
        AlertPayload::Batch(b) => batch_alert(b),
        AlertPayload::Generic(g) => generic_alert(g),
    };
    (
        bound_text(&title, MAX_ALERT_TITLE_BYTES),
        bound_text(&body, MAX_ALERT_BODY_BYTES),
    )
}

pub(super) fn payload_tag(payload: &AlertPayload) -> String {
    let raw = match payload {
        AlertPayload::Alive(e) | AlertPayload::Event(e) => event_tag(e),
        AlertPayload::Batch(b) => match b.changes.as_slice() {
            [only] => event_tag(only),
            _ => "alert-batch".to_owned(),
        },
        AlertPayload::Generic(g) => match &g.source {
            Some(src) if !src.is_empty() => format!("alert-{src}"),
            _ => "alert".to_owned(),
        },
    };
    bound_tag(&raw)
}

/// Bounds `raw` to `<= MAX_ALERT_TAG_BYTES` UTF-8 bytes and strips HTTP header control chars.
/// Long tags keep a UTF-8 prefix plus `-<8-hex-sha256>` so distinct long sources stay distinct.
pub(super) fn bound_tag(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| if c.is_control() { '-' } else { c })
        .collect();
    if clean.len() <= MAX_ALERT_TAG_BYTES {
        return clean;
    }
    let hash = crate::sha256(raw.as_bytes());
    let suffix = hash.get(..HASH_SUFFIX_LEN).unwrap_or(&hash);
    let prefix_budget = MAX_ALERT_TAG_BYTES - 1 - suffix.len();
    let prefix = truncate_utf8(&clean, prefix_budget);
    format!("{prefix}-{suffix}")
}

/// Bounds `raw` so both its UTF-8 length and its JSON-escaped length stay `<= max_bytes`.
pub(super) fn bound_text(raw: &str, max_bytes: usize) -> String {
    let mut used = 0usize;
    let mut fits = true;
    for c in raw.chars() {
        used += json_char_bytes(c);
        if used > max_bytes {
            fits = false;
            break;
        }
    }
    if fits {
        return raw.to_owned();
    }
    let ellipsis_bytes = ELLIPSIS.len_utf8();
    let budget = max_bytes.saturating_sub(ellipsis_bytes);
    let mut out = String::with_capacity(budget + ellipsis_bytes);
    let mut out_used = 0usize;
    for c in raw.chars() {
        let step = json_char_bytes(c);
        if out_used + step > budget {
            break;
        }
        out.push(c);
        out_used += step;
    }
    if max_bytes >= ellipsis_bytes {
        out.push(ELLIPSIS);
    }
    out
}

fn json_char_bytes(c: char) -> usize {
    match c {
        '"' | '\\' | '\x08' | '\x0c' | '\n' | '\r' | '\t' => 2,
        c if u32::from(c) < 0x20 => 6,
        c => c.len_utf8(),
    }
}

fn truncate_utf8(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = 0;
    for (idx, ch) in s.char_indices() {
        let next = idx + ch.len_utf8();
        if next > max_bytes {
            break;
        }
        end = next;
    }
    &s[..end]
}

fn event_target(e: &AlertEvent) -> String {
    match &e.check {
        Some(check) if !check.is_empty() => format!("{}/{check}", e.host),
        _ => e.host.clone(),
    }
}

fn event_tag(e: &AlertEvent) -> String {
    match &e.check {
        Some(check) if !check.is_empty() => format!("alert-{}-{check}", e.host),
        _ => format!("alert-{}", e.host),
    }
}

fn event_line(e: &AlertEvent) -> String {
    let target = event_target(e);
    if e.message.is_empty() {
        format!("[{}] {target} {}", e.kind.as_str(), e.status.as_str())
    } else {
        format!(
            "[{}] {target} {}: {}",
            e.kind.as_str(),
            e.status.as_str(),
            e.message
        )
    }
}

fn event_alert(e: &AlertEvent) -> (String, String) {
    let target = event_target(e);
    let title = format!("Alert {}: {target} {}", e.kind.as_str(), e.status.as_str());
    let body = if e.message.is_empty() {
        format!("{target} {}", e.status.as_str())
    } else {
        e.message.clone()
    };
    (title, body)
}

fn batch_alert(b: &AlertBatch) -> (String, String) {
    let title = if b.summary.is_empty() {
        format!("Alert: {} changes", b.changes.len())
    } else {
        format!("Alert: {}", b.summary)
    };
    if b.changes.is_empty() {
        return (title, b.summary.clone());
    }
    let mut body = String::new();
    for (idx, change) in b.changes.iter().enumerate() {
        if idx > 0 {
            body.push('\n');
        }
        body.push_str(&event_line(change));
        if body.len() > MAX_ALERT_BODY_BYTES {
            break;
        }
    }
    (title, body)
}

fn generic_alert(g: &GenericAlert) -> (String, String) {
    (g.title.clone(), g.body.clone())
}
