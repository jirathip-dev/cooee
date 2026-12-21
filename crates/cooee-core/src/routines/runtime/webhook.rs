//! `POST /hooks/in/<id>` and `POST /hooks/mail/<persona>`'s answers, the silence clock and Settings' test button.

use std::sync::Arc;

use super::{Host, Runner};
use crate::{
    Body,
    mail::{self, Mail},
    routines::{Inbound, Routine, Trigger, local},
    secrets,
};

impl<H: Host> Runner<H> {
    pub(super) fn note(&self, r: &Routine, line: &str) {
        let text = format!("⟳ {}: {line}", r.name);
        if let Err(e) = self.hub.say(&r.made_in, Body::Note { text }) {
            crate::note!("cooee: routines: {}: {e}", r.id);
        }
    }

    /// Routine `r`'s last signed POST, as its row shows it, when it has a silence rule.
    #[must_use]
    pub fn heard(&self, r: &Routine, now: u64) -> Option<String> {
        let Trigger::Webhook(h) = &r.trigger else {
            return None;
        };
        h.silence?;
        Some(match r.heard {
            None => "no signed POST yet".to_owned(),
            Some(at) => format!("last POST {}", local(at, self.offset(now))),
        })
    }

    fn hear(&self, id: &str, now: u64) {
        let back = self.change(|b| {
            let r = b.routines.iter_mut().find(|r| r.id == id);
            Ok(r.and_then(|r| r.hear(now).map(|m| (r.clone(), m))))
        });
        match back {
            Ok(Some((r, m))) => self.note(
                &r,
                &format!("signed POSTs are back after {m} min of silence"),
            ),
            Ok(None) => {}
            Err(e) => crate::note!("cooee: routines: {id}: {e}"),
        }
    }

    /// `POST /hooks/in/<id>`'s answer for a POST with headers `Idempotency-Key` and `X-Signature-256`: 404 for no such webhook routine, 503 without its secret, 401 for a wrong signature, 200 `alive` for a `{"kind":"alive"}` body (it only feeds the silence clock), else 202 and its run on a worker.
    #[must_use]
    pub fn inbound(
        self: &Arc<Self>,
        id: &str,
        headers: (&str, &str),
        body: &[u8],
        now: u64,
    ) -> (u16, String) {
        let list = self.list().unwrap_or_default();
        let Some(Trigger::Webhook(h)) = list.into_iter().find(|r| r.id == id).map(|r| r.trigger)
        else {
            return (404, format!("no webhook routine {id}"));
        };
        let secret = match secrets::get(&self.data, &h.secret) {
            Ok(Some(s)) => s,
            Ok(None) => return (503, format!("no secret:{}", h.secret)),
            Err(e) => return (503, e.to_string()),
        };
        match Inbound::signed(headers, body, secret.as_bytes()) {
            Ok(i) => {
                self.hear(id, now);
                if i.alive() {
                    return (200, "alive".to_owned());
                }
                self.accept(id, &i, now)
            }
            Err(e) => (e.status(), e.to_string()),
        }
    }

    /// `POST /hooks/mail/<persona>`'s answer for a catch-all router's POST of one mail (JSON `from`, `subject`, `text`, `attachments`) signed as `/hooks/in` is with its inbox's `hook` secret: 404 for no such inbox on, 503 without the secret, 401 for a wrong signature, 400 for no mail, 200 when kept already, else 202 and each routine on mail at `persona` runs on it once.
    #[must_use]
    pub fn mail_in(
        self: &Arc<Self>,
        persona: &str,
        headers: (&str, &str),
        body: &[u8],
        now: u64,
    ) -> (u16, String) {
        let inbox = self.hub.inbox(persona);
        let Some(inbox) = inbox.filter(|m| m.on && !m.hook.is_empty()) else {
            return (404, format!("no catch-all inbox {persona}"));
        };
        let secret = match secrets::get(&self.data, &inbox.hook) {
            Ok(Some(s)) => s,
            Ok(None) => return (503, format!("no secret:{}", inbox.hook)),
            Err(e) => return (503, e.to_string()),
        };
        let key = match Inbound::signed(headers, body, secret.as_bytes()) {
            Ok(i) => crate::sha256(i.key().as_bytes()),
            Err(e) => return (e.status(), e.to_string()),
        };
        let Ok(mut m) = serde_json::from_slice::<Mail>(body) else {
            return (400, "the body isn't one mail".to_owned());
        };
        m.id = format!("m-{}", key.get(..12).unwrap_or(&key));
        m.date = local(now, self.offset(now));
        m.read = false;
        match mail::keep(&self.data, persona, m.clone()) {
            Ok(true) => {}
            Ok(false) => return (200, "seen".to_owned()),
            Err(e) => return (500, e),
        }
        let said =
            serde_json::json!({ "id": m.id, "from": m.from, "subject": mail::hide(&m.subject).0 });
        let arrived = Inbound::of(m.id, said.to_string());
        let on = Trigger::Mail(persona.to_owned());
        for r in self
            .list()
            .unwrap_or_default()
            .iter()
            .filter(|r| r.trigger == on)
        {
            self.accept(&r.id, &arrived, now);
        }
        (202, "kept".to_owned())
    }

    /// `POST /hooks/alerts`'s answer for a signed alert POST (`X-Signature-256: sha256=...` under
    /// `ALERT_WEBHOOK_SECRET` from Cooee secrets or the environment): 503 without the secret, 401 for a
    /// bad/missing signature, 400 for an invalid or unsupported payload, 200 `alive` for `kind: "alive"`,
    /// 200 `seen` on duplicate delivery, else 202 and delivers the alert (plus runs any webhook routine
    /// bound to `ALERT_WEBHOOK_SECRET`).
    #[must_use]
    pub fn alerts_in(
        self: &Arc<Self>,
        headers: (&str, &str),
        body: &[u8],
        now: u64,
    ) -> (u16, String) {
        let secret = match self.alert_secret() {
            Ok(Some(s)) => s,
            Ok(None) => {
                return (
                    503,
                    format!("no secret:{}", crate::ops::ALERT_WEBHOOK_SECRET),
                );
            }
            Err(e) => return (503, e.to_string()),
        };
        let payload = match crate::ops::AlertPayload::signed(headers.1, body, secret.as_bytes()) {
            Ok(p) => p,
            Err(e) => return (e.status(), e.to_string()),
        };
        let bound = self.alert_routines();
        for id in &bound {
            self.hear(id, now);
        }
        if payload.is_alive() {
            return (200, "alive".to_owned());
        }
        let inbound = Inbound::from_body(headers.0, body);
        match self
            .change(|b| Ok(b.see_for(&format!("alert:{}", inbound.key()), now, inbound.kept())))
        {
            Ok(false) => return (200, "seen".to_owned()),
            Ok(true) => {}
            Err(e) => return (500, e),
        }
        let (title, alert_body) = payload.alert_title_and_body();
        self.hub.alert(&super::alert(
            title,
            alert_body,
            &payload.alert_tag(),
            "/".to_owned(),
        ));
        if bound.is_empty() {
            return (202, "accepted".to_owned());
        }
        let runs = self.dispatch_alerts(&bound, &inbound, now);
        (202, format!("runs: {runs}"))
    }

    fn alert_secret(&self) -> std::io::Result<Option<String>> {
        if let Some(s) = secrets::get(&self.data, crate::ops::ALERT_WEBHOOK_SECRET)? {
            return Ok(Some(s));
        }
        Ok(crate::env_var(crate::ops::ALERT_WEBHOOK_SECRET)
            .and_then(|v| v.into_string().ok())
            .filter(|s| !s.is_empty()))
    }

    fn alert_routines(&self) -> Vec<String> {
        self.list()
            .unwrap_or_default()
            .into_iter()
            .filter(|r| {
                matches!(
                    &r.trigger,
                    Trigger::Webhook(h) if h.secret == crate::ops::ALERT_WEBHOOK_SECRET
                )
            })
            .map(|r| r.id)
            .collect()
    }

    fn dispatch_alerts(self: &Arc<Self>, bound: &[String], inbound: &Inbound, now: u64) -> usize {
        let mut runs = 0usize;
        for id in bound {
            if let (202, text) = self.accept(id, inbound, now)
                && let Some(n) = text
                    .strip_prefix("runs: ")
                    .and_then(|s| s.parse::<usize>().ok())
            {
                runs += n;
            }
        }
        runs
    }

    /// Settings' test button: routine `id` runs on a test POST as a signed one does.
    pub fn test(self: &Arc<Self>, id: &str, now: u64) -> Result<String, String> {
        let list = self.list()?;
        let Some(Trigger::Webhook(h)) = list.into_iter().find(|r| r.id == id).map(|r| r.trigger)
        else {
            return Err(format!("no webhook routine {id}"));
        };
        if !secrets::get(&self.data, &h.secret).is_ok_and(|s| s.is_some()) {
            return Err(format!("no secret:{}", h.secret));
        }
        match self.accept(id, &Inbound::test(now), now) {
            (202, text) => Ok(text),
            (_, why) => Err(why),
        }
    }
}
