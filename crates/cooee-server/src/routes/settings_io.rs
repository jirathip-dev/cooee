//! What the settings routes run off the async runtime: a persona's files (data and config folders), the sign-ins
//! and the paired devices.

use std::{io, path::Path, sync::Arc};

use cooee_core::{Devices, logins::Logins};

use crate::{
    HubError,
    http::{Answer, AppState, Result, blocking},
    recipe::refused,
};

/// Runs `f` on the data and config folders; a stale write is a 409, anything else a refusal.
pub(super) async fn on_personas<T: Send + 'static>(
    s: &AppState,
    f: impl FnOnce(&Path, &Path) -> io::Result<T> + Send + 'static,
) -> Result<Answer<T>> {
    let (data, config) = (s.data.0.clone(), s.data.1.clone());
    let done = blocking(&s.hub, move |_| {
        let config = config.ok_or_else(|| refused("there is no config folder for agents"))?;
        f(&data, &config).map_err(|e| match e.get_ref() {
            Some(s) if s.is::<cooee_core::disk::Stale>() => HubError::Stale(e.to_string()),
            _ => refused(e),
        })
    });
    Ok(Answer(done.await))
}

/// Runs `f` on the sign-ins.
pub(super) async fn on_logins<T: Send + 'static>(
    logins: &Arc<Logins>,
    f: impl FnOnce(&Arc<Logins>) -> Result<T, HubError> + Send + 'static,
) -> Result<T, HubError> {
    let logins = Arc::clone(logins);
    tokio::task::spawn_blocking(move || f(&logins))
        .await
        .map_err(|e| HubError::Refused(e.to_string()))?
}

/// Runs `f` on the paired devices.
pub(super) async fn on_devices<T: Send + 'static>(
    app: &AppState,
    f: impl FnOnce(&Devices) -> io::Result<T> + Send + 'static,
) -> Result<T> {
    let devices = app.devices();
    Ok(tokio::task::spawn_blocking(move || f(&devices)).await??)
}
