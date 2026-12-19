//! Running a route's work off the async runtime: on the personas' folders, on the routines, on the connectors.

use std::{io, path::Path, sync::Arc};

use cooee_core::{
    agents::{self, Agent},
    connectors::Connectors,
    routines::runtime::Runner,
};

use crate::{
    Hub, HubError,
    http::{AppState, blocking, off},
    recipe::refused,
};

/// `f` on the data and config folders (none: refused), its I/O errors as refusals (a stale write: 409).
pub(super) async fn personas<T: Send + 'static>(
    s: &AppState,
    f: impl FnOnce(&Path, &Path) -> io::Result<T> + Send + 'static,
) -> Result<T, HubError> {
    let (data, config) = (s.data.0.clone(), s.data.1.clone());
    blocking(&s.hub, move |_| {
        let config = config.ok_or_else(|| refused("there is no config folder for agents"))?;
        f(&data, &config).map_err(|e| match e.get_ref() {
            Some(s) if s.is::<cooee_core::disk::Stale>() => HubError::Stale(e.to_string()),
            _ => refused(e),
        })
    })
    .await
}

/// Saves persona `p` (a new one when its id is empty).
pub(super) async fn save(s: &AppState, p: Agent) -> Result<Agent, HubError> {
    personas(s, move |d, c| agents::save(c, d, p)).await
}

/// `f` on the routines' runner, its refusal as one.
pub(super) async fn runner<T: Send + 'static>(
    s: &AppState,
    f: impl FnOnce(&Arc<Runner<Hub>>) -> Result<T, String> + Send + 'static,
) -> Result<T, HubError> {
    let r = Arc::clone(&s.runner);
    off(move || f(&r).map_err(HubError::Refused)).await
}

/// `f` on the hub and the connectors, its refusal as one.
pub(super) async fn connectors<T: Send + 'static>(
    s: &AppState,
    f: impl FnOnce(&Hub, &Connectors) -> Result<T, String> + Send + 'static,
) -> Result<T, HubError> {
    let c = Arc::clone(&s.connectors);
    blocking(&s.hub, move |hub| f(hub, &c).map_err(HubError::Refused)).await
}
