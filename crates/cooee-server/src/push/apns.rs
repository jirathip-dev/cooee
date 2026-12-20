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
    pub(crate) fn register_apns(
        &self,
        device: &str,
        token: &str,
        env: Option<ApnsEnv>,
    ) -> io::Result<()> {
        let env = env.or(self.apns.as_ref().map(|a| a.env));
        self.subscribe(Sub {
            device: device.to_owned(),
            endpoint: token.to_ascii_lowercase(),
            apns: env.unwrap_or(ApnsEnv::Production),
        })
    }

    pub(super) fn apns_post(&self, a: &Apns, k: &SecretKey, s: &Sub, note: &Note) -> Post {
        let mut aps = serde_json::json!({"alert": {"title": note.title, "body": note.body}, "thread-id": note.tag, "interruption-level": note.level.apns()});
        if let Some(aps) = aps.as_object_mut() {
            if note.level != Level::Passive {
                aps.insert("sound".to_owned(), "default".into());
            }
            if let Some(id) = note.category.id() {
                aps.insert("category".to_owned(), id.into());
            }
        }
        let body = serde_json::json!({
            "aps": aps,
            "url": note.url,
            "item": note.item,
        });
        let mut post = self.apns_request(a, k, (s.apns, &s.endpoint), "alert", &body);
        post.1.push(format!("apns-collapse-id: {}", note.tag));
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

#[cfg(test)]
pub(super) mod tests;
