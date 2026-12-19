//! The Devices and alerts wire types: the paired devices as Settings lists them, renaming and removing one, its
//! APNs and Live Activity tokens, and what the pair sheet shows a device that isn't paired yet.

use serde::{Deserialize, Serialize};

use crate::{ApnsEnv, Peek};

/// One paired device, as `GET /devices` lists it (never its token's hash).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRow {
    /// Its id (what `cooee devices rm` takes).
    pub id: String,
    /// What it is (`iPhone`, `Mac`, …) or the name it was given.
    pub label: String,
    /// When it paired (Unix ms).
    pub created: u64,
    /// When it was last seen, to the hour (Unix ms).
    pub used: u64,
    /// Whether it is the asking device.
    pub me: bool,
    /// The device that approved its request, if one did.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
}

/// A device's id: `POST /devices/remove`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRef {
    /// Its id.
    pub id: String,
}

/// `POST /devices/rename`: device `id`'s new name (trimmed, at most 40 characters).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRename {
    /// Its id.
    pub id: String,
    /// Its new name.
    pub label: String,
}

/// `POST` / `DELETE /push/apns`: this device's APNs token, and the environment it was issued for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApnsToken {
    /// The token, hex.
    pub token: String,
    /// `sandbox` or `production` (none: the config's).
    #[serde(default)]
    pub env: Option<ApnsEnv>,
}

/// `POST /push/activity`: a push-to-start token (no `activity`) or one Live Activity's update token.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityToken {
    /// The token, hex.
    pub token: String,
    /// The activity it updates (none: push-to-start).
    #[serde(default)]
    pub activity: Option<String>,
    /// `sandbox` or `production` (none: the config's).
    #[serde(default)]
    pub env: Option<ApnsEnv>,
}

/// A new device's request as it stands (`GET /pair?claim=`), read without collecting it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PairRequest {
    /// Waiting for approval: the check word, and when it runs out (Unix ms).
    Waiting {
        /// The check word.
        word: String,
        /// When it runs out (Unix ms).
        until: u64,
    },
    /// Approved by the named device: collect it with `POST /pair/claim`.
    Approved {
        /// Who said yes.
        by: String,
    },
    /// Declined by the named device.
    Declined {
        /// Who said no.
        by: String,
    },
    /// Ran out, cancelled or never made.
    Gone,
}

impl From<Peek> for PairRequest {
    fn from(p: Peek) -> Self {
        match p {
            Peek::Waiting { word, until } => Self::Waiting { word, until },
            Peek::Approved { by } => Self::Approved { by },
            Peek::Declined { by } => Self::Declined { by },
            Peek::Gone => Self::Gone,
        }
    }
}

/// `GET /pair`, open to anyone: the host a device pairs with, whether it is paired already, and its open request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairInfo {
    /// The host, without its port (a passkey's relying party).
    pub host: String,
    /// Whether the asking device is paired.
    pub paired: bool,
    /// Its open request, when it named its claim (`?claim=` or the `cooee_claim` cookie).
    #[serde(default)]
    pub request: Option<PairRequest>,
}
