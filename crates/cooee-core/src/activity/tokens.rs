use std::{
    io,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use serde::{Deserialize, Serialize};

use super::{Event, Shown};
use crate::{ApnsEnv, write_private};

static LOCK: Mutex<()> = Mutex::new(());

/// One device's Live Activity token: its push-to-start token, or its running activity's update token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityToken {
    /// The paired device it belongs to.
    pub device: String,
    /// The APNs token, hex.
    pub token: String,
    /// The activity it updates (none: the push-to-start token).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<String>,
    /// Its APNs server.
    pub env: ApnsEnv,
}

/// The activity tokens of a data folder.
#[derive(Debug, Clone)]
pub struct Tokens {
    path: PathBuf,
}

impl Tokens {
    /// The tokens of data folder `data`.
    #[must_use]
    pub fn new(data: &Path) -> Self {
        Self {
            path: data.join("activity.json"),
        }
    }

    /// Every device's Live Activity tokens.
    #[must_use]
    pub fn all(&self) -> Vec<ActivityToken> {
        std::fs::read(&self.path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn store(&self, all: &[ActivityToken]) -> io::Result<()> {
        write_private(&self.path, &serde_json::to_vec_pretty(all)?)
    }

    /// Keeps `device`'s push-to-start `token` (no `activity`) or its activity's update token, replacing the one before; `env` (else `default`, else production) is its APNs server.
    pub fn register(
        &self,
        (device, token): (&str, &str),
        activity: Option<String>,
        (env, default): (Option<ApnsEnv>, Option<ApnsEnv>),
    ) -> io::Result<()> {
        if !token.bytes().all(|b| b.is_ascii_hexdigit()) || !(32..=200).contains(&token.len()) {
            let why = "the token must be an APNs token, in hex";
            return Err(io::Error::new(io::ErrorKind::InvalidInput, why));
        }
        let env = env.or(default);
        let _g = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = self.all();
        all.retain(|t| t.device != device || t.activity.is_some() != activity.is_some());
        all.push(ActivityToken {
            device: device.to_owned(),
            token: token.to_ascii_lowercase(),
            activity,
            env: env.unwrap_or(ApnsEnv::Production),
        });
        self.store(&all)
    }

    /// Forgets every token of `device`, so no Live Activity reaches it.
    pub fn forget(&self, device: &str) -> io::Result<()> {
        let _g = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = self.all();
        let before = all.len();
        all.retain(|t| t.device != device);
        if all.len() == before {
            return Ok(());
        }
        self.store(&all)
    }

    /// The tokens `event` goes to among the `paired` devices: a start to each push-to-start token, else to each update token.
    #[must_use]
    pub fn to(&self, event: Event, paired: &[String]) -> Vec<ActivityToken> {
        let to = self.all().into_iter().filter(|t| {
            paired.contains(&t.device) && t.activity.is_none() == (event == Event::Start)
        });
        to.collect()
    }

    /// After `event` went out: drops the `gone` tokens, and on an end every update token.
    pub fn sent(&self, event: Event, gone: &[String]) -> io::Result<()> {
        if gone.is_empty() && event != Event::End {
            return Ok(());
        }
        let _g = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = self.all();
        all.retain(|t| !gone.contains(&t.token) && (event != Event::End || t.activity.is_none()));
        self.store(&all)
    }
}

/// The APNs body of `event` with `shown` at `at` (Unix seconds): a start names the activity type and alerts, an end dismisses after 15 minutes.
#[must_use]
pub fn aps(event: Event, shown: &Shown, at: u64) -> serde_json::Value {
    let aps = match event {
        Event::Start => serde_json::json!({
            "timestamp": at, "event": "start", "content-state": shown,
            "attributes-type": "CooeeActivity", "attributes": {},
            "alert": {"title": shown.title, "body": shown.line},
        }),
        Event::Update => {
            serde_json::json!({"timestamp": at, "event": "update", "content-state": shown})
        }
        Event::End => serde_json::json!({
            "timestamp": at, "event": "end", "content-state": shown, "dismissal-date": at + 15 * 60,
        }),
    };
    serde_json::json!({ "aps": aps })
}
