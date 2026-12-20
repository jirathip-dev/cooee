//! The catch-up: GitHub deliveries the hook missed, read from GitHub's own delivery log with the owner's token.

use std::sync::Arc;

use serde_json::Value;

use super::{HOUR, Host, Runner};
use crate::{
    routines::{Delivery, Hooks, Trigger, local},
    secrets,
};

impl<H: Host> Runner<H> {
    /// The deliveries GitHub logged in the last 24 hours (and since a routine named the repo) for `[hooks] url`, on each repo a routine names, read with `secret:GITHUB_TOKEN`: each guid not seen goes through [`Runner::deliver`].
    pub(crate) fn catch_up(self: &Arc<Self>, now: u64) {
        let Some(hooks) = &self.hooks else { return };
        let mut repos: Vec<(String, u64)> = Vec::new();
        for r in self.list().unwrap_or_default() {
            if let Trigger::Github(g) = &r.trigger {
                let repo = g.repo.to_lowercase();
                match repos.iter_mut().find(|(o, _)| *o == repo) {
                    Some((_, since)) => *since = (*since).min(r.made_at),
                    None => repos.push((repo, r.made_at)),
                }
            }
        }
        if repos.is_empty() {
            return;
        }
        let token = match secrets::get(&self.data, "GITHUB_TOKEN") {
            Ok(Some(t)) => t,
            Ok(None) => {
                return crate::note!("cooee: routines: no secret:GITHUB_TOKEN for the catch-up");
            }
            Err(e) => return crate::note!("cooee: routines: GITHUB_TOKEN: {e}"),
        };
        for (repo, since) in repos {
            let since = local(since.max(now.saturating_sub(24 * HOUR)), 0).replace(' ', "T");
            if let Err(e) = self.missed(hooks, &token, &repo, &since, now) {
                crate::note!("cooee: routines: catch-up {repo}: {e}");
            }
        }
    }

    fn missed(
        self: &Arc<Self>,
        hooks: &Hooks,
        token: &str,
        repo: &str,
        since: &str,
        now: u64,
    ) -> Result<(), String> {
        let api = format!("{}/repos/{repo}/hooks", hooks.api.trim_end_matches('/'));
        let list = self.github(&api, token)?;
        let hook = list
            .as_array()
            .into_iter()
            .flatten()
            .find(|h| h.pointer("/config/url").and_then(Value::as_str) == Some(&hooks.url));
        let Some(hook) = hook.and_then(|h| h.get("id")).and_then(Value::as_u64) else {
            return Err(format!("no hook for {}", hooks.url));
        };
        let log = self.github(&format!("{api}/{hook}/deliveries?per_page=100"), token)?;
        for d in log.as_array().into_iter().flatten() {
            let guid = d.get("guid").and_then(Value::as_str).unwrap_or_default();
            let at = d.get("delivered_at").and_then(Value::as_str);
            let seen = self.file.load().map_err(|e| e.to_string())?.seen;
            if at.is_none_or(|at| at < since) || seen.iter().any(|(g, _)| g == guid) {
                continue;
            }
            let id = d.get("id").cloned().unwrap_or_default();
            let full = self.github(&format!("{api}/{hook}/deliveries/{id}"), token)?;
            let event = full
                .get("event")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let payload = full
                .pointer("/request/payload")
                .cloned()
                .unwrap_or_default();
            self.deliver(&Delivery::fetched(guid.to_owned(), event, payload), now);
        }
        Ok(())
    }

    fn github(&self, url: &str, token: &str) -> Result<Value, String> {
        let headers = [
            format!("Authorization: Bearer {token}"),
            "Accept: application/vnd.github+json".to_owned(),
        ];
        let (status, body) = self.hub.get(url, &headers)?;
        if !(200..300).contains(&status) {
            return Err(format!("{url}: HTTP {status}"));
        }
        serde_json::from_str(&body).map_err(|e| format!("{url}: {e}"))
    }
}
