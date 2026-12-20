//! The Live Activity's APNs sends: the ranking, the glance and each device's tokens are `cooee_core::activity`'s.

use std::io;

use cooee_core::{
    ApnsEnv, Devices,
    activity::{Tokens, aps},
};

pub use cooee_core::activity::{
    ActivityToken, Event, Glanced, Overview, Pending, Shown, due, kind, overview, rank,
};

use super::{Push, send::now};
use crate::net::{Post, post_all};

impl Push {
    fn tokens(&self) -> Tokens {
        Tokens::new(&self.data)
    }

    /// Every device's Live Activity tokens.
    #[must_use]
    #[cfg(test)]
    pub(crate) fn activity_tokens(&self) -> Vec<ActivityToken> {
        self.tokens().all()
    }

    /// Keeps `device`'s push-to-start `token` (no `activity`) or its activity's update token, replacing the one before.
    pub(crate) fn register_activity(
        &self,
        device: &str,
        token: &str,
        activity: Option<String>,
        env: Option<ApnsEnv>,
    ) -> io::Result<()> {
        let default = self.apns.as_ref().map(|a| a.env);
        self.tokens()
            .register((device, token), activity, (env, default))
    }

    /// Sends `event` with `shown` to each paired device's Live Activity (a start to its push-to-start token); an end or a gone token drops the update tokens.
    pub(crate) fn send_activity(&self, event: Event, shown: &Shown) -> io::Result<Vec<String>> {
        let paired: Vec<String> = Devices::new(&self.data)
            .list()?
            .into_iter()
            .map(|d| d.id)
            .collect();
        let tokens = self.tokens();
        let to = tokens.to(event, &paired);
        let (a, k) = match self.apns_key() {
            Ok(ak) => ak,
            Err(_) if to.is_empty() => return Ok(Vec::new()),
            Err(why) => return Ok(vec![format!(": live activity: {why}")]),
        };
        let body = aps(event, shown, now());
        let posts: Vec<Post> = to
            .iter()
            .map(|t| self.apns_request(a, &k, (t.env, &t.token), "liveactivity", &body))
            .collect();
        let (mut gone, mut log) = (Vec::new(), Vec::new());
        let answers = post_all(&posts, 10).map_err(io::Error::other)?;
        for (t, r) in to.iter().zip(answers) {
            match r.map(|r| (r.status, r.body.trim().to_owned())) {
                Ok((200..=299, _)) => {}
                Ok((410, _)) => gone.push(t.token.clone()),
                Ok((_, why)) if why.contains("BadDeviceToken") => gone.push(t.token.clone()),
                Ok((code, why)) => log.push(format!(" to device {}: HTTP {code} {why}", t.device)),
                Err(e) => log.push(format!(" to device {}: {e}", t.device)),
            }
        }
        tokens.sent(event, &gone)?;
        Ok(log)
    }
}

#[cfg(test)]
mod tests;
