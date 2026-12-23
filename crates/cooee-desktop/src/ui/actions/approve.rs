//! Approval card submission and WebAuthn ES256 device passkey proof for protected cards and pairing approvals.

use std::sync::Arc;

use cooee_auth::pairing::DeviceKey;
use cooee_ffi::FfiError;
use cooee_ffi::client::CooeeClient;
use cooee_proto::api::Approve;
use cooee_proto::pairing::Assertion;
use gpui::Context;
use serde::de::IgnoredAny;

use super::super::Desk;
use super::super::link::segment;
use crate::model::server;

/// The secret name under which this Mac's persistent P-256 approval passkey is stored.
const PASSKEY_SECRET: &str = "desktop.passkey";

/// Builds a WebAuthn ES256 passkey assertion using this device's persistent P-256 key,
/// registering the key with the server on first use.
pub(crate) async fn prove_passkey(client: Arc<CooeeClient>) -> Result<Assertion, FfiError> {
    let url = client.server().url;
    let key = DeviceKey::load_or_create(&server::folder(), PASSKEY_SECRET)
        .map_err(|e| FfiError::Local { why: e.to_string() })?;
    let mut asked = client.passkey_challenge().await?;
    if !asked.ids.iter().any(|id| id == &key.id()) {
        let reg = key
            .register(&asked.challenge, &url)
            .map_err(|why| FfiError::Local { why })?;
        client.register_passkey(reg).await?;
        asked = client.passkey_challenge().await?;
    }
    key.sign(&asked.challenge, &url)
        .map_err(|why| FfiError::Local { why })
}

/// Registers this device's P-256 passkey with the server if not already registered.
pub(crate) async fn register_device_passkey(client: Arc<CooeeClient>) -> Result<(), FfiError> {
    let url = client.server().url;
    let key = DeviceKey::load_or_create(&server::folder(), PASSKEY_SECRET)
        .map_err(|e| FfiError::Local { why: e.to_string() })?;
    let asked = client.passkey_challenge().await?;
    if !asked.ids.iter().any(|id| id == &key.id()) {
        let reg = key
            .register(&asked.challenge, &url)
            .map_err(|why| FfiError::Local { why })?;
        client.register_passkey(reg).await?;
    }
    Ok(())
}

impl Desk {
    /// Answers card `item` on `thread` (the member's session for room asks, or the open chat otherwise),
    /// attaching `value` for secret cards and signing a passkey assertion when `face_id` is required.
    pub(in crate::ui) fn approve(
        &mut self,
        thread: String,
        item: u64,
        option: String,
        value: Option<String>,
        face_id: bool,
        cx: &mut Context<Self>,
    ) {
        let path = format!("/threads/{}/approve", segment(&thread));
        let key = (thread, item);
        self.call(
            cx,
            async move |c| {
                let passkey = if face_id {
                    Some(prove_passkey(c.clone()).await?)
                } else {
                    None
                };
                let body = Approve {
                    item,
                    option,
                    value,
                    passkey,
                };
                c.post_typed::<_, IgnoredAny>(&path, body).await
            },
            move |desk, _, _| {
                desk.secrets.remove(&key);
                if desk.active_secret.as_ref() == Some(&key) {
                    desk.active_secret = None;
                }
                desk.error = None;
            },
        );
    }
}
