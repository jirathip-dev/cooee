use std::fmt;
use std::io;

use cooee_auth::pairing::DeviceKey;
use cooee_ffi::FfiError;
use cooee_ffi::client::CooeeClient;
use cooee_proto::pairing::Assertion;
use cooee_viewer::mac::{self, Proof};
use tokio::sync::mpsc::unbounded_channel;

use crate::shared::server;

const SECRET: &str = "desktop.passkey";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refused {
    NoPasskey,
    Cancelled,
    Unproven(String),
    Unsent(FfiError),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoPasskey => f.write_str(
                "Nothing was allowed. This Mac has no passkey yet. Make one in Settings, Devices.",
            ),
            Self::Cancelled => f.write_str("You cancelled, so nothing was allowed."),
            Self::Unproven(why) => write!(f, "Nothing was allowed. {why}"),
            Self::Unsent(e) => e.fmt(f),
        }
    }
}

impl From<FfiError> for Refused {
    fn from(e: FfiError) -> Self {
        Self::Unsent(e)
    }
}

pub(crate) fn kept_key() -> io::Result<Option<DeviceKey>> {
    DeviceKey::load(&server::folder(), SECRET)
}

pub(super) fn new_key() -> io::Result<DeviceKey> {
    DeviceKey::load_or_create(&server::folder(), SECRET)
}

pub(crate) async fn touch_id(reason: String) -> Proof {
    let (tx, mut rx) = unbounded_channel();
    let _open = mac::prove_owner(&reason, move |proof| {
        tx.send(proof).ok();
    });
    let said = rx.recv().await;
    said.unwrap_or_else(|| Proof::Failed("macOS didn’t answer.".to_owned()))
}

fn unproven(why: impl fmt::Display) -> Refused {
    Refused::Unproven(why.to_string())
}

fn owner(proof: Proof) -> Result<(), Refused> {
    match proof {
        Proof::Owner => Ok(()),
        Proof::Cancelled => Err(Refused::Cancelled),
        Proof::Failed(why) => Err(Refused::Unproven(why)),
    }
}

pub(crate) async fn prove(
    client: &CooeeClient,
    key: impl AsyncFnOnce() -> io::Result<Option<DeviceKey>>,
    confirm: impl AsyncFnOnce() -> Proof,
) -> Result<Assertion, Refused> {
    let key = key().await.map_err(unproven)?.ok_or(Refused::NoPasskey)?;
    let id = key.id();
    let challenge = async || {
        let asked = client.passkey_challenge().await.map_err(unproven)?;
        let known = asked.ids.contains(&id);
        known.then_some(asked.challenge).ok_or(Refused::NoPasskey)
    };
    challenge().await?;
    owner(confirm().await)?;
    let fresh = challenge().await?;
    key.sign(&fresh, &client.server().url).map_err(unproven)
}

pub(super) async fn let_in(
    client: &CooeeClient,
    ask: String,
    key: impl AsyncFnOnce() -> io::Result<Option<DeviceKey>>,
    confirm: impl AsyncFnOnce() -> Proof,
) -> Result<(), Refused> {
    let proof = prove(client, key, confirm).await?;
    client.pair_answer(ask, true, Some(proof)).await?;
    Ok(())
}

pub(super) async fn make(
    client: &CooeeClient,
    key: impl AsyncFnOnce() -> io::Result<DeviceKey>,
    confirm: impl AsyncFnOnce() -> Proof,
) -> Result<(), String> {
    match confirm().await {
        Proof::Owner => {}
        Proof::Cancelled => return Err("You cancelled, so no passkey was made.".to_owned()),
        Proof::Failed(why) => return Err(format!("No passkey was made. {why}")),
    }
    let failed = |why: String| format!("No passkey was made. {why}");
    let key = key().await.map_err(|e| failed(e.to_string()))?;
    let asked = client.passkey_challenge().await;
    let asked = asked.map_err(|e| failed(e.to_string()))?;
    if asked.ids.contains(&key.id()) {
        return Ok(());
    }
    let url = client.server().url;
    let new = key.register(&asked.challenge, &url).map_err(failed)?;
    let saved = client.register_passkey(new).await;
    saved.map_err(|e| failed(e.to_string()))
}

#[cfg(test)]
mod tests;
