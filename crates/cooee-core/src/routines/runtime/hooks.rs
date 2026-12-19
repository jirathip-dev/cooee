//! `POST /hooks/github`'s answer: a signed delivery, once per guid, runs each routine it matches on a worker.

use std::sync::Arc;

use super::{Host, Runner};
use crate::{
    routines::{Delivery, Fields, Inbound, Outcome, Routine},
    secrets,
};

type Picked = (Routine, String, String);

impl<H: Host> Runner<H> {
    /// `POST /hooks/github`'s answer for a delivery with headers `X-GitHub-Event`, `X-GitHub-Delivery` and `X-Hub-Signature-256`: 503 without `secret:GITHUB_WEBHOOK_SECRET` (GitHub marks it failed; the catch-up takes it), 400 or 401 when [`Delivery::signed`] refuses it, else [`Runner::deliver`]'s.
    #[must_use]
    pub fn hook(
        self: &Arc<Self>,
        headers: (&str, &str, &str),
        body: &[u8],
        now: u64,
    ) -> (u16, String) {
        let secret = match secrets::get(&self.data, "GITHUB_WEBHOOK_SECRET") {
            Ok(Some(s)) => s,
            Ok(None) => return (503, "no secret:GITHUB_WEBHOOK_SECRET".to_owned()),
            Err(e) => return (503, e.to_string()),
        };
        match Delivery::signed(headers, body, secret.as_bytes()) {
            Ok(d) => self.deliver(&d, now),
            Err(e) => (e.status(), e.to_string()),
        }
    }

    /// Delivery `d`, once per guid: 200 when seen before or a ping; else 202, and each routine it matches runs on a worker (paused, over the rate or at its cap: skipped), so the answer comes before any run starts.
    pub fn deliver(self: &Arc<Self>, d: &Delivery, now: u64) -> (u16, String) {
        if d.event() == "ping" {
            return (200, "pong".to_owned());
        }
        let picked = self.change(|b| {
            if !b.see(d.guid(), now) {
                return Ok(None);
            }
            let mut runs = Vec::new();
            for r in b.routines.iter_mut().filter(|r| r.matches(d)) {
                let key = r.key(d.guid());
                match r.admit(now).and_then(|()| self.admit_event(r, now)) {
                    Ok(()) => runs.push((r.clone(), r.text(&Fields::Event(d)), key)),
                    Err(why) => self.record(r, key, Outcome::Skipped { why }, now),
                }
            }
            Ok(Some(runs))
        });
        self.later(picked)
    }

    pub(super) fn accept(self: &Arc<Self>, id: &str, i: &Inbound, now: u64) -> (u16, String) {
        let picked = self.change(|b| {
            if !b.see_for(&format!("{id}:{}", i.key()), now, i.kept()) {
                return Ok(None);
            }
            let mut runs = Vec::new();
            for r in b.routines.iter_mut().filter(|r| r.id == id) {
                let key = r.key(i.run_key(now));
                match r.admit(now).and_then(|()| self.admit_event(r, now)) {
                    Ok(()) => runs.push((r.clone(), r.text(&Fields::Inbound(i)), key)),
                    Err(why) => self.record(r, key, Outcome::Skipped { why }, now),
                }
            }
            Ok(Some(runs))
        });
        self.later(picked)
    }

    fn later(self: &Arc<Self>, picked: Result<Option<Vec<Picked>>, String>) -> (u16, String) {
        let runs = match picked {
            Ok(Some(runs)) => runs,
            Ok(None) => return (200, "seen".to_owned()),
            Err(e) => return (500, e),
        };
        let n = runs.len();
        let runner = Arc::clone(self);
        std::thread::spawn(move || {
            for (r, text, key) in runs {
                let outcome = runner.run(&r, &text, &key);
                let saved = runner.change(|b| {
                    if let Some(o) = b.routines.iter_mut().find(|o| o.id == r.id) {
                        runner.record(o, key, outcome, super::now());
                    }
                    Ok(())
                });
                if let Err(e) = saved {
                    crate::note!("cooee: routines: {e}");
                }
            }
        });
        (202, format!("runs: {n}"))
    }
}
