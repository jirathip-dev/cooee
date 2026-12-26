use std::{io, sync::PoisonError};

use crate::net::Post;

use cooee_core::{Apns, ApnsEnv};
use p256::SecretKey;

use super::{
    Level, Note, Push, Sub, apns_jwt, crypto::p8_key, key::read_private, send::now, subs::stamp,
};

impl Push {
    /// This push state sending to APNs tokens too, with `apns` (none: it sends to none).
    #[must_use]
    pub fn with_apns(mut self, apns: Option<Apns>) -> Self {
        self.apns = apns;
        self
    }

    pub(super) fn apns_key(&self) -> Result<(&Apns, SecretKey), String> {
        let a = self.apns.as_ref().ok_or("no [apns] in config.toml")?;
        let path = self.data.join("apns.p8");
        let (at, mut cache) = (
            stamp(&path),
            self.p8.lock().unwrap_or_else(PoisonError::into_inner),
        );
        if let Some((was, k)) = cache.as_ref()
            && Some(*was) == at
        {
            return Ok((a, k.clone()));
        }
        match read_private(&path) {
            Ok(Some(pem)) => p8_key(&pem)
                .map(|k| {
                    *cache = at.map(|at| (at, k.clone()));
                    (a, k)
                })
                .ok_or_else(|| format!("{} is not an APNs key (.p8)", path.display())),
            Ok(None) => Err(format!(
                "no {} (Apple Developer › Keys, APNs)",
                path.display()
            )),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Whether APNs can send: the `[apns]` table and its key file are there; else why not.
    pub fn apns_ready(&self) -> Result<(), String> {
        self.apns_key().map(|_| ())
    }

    fn bearer(&self, a: &Apns, k: &SecretKey, now: u64) -> String {
        let mut b = self.bearer.lock().unwrap_or_else(PoisonError::into_inner);
        match &*b {
            Some((at, t)) if now < at + 50 * 60 => t.clone(),
            _ => {
                let t = apns_jwt(k, &a.key_id, &a.team_id, now);
                *b = Some((now, t.clone()));
                t
            }
        }
    }

    /// Adds (or replaces) `device`'s APNs `token` (hex), on `env`'s server (default the config's).
    pub fn register_apns(&self, device: &str, token: &str, env: Option<ApnsEnv>) -> io::Result<()> {
        let env = env.or(self.apns.as_ref().map(|a| a.env));
        self.subscribe(Sub {
            device: device.to_owned(),
            endpoint: token.to_ascii_lowercase(),
            apns: env.unwrap_or(ApnsEnv::Production),
        })
    }

    pub(super) fn apns_post(&self, a: &Apns, k: &SecretKey, s: &Sub, note: &Note) -> Post {
        let tag = bound_collapse_id(&note.tag);
        let body = apns_body(note, &tag);
        let mut post = self.apns_request(a, k, (s.apns, &s.endpoint), "alert", &body);
        post.1.push(format!("apns-collapse-id: {tag}"));
        post
    }

    pub(super) fn apns_request(
        &self,
        a: &Apns,
        k: &SecretKey,
        (env, token): (ApnsEnv, &str),
        kind: &str,
        body: &serde_json::Value,
    ) -> Post {
        let host = a.url.as_deref().unwrap_or(match env {
            ApnsEnv::Sandbox => "https://api.sandbox.push.apple.com",
            ApnsEnv::Production => "https://api.push.apple.com",
        });
        let topic = match kind {
            "alert" => a.topic.clone(),
            _ => format!("{}.push-type.{kind}", a.topic),
        };
        let h = vec![
            format!("authorization: bearer {}", self.bearer(a, k, now())),
            format!("apns-topic: {topic}"),
            format!("apns-push-type: {kind}"),
            "apns-priority: 10".to_owned(),
            "content-type: application/json".to_owned(),
        ];
        let url = format!("{host}/3/device/{token}");
        (url, h, body.to_string().into_bytes())
    }
}

const MAX_APNS_COLLAPSE_ID_BYTES: usize = 64;
const MAX_APNS_PAYLOAD_BYTES: usize = 4096;
const MAX_TRIMMED_TITLE_BYTES: usize = 256;

fn build_apns_json(note: &Note, tag: &str, title: &str, body: &str) -> serde_json::Value {
    let mut aps = serde_json::json!({
        "alert": {"title": title, "body": body},
        "thread-id": tag,
        "interruption-level": note.level.apns()
    });
    if let Some(aps) = aps.as_object_mut() {
        if note.level != Level::Passive {
            aps.insert("sound".to_owned(), "default".into());
        }
        if let Some(id) = note.category.id() {
            aps.insert("category".to_owned(), id.into());
        }
    }
    let mut push = serde_json::json!({
        "aps": aps,
        "url": note.url,
        "item": note.item,
    });
    if let (Some(ask), Some(push)) = (&note.ask, push.as_object_mut()) {
        let card = serde_json::json!({ "thread": ask.session, "item": ask.item });
        push.insert("ask".to_owned(), card);
    }
    push
}

fn apns_body(note: &Note, tag: &str) -> serde_json::Value {
    let initial = build_apns_json(note, tag, &note.title, &note.body);
    if initial.to_string().len() <= MAX_APNS_PAYLOAD_BYTES {
        return initial;
    }
    let overhead = build_apns_json(note, tag, "", "").to_string().len();
    let avail = MAX_APNS_PAYLOAD_BYTES.saturating_sub(overhead);
    let title = fit_json_bytes(&note.title, avail.min(MAX_TRIMMED_TITLE_BYTES));
    let title_used =
        serde_json::to_string(&title).map_or(title.len(), |s| s.len().saturating_sub(2));
    let body = fit_json_bytes(&note.body, avail.saturating_sub(title_used));
    build_apns_json(note, tag, &title, &body)
}

fn bound_collapse_id(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| if c.is_control() { '-' } else { c })
        .collect();
    if clean.len() <= MAX_APNS_COLLAPSE_ID_BYTES {
        return clean;
    }
    let hash = cooee_core::sha256(raw.as_bytes());
    let suffix = hash.get(..8).unwrap_or(&hash);
    let max_prefix = MAX_APNS_COLLAPSE_ID_BYTES - 1 - suffix.len();
    let mut end = 0;
    for (idx, ch) in clean.char_indices() {
        let next = idx + ch.len_utf8();
        if next > max_prefix {
            break;
        }
        end = next;
    }
    format!("{}-{suffix}", &clean[..end])
}

fn fit_json_bytes(raw: &str, max_bytes: usize) -> String {
    let char_cost = |c: char| match c {
        '"' | '\\' | '\x08' | '\x0c' | '\n' | '\r' | '\t' => 2,
        c if u32::from(c) < 0x20 => 6,
        c => c.len_utf8(),
    };
    let ellipsis = '…';
    let mut used = 0usize;
    if raw.chars().all(|c| {
        used += char_cost(c);
        used <= max_bytes
    }) {
        return raw.to_owned();
    }
    let budget = max_bytes.saturating_sub(ellipsis.len_utf8());
    let mut out = String::new();
    let mut out_used = 0usize;
    for c in raw.chars() {
        let step = char_cost(c);
        if out_used + step > budget {
            break;
        }
        out.push(c);
        out_used += step;
    }
    if max_bytes >= ellipsis.len_utf8() {
        out.push(ellipsis);
    }
    out
}

#[cfg(test)]
pub(super) mod tests;
